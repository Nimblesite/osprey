//! The shipped runtime module: the C runtime and libc compiled to WebAssembly
//! once, at release time [WASM-TARGET-DIRECT-RUNTIME]. The join reads its
//! sections and keeps only the functions the program can reach
//! [WASM-TARGET-DIRECT-JOIN].

use std::collections::HashMap;
use wasmparser::{
    DataSectionReader, ElementItems, ElementSectionReader, ExternalKind, FunctionBody,
    GlobalSectionReader, MemorySectionReader, Operator, Parser, Payload, TableSectionReader,
    TypeRef, TypeSectionReader,
};

type Read<T> = Result<T, String>;

fn bad(error: impl std::fmt::Display) -> String {
    format!("the runtime module is not readable: {error}")
}

/// A function import of the runtime module.
pub(crate) struct Import<'a> {
    pub(crate) module: &'a str,
    pub(crate) name: &'a str,
    pub(crate) ty: u32,
}

#[derive(Default)]
pub(crate) struct Runtime<'a> {
    pub(crate) types: Option<TypeSectionReader<'a>>,
    pub(crate) type_count: u32,
    pub(crate) imports: Vec<Import<'a>>,
    /// The type index of each defined function.
    pub(crate) defined: Vec<u32>,
    pub(crate) tables: Option<TableSectionReader<'a>>,
    pub(crate) memories: Option<MemorySectionReader<'a>>,
    pub(crate) globals: Option<GlobalSectionReader<'a>>,
    /// The value of every global initialised with an `i32` constant.
    pub(crate) global_values: Vec<Option<u32>>,
    pub(crate) functions: HashMap<&'a str, u32>,
    /// Exported globals: for a data symbol, the global holds its address.
    pub(crate) symbols: HashMap<&'a str, u32>,
    pub(crate) elements: Option<ElementSectionReader<'a>>,
    pub(crate) bodies: Vec<FunctionBody<'a>>,
    pub(crate) data: Option<DataSectionReader<'a>>,
    pub(crate) data_count: u32,
}

impl<'a> Runtime<'a> {
    pub(crate) fn parse(bytes: &'a [u8]) -> Read<Self> {
        let mut runtime = Self::default();
        for payload in Parser::new(0).parse_all(bytes) {
            runtime.section(payload.map_err(bad)?)?;
        }
        Ok(runtime)
    }

    fn section(&mut self, payload: Payload<'a>) -> Read<()> {
        match payload {
            Payload::TypeSection(reader) => {
                self.type_count = reader.count();
                self.types = Some(reader);
            }
            Payload::ImportSection(reader) => {
                for import in reader.into_imports() {
                    let import = import.map_err(bad)?;
                    let TypeRef::Func(ty) = import.ty else {
                        return Err(bad("it imports something that is not a function"));
                    };
                    self.imports.push(Import {
                        module: import.module,
                        name: import.name,
                        ty,
                    });
                }
            }
            Payload::FunctionSection(reader) => {
                self.defined = reader.into_iter().collect::<Result<_, _>>().map_err(bad)?;
            }
            Payload::TableSection(reader) => self.tables = Some(reader),
            Payload::MemorySection(reader) => self.memories = Some(reader),
            Payload::GlobalSection(reader) => self.read_globals(reader)?,
            Payload::ExportSection(reader) => {
                for export in reader {
                    let export = export.map_err(bad)?;
                    match export.kind {
                        ExternalKind::Func => {
                            let _ = self.functions.insert(export.name, export.index);
                        }
                        ExternalKind::Global => {
                            let _ = self.symbols.insert(export.name, export.index);
                        }
                        _ => {}
                    }
                }
            }
            Payload::ElementSection(reader) => self.elements = Some(reader),
            Payload::DataCountSection { count, .. } => self.data_count = count,
            Payload::CodeSectionEntry(body) => self.bodies.push(body),
            Payload::DataSection(reader) => {
                self.data_count = reader.count();
                self.data = Some(reader);
            }
            _ => {}
        }
        Ok(())
    }

    fn read_globals(&mut self, reader: GlobalSectionReader<'a>) -> Read<()> {
        for global in reader.clone() {
            let global = global.map_err(bad)?;
            let mut operators = global.init_expr.get_operators_reader();
            self.global_values
                .push(match operators.read().map_err(bad)? {
                    Operator::I32Const { value } => Some(value.cast_unsigned()),
                    _ => None,
                });
        }
        self.globals = Some(reader);
        Ok(())
    }

    /// The address an exported data symbol names.
    pub(crate) fn address(&self, symbol: &str) -> Option<u32> {
        let global = *self.symbols.get(symbol)?;
        self.global_values
            .get(usize::try_from(global).ok()?)
            .copied()
            .flatten()
    }

    pub(crate) fn import_count(&self) -> u32 {
        u32::try_from(self.imports.len()).unwrap_or(u32::MAX)
    }

    /// The initial size of the function table.
    pub(crate) fn table_size(&self) -> Read<u32> {
        let table = self
            .tables
            .clone()
            .and_then(|tables| tables.into_iter().next());
        let table = table
            .ok_or_else(|| bad("it has no function table"))?
            .map_err(bad)?;
        u32::try_from(table.ty.initial).map_err(bad)
    }

    /// Functions the element segments place in the table: any may be called indirectly.
    fn table_functions(&self) -> Read<Vec<u32>> {
        let mut out = Vec::new();
        for element in self.elements.clone().into_iter().flatten() {
            match element.map_err(bad)?.items {
                ElementItems::Functions(items) => {
                    for function in items {
                        out.push(function.map_err(bad)?);
                    }
                }
                ElementItems::Expressions(..) => {
                    return Err(bad("an element segment holds expressions"));
                }
            }
        }
        Ok(out)
    }

    /// The functions a defined function calls or takes the address of.
    fn references(&self, function: u32) -> Read<Vec<u32>> {
        let Some(body) = function
            .checked_sub(self.import_count())
            .and_then(|defined| self.bodies.get(usize::try_from(defined).ok()?))
        else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        let mut reader = body.get_operators_reader().map_err(bad)?;
        while !reader.eof() {
            match reader.read().map_err(bad)? {
                Operator::Call { function_index }
                | Operator::ReturnCall { function_index }
                | Operator::RefFunc { function_index } => out.push(function_index),
                _ => {}
            }
        }
        Ok(out)
    }

    /// Every function reachable from `roots` and the table, old index → new
    /// index: kept imports first, then kept definitions, in their old order.
    pub(crate) fn reachable(&self, roots: &[u32]) -> Read<Vec<Option<u32>>> {
        let total = self.imports.len() + self.defined.len();
        let mut keep = vec![false; total];
        let mut work: Vec<u32> = roots.to_vec();
        work.extend(self.table_functions()?);
        while let Some(function) = work.pop() {
            let Some(seen) = keep.get_mut(usize::try_from(function).unwrap_or(usize::MAX)) else {
                continue;
            };
            if !std::mem::replace(seen, true) {
                work.extend(self.references(function)?);
            }
        }
        let mut next = 0;
        Ok(keep
            .into_iter()
            .map(|kept| {
                kept.then(|| {
                    next += 1;
                    next - 1
                })
            })
            .collect())
    }
}
