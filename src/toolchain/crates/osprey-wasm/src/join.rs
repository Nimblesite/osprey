//! Joins the program with the runtime module into one WASI command module
//! [WASM-TARGET-DIRECT-JOIN]. The design:
//!
//! - The runtime's reachable functions come first with new indices; the
//!   program's functions follow. Nothing the program cannot reach is kept.
//! - The program's data is one passive segment. `_start` allocates a block
//!   with the runtime's `malloc`, copies the segment in, and stores the
//!   addresses the data holds, so the program needs no fixed address.
//! - Functions whose address is taken get table slots after the runtime's.
//! - The runtime's C entry calls through `osprey_direct_entry`, a function pointer
//!   `_start` fills with the program's `main` before it runs the runtime's
//!   own `_start`.

use crate::body::{mem, Body, Ins};
use crate::context::{Address, Context, FuncSym, Slots, TypeTable};
use crate::data::ProgramData;
use crate::ir::{Call, Instr, Module, Ty, Val};
use crate::layout::Layout;
use crate::opt::names;
use crate::runtime::Runtime;
use std::collections::{BTreeSet, HashMap};
use wasm_encoder::reencode::{Reencode, RoundtripReencoder};
use wasm_encoder::{
    CodeSection, ConstExpr, DataCountSection, DataSection, ElementSection, Elements, ExportKind,
    ExportSection, Function, FunctionSection, GlobalSection, GlobalType, ImportSection,
    MemorySection, TableSection, TableType, TypeSection, ValType,
};

type Joined<T> = Result<T, String>;

/// The program's entry in the IR and the runtime symbols the join itself uses.
const MAIN: &str = "main";
const RUNTIME_START: &str = "_start";
const ALLOCATE: &str = "malloc";
const ENTRY_POINTER: &str = "osprey_direct_entry";
/// The runtime's shadow stack pointer is its first global.
const STACK_POINTER: u32 = 0;

fn bad(error: impl std::fmt::Display) -> String {
    format!("cannot join the runtime module: {error}")
}

/// Renumbers the runtime's functions as its sections are copied.
struct Renumber<'a> {
    map: &'a [Option<u32>],
}

impl Reencode for Renumber<'_> {
    type Error = std::convert::Infallible;

    fn function_index(&mut self, function: u32) -> Result<u32, wasm_encoder::reencode::Error> {
        Ok(self
            .map
            .get(usize::try_from(function).unwrap_or(usize::MAX))
            .copied()
            .flatten()
            .unwrap_or(function))
    }
}

/// Every name the program refers to that it does not define.
pub(crate) fn externals(program: &mut Module) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for instr in program
        .functions
        .iter_mut()
        .flat_map(|f| &mut f.blocks)
        .flat_map(|b| &mut b.instrs)
    {
        out.extend(libm(instr));
        instr.operands(&mut |val| names(val, &mut out));
    }
    for global in &program.globals {
        global.init.iter().for_each(|init| names(init, &mut out));
    }
    for function in &program.functions {
        let _ = out.remove(&function.name);
    }
    out
}

/// The libm function a float remainder or a float intrinsic calls.
fn libm(instr: &Instr) -> Option<String> {
    match instr {
        Instr::Cast { op, value, to, .. } => {
            crate::ops::half_helper(op, &value.ty, to).map(str::to_string)
        }
        Instr::Binary { op, ty, .. } if op == "frem" => {
            Some(if *ty == Ty::F32 { "fmodf" } else { "fmod" }.to_string())
        }
        Instr::Call {
            call: Call {
                callee: Val::Global(name),
                ..
            },
            ..
        } => {
            let mut parts = name.strip_prefix("llvm.")?.split('.');
            let (base, width) = (parts.next()?, parts.next_back()?);
            Some(if width == "f32" {
                format!("{base}f")
            } else {
                base.to_string()
            })
        }
        _ => None,
    }
}

