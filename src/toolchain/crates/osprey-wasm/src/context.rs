//! What a function body needs to know about the module it is emitted into:
//! where every function and global lives in the joined module.

use crate::layout::Layout;
use std::collections::HashMap;
use wasm_encoder::ValType;

/// A function of the joined module.
#[derive(Debug, Clone, Copy)]
pub(crate) struct FuncSym {
    /// Its index in the joined module's function space.
    pub(crate) index: u32,
    /// The compiler declared it with `...`.
    pub(crate) variadic: bool,
    /// The number of declared parameters.
    pub(crate) fixed: usize,
}

/// Where a global's bytes are.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Address {
    /// An offset into the program's data, which is placed at run time.
    Program(u32),
    /// A fixed address inside the runtime module's memory.
    Runtime(u32),
}

/// Function signatures of the joined module, appended after the runtime's own.
pub(crate) struct TypeTable {
    first: u32,
    pub(crate) added: Vec<(Vec<ValType>, Vec<ValType>)>,
}

impl TypeTable {
    pub(crate) fn new(first: u32) -> Self {
        Self {
            first,
            added: Vec::new(),
        }
    }

    pub(crate) fn index(&mut self, params: Vec<ValType>, results: Vec<ValType>) -> u32 {
        let wanted = (params, results);
        let at = self
            .added
            .iter()
            .position(|have| *have == wanted)
            .unwrap_or_else(|| {
                self.added.push(wanted);
                self.added.len() - 1
            });
        self.first + u32::try_from(at).unwrap_or(u32::MAX)
    }
}

/// Table slots for functions whose address the program takes.
pub(crate) struct Slots {
    first: u32,
    /// Function indices, in slot order.
    pub(crate) functions: Vec<u32>,
    by_name: HashMap<String, u32>,
}

impl Slots {
    pub(crate) fn new(first: u32) -> Self {
        Self {
            first,
            functions: Vec::new(),
            by_name: HashMap::new(),
        }
    }

    pub(crate) fn slot(&mut self, name: &str, function: u32) -> u32 {
        if let Some(slot) = self.by_name.get(name) {
            return *slot;
        }
        let slot = self.first + u32::try_from(self.functions.len()).unwrap_or(u32::MAX);
        self.functions.push(function);
        let _ = self.by_name.insert(name.to_string(), slot);
        slot
    }
}

pub(crate) struct Context<'a> {
    pub(crate) layout: Layout<'a>,
    pub(crate) functions: HashMap<String, FuncSym>,
    pub(crate) data: HashMap<String, Address>,
    pub(crate) types: TypeTable,
    pub(crate) slots: Slots,
    /// The global index of the runtime's shadow stack pointer.
    pub(crate) stack_pointer: u32,
    /// The global index holding the address of the program's data.
    pub(crate) data_base: u32,
    /// The function index of the program's first function: after every import and runtime function.
    pub(crate) program_base: u32,
    /// `FerroUI`'s C ABI functions the module imports, with their type indices [FERROUI-WASM].
    pub(crate) hosted: Vec<(String, u32)>,
}

impl Context<'_> {
    pub(crate) fn function(&self, name: &str) -> Result<FuncSym, String> {
        self.functions.get(name).copied().ok_or_else(|| {
            format!("the runtime module has no function `{name}`, so the program cannot call it")
        })
    }
}