/// Symbols of the joined module, before any body is emitted.
fn context<'a>(
    program: &'a Module,
    runtime: &Runtime<'_>,
    map: &[Option<u32>],
    data: &ProgramData,
    hosted: usize,
) -> Joined<Context<'a>> {
    let kept = u32::try_from(map.iter().flatten().count() + hosted).map_err(bad)?;
    let mut functions = HashMap::new();
    for (name, old) in &runtime.functions {
        if let Some(index) = map
            .get(usize::try_from(*old).map_err(bad)?)
            .copied()
            .flatten()
        {
            let declared = program.declarations.iter().find(|d| d.name == *name);
            let sym = FuncSym {
                index,
                variadic: declared.is_some_and(|d| d.variadic),
                fixed: declared.map_or(0, |d| d.params.len()),
            };
            let _ = functions.insert((*name).to_string(), sym);
        }
    }
    for (position, function) in program.functions.iter().enumerate() {
        let index = kept + u32::try_from(position).map_err(bad)?;
        let sym = FuncSym {
            index,
            variadic: false,
            fixed: function.params.len(),
        };
        let _ = functions.insert(function.name.clone(), sym);
    }
    let mut addresses: HashMap<String, Address> = data
        .offsets
        .iter()
        .map(|(name, at)| (name.clone(), Address::Program(*at)))
        .collect();
    for global in program
        .globals
        .iter()
        .filter(|global| global.init.is_none())
    {
        let address = runtime
            .address(&global.name)
            .ok_or_else(|| format!("the runtime module has no data symbol `{}`", global.name))?;
        let _ = addresses.insert(global.name.clone(), Address::Runtime(address));
    }
    Ok(Context {
        layout: Layout::new(&program.types),
        functions,
        data: addresses,
        types: TypeTable::new(runtime.type_count),
        slots: Slots::new(runtime.table_size()?),
        stack_pointer: STACK_POINTER,
        data_base: u32::try_from(runtime.global_values.len()).map_err(bad)?,
        program_base: kept,
        hosted: Vec::new(),
    })
}

fn signature(cx: &mut Context<'_>, function: &crate::ir::Function) -> Joined<u32> {
    let mut params = Vec::new();
    for (ty, _) in &function.params {
        params.push(cx.layout.val_type(ty).ok_or_else(|| {
            format!("`{}` takes a {ty:?}, which has no wasm form", function.name)
        })?);
    }
    let results = match cx.layout.resolve(&function.ret) {
        Ty::Void => Vec::new(),
        ret => vec![cx.layout.val_type(ret).ok_or_else(|| {
            format!(
                "`{}` returns a {ret:?}, which has no wasm form",
                function.name
            )
        })?],
    };
    Ok(cx.types.index(params, results))
}

/// `_start`: place the program's data, point the runtime at `main`, run it.
fn start(
    cx: &mut Context<'_>,
    runtime: &Runtime<'_>,
    data: &ProgramData,
    segment: u32,
) -> Joined<Function> {
    let entry = Function::new([]);
    let stub = crate::ir::Function {
        name: RUNTIME_START.to_string(),
        ret: Ty::Void,
        params: Vec::new(),
        blocks: Vec::new(),
        outlined: false,
        inlined: false,
    };
    let mut body = Body::new(cx, &stub)?;
    let size = i32::try_from(data.bytes.len()).map_err(bad)?;
    let base = body.cx.data_base;
    body.ins(Ins::I32Const(size));
    let allocate = body.cx.function(ALLOCATE)?.index;
    body.ins(Ins::Call(allocate));
    body.ins(Ins::GlobalSet(base));
    body.ins(Ins::GlobalGet(base));
    body.ins(Ins::I32Const(0));
    body.ins(Ins::I32Const(size));
    body.ins(Ins::MemoryInit {
        mem: 0,
        data_index: segment,
    });
    body.ins(Ins::DataDrop(segment));
    for fixup in &data.fixups {
        body.ins(Ins::GlobalGet(base));
        body.address(&fixup.value)?;
        body.ins(Ins::I32Store(mem(u64::from(fixup.at))));
    }
    let pointer = runtime
        .address(ENTRY_POINTER)
        .ok_or_else(|| bad("it has no `osprey_direct_entry`"))?;
    body.ins(Ins::I32Const(pointer.cast_signed()));
    body.address(&Val::Global(MAIN.to_string()))?;
    body.ins(Ins::I32Store(mem(0)));
    let run = body.cx.function(RUNTIME_START)?.index;
    body.ins(Ins::Call(run));
    body.ins(Ins::End);
    drop(entry);
    let mut function = Function::new([]);
    for instruction in &body.code {
        let _ = function.instruction(instruction);
    }
    Ok(function)
}

/// Join `program` with the runtime module `bytes`.
pub(crate) fn join(
    program: &Module,
    externals: &BTreeSet<String>,
    bytes: &[u8],
    exports: &[crate::Export<'_>],
) -> Joined<Vec<u8>> {
    let runtime = Runtime::parse(bytes)?;
    let hosted = crate::host::hosted(program, externals, &runtime);
    let allocator = (!hosted.is_empty()).then_some(crate::host::ALLOCATOR);
    let mut roots = Vec::new();
    for name in externals
        .iter()
        .map(String::as_str)
        .chain(exports.iter().map(|export| export.symbol))
        .chain([RUNTIME_START, ALLOCATE])
        .chain(allocator)
    {
        roots.extend(runtime.functions.get(name));
    }
    let map = runtime.reachable(&roots)?;
    let imports = runtime.imports.len();
    let first_host = u32::try_from(map.iter().take(imports).flatten().count()).map_err(bad)?;
    let map = crate::host::make_room(map, imports, hosted.len());
    let layout = Layout::new(&program.types);
    let data = ProgramData::build(&program.globals, &layout)?;
    let mut cx = context(program, &runtime, &map, &data, hosted.len())?;
    crate::host::register(&mut cx, &hosted, first_host)?;
    let mut types = Vec::new();
    let mut bodies = Vec::new();
    for function in &program.functions {
        types.push(signature(&mut cx, function)?);
        bodies.push(Body::new(&mut cx, function)?.finish()?);
    }
    types.push(cx.types.index(Vec::new(), Vec::new()));
    bodies.push(start(&mut cx, &runtime, &data, runtime.data_count)?);
    assemble(&runtime, &map, &cx, &types, &bodies, &data, exports)
}

/// The joined module's inputs, written section by section in wasm's order.
struct Assembly<'r, 'c> {
    runtime: &'r Runtime<'r>,
    map: &'r [Option<u32>],
    cx: &'r Context<'c>,
    types: &'r [u32],
    bodies: &'r [Function],
    module: wasm_encoder::Module,
}

fn assemble(
    runtime: &Runtime<'_>,
    map: &[Option<u32>],
    cx: &Context<'_>,
    types: &[u32],
    bodies: &[Function],
    data: &ProgramData,
    exports: &[crate::Export<'_>],
) -> Joined<Vec<u8>> {
    let mut out = Assembly {
        runtime,
        map,
        cx,
        types,
        bodies,
        module: wasm_encoder::Module::new(),
    };
    out.type_section()?;
    out.import_section();
    out.function_section();
    out.table_section()?;
    out.memory_and_globals()?;
    out.export_section(exports)?;
    out.element_section()?;
    let _ = out.module.section(&DataCountSection {
        count: runtime.data_count + 1,
    });
    out.code_section()?;
    out.data_section(data)?;
    Ok(out.module.finish())
}

impl Assembly<'_, '_> {
    fn kept(&self, old: usize) -> bool {
        self.map.get(old).copied().flatten().is_some()
    }

    fn defined_kept(&self, position: usize) -> bool {
        self.kept(self.runtime.imports.len() + position)
    }

    fn type_section(&mut self) -> Joined<()> {
        let mut section = TypeSection::new();
        if let Some(reader) = self.runtime.types.clone() {
            RoundtripReencoder
                .parse_type_section(&mut section, reader)
                .map_err(bad)?;
        }
        for (params, results) in &self.cx.types.added {
            section
                .ty()
                .function(params.iter().copied(), results.iter().copied());
        }
        let _ = self.module.section(&section);
        Ok(())
    }

    fn import_section(&mut self) {
        let mut imports = ImportSection::new();
        for (old, import) in self.runtime.imports.iter().enumerate() {
            if self.kept(old) {
                let ty = wasm_encoder::EntityType::Function(import.ty);
                let _ = imports.import(import.module, import.name, ty);
            }
        }
        for (name, ty) in &self.cx.hosted {
            let ty = wasm_encoder::EntityType::Function(*ty);
            let _ = imports.import(crate::host::MODULE, name, ty);
        }
        let _ = self.module.section(&imports);
    }

    fn function_section(&mut self) {
        let mut functions = FunctionSection::new();
        for (position, ty) in self.runtime.defined.iter().enumerate() {
            if self.defined_kept(position) {
                let _ = functions.function(*ty);
            }
        }
        for ty in self.types {
            let _ = functions.function(*ty);
        }
        let _ = self.module.section(&functions);
    }

    fn table_section(&mut self) -> Joined<()> {
        let slots = u64::try_from(self.cx.slots.functions.len()).map_err(bad)?;
        let size = u64::from(self.runtime.table_size()?) + slots;
        let mut tables = TableSection::new();
        let element_type = wasm_encoder::RefType::FUNCREF;
        let table = TableType {
            element_type,
            table64: false,
            minimum: size,
            maximum: Some(size),
            shared: false,
        };
        let _ = tables.table(table);
        let _ = self.module.section(&tables);
        Ok(())
    }

    /// The runtime's memory and globals, then the program's data base.
    fn memory_and_globals(&mut self) -> Joined<()> {
        let mut memories = MemorySection::new();
        if let Some(reader) = self.runtime.memories.clone() {
            RoundtripReencoder
                .parse_memory_section(&mut memories, reader)
                .map_err(bad)?;
        }
        let _ = self.module.section(&memories);
        let mut globals = GlobalSection::new();
        if let Some(reader) = self.runtime.globals.clone() {
            RoundtripReencoder
                .parse_global_section(&mut globals, reader)
                .map_err(bad)?;
        }
        let base = GlobalType {
            val_type: ValType::I32,
            mutable: true,
            shared: false,
        };
        let _ = globals.global(base, &ConstExpr::i32_const(0));
        let _ = self.module.section(&globals);
        Ok(())
    }

    fn export_section(&mut self, exposed: &[crate::Export<'_>]) -> Joined<()> {
        let start = self.cx.program_base + u32::try_from(self.bodies.len()).map_err(bad)? - 1;
        let mut exports = ExportSection::new();
        let _ = exports.export("memory", ExportKind::Memory, 0);
        let _ = exports.export(RUNTIME_START, ExportKind::Func, start);
        for export in exposed {
            let function = self.cx.function(export.symbol)?;
            let _ = exports.export(export.name, ExportKind::Func, function.index);
        }
        if !self.cx.hosted.is_empty() {
            let _ = exports.export(crate::host::TABLE, ExportKind::Table, 0);
            if !exposed
                .iter()
                .any(|export| export.name == crate::host::ALLOCATOR)
            {
                let allocator = self.cx.function(crate::host::ALLOCATOR)?;
                let _ = exports.export(crate::host::ALLOCATOR, ExportKind::Func, allocator.index);
            }
        }
        let _ = self.module.section(&exports);
        Ok(())
    }

    fn element_section(&mut self) -> Joined<()> {
        let mut elements = ElementSection::new();
        if let Some(reader) = self.runtime.elements.clone() {
            Renumber { map: self.map }
                .parse_element_section(&mut elements, reader)
                .map_err(bad)?;
        }
        if !self.cx.slots.functions.is_empty() {
            let size = i32::try_from(self.runtime.table_size()?).map_err(bad)?;
            let slots = Elements::Functions(self.cx.slots.functions.as_slice().into());
            let _ = elements.active(None, &ConstExpr::i32_const(size), slots);
        }
        let _ = self.module.section(&elements);
        Ok(())
    }

    fn code_section(&mut self) -> Joined<()> {
        let mut code = CodeSection::new();
        let mut renumber = Renumber { map: self.map };
        for (position, body) in self.runtime.bodies.iter().enumerate() {
            if self.defined_kept(position) {
                renumber
                    .parse_function_body(&mut code, body.clone())
                    .map_err(bad)?;
            }
        }
        for body in self.bodies {
            let _ = code.function(body);
        }
        let _ = self.module.section(&code);
        Ok(())
    }

    fn data_section(&mut self, data: &ProgramData) -> Joined<()> {
        let mut segments = DataSection::new();
        if let Some(reader) = self.runtime.data.clone() {
            RoundtripReencoder
                .parse_data_section(&mut segments, reader)
                .map_err(bad)?;
        }
        let _ = segments.passive(data.bytes.iter().copied());
        let _ = self.module.section(&segments);
        Ok(())
    }
}
