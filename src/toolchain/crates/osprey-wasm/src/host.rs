//! `FerroUI`'s C ABI as imports of the joined module [FERROUI-WASM]: a program's `ferro_*` externs,
//! which no runtime module defines, are functions the page supplies from `FerroUI`'s browser library
//! (`src/osprey/examples/wasm/ferroui-host.mjs`). They take the function indices right after the
//! runtime's kept imports, and the module publishes its table and allocator so `FerroUI` can call
//! back into it and hand it strings.

use crate::context::{Context, FuncSym};
use crate::ir::{Declaration, Module, Ty};
use crate::runtime::Runtime;
use std::collections::BTreeSet;
use std::sync::LazyLock;

/// The import module the page fills with `FerroUI`'s C ABI.
pub(crate) const MODULE: &str = "ferroui";
/// The program's function table, through which `FerroUI` calls the program's callbacks.
pub(crate) const TABLE: &str = "__indirect_function_table";
/// The allocator the page copies `FerroUI`'s strings into the program's memory with.
pub(crate) const ALLOCATOR: &str = "osp_alloc";

static FERROUI_EXTERNS: LazyLock<BTreeSet<&'static str>> = LazyLock::new(|| {
    [
        include_str!("../../../../osprey/packages/ferroui/src/abi.osp"),
        include_str!("../../../../osprey/packages/ferroui/src/core.osp"),
    ]
    .into_iter()
    .flat_map(str::lines)
    .filter_map(|line| line.strip_prefix("extern fn "))
    .filter_map(|declaration| declaration.split_once('(').map(|(name, _)| name))
    .collect()
});

/// Whether an extern is a function of `FerroUI`'s C ABI.
#[must_use]
pub fn is_ferroui_import(name: &str) -> bool {
    name.starts_with("ferro_") && FERROUI_EXTERNS.contains(name)
}

/// Whether a target with `FerroUI` imports accepts the extern: `FerroUI`'s C ABI, or the runtime's FFI
/// cells (`osprey_ffi_*`, `ffi_runtime.c`) that @osprey/ferroui declares beside it.
#[must_use]
pub fn is_ferroui_extern(name: &str) -> bool {
    FERROUI_EXTERNS.contains(name)
}

/// The program's `FerroUI` externs, in declaration order.
pub(crate) fn hosted<'p>(
    program: &'p Module,
    externals: &BTreeSet<String>,
    runtime: &Runtime<'_>,
) -> Vec<&'p Declaration> {
    program
        .declarations
        .iter()
        .filter(|d| is_ferroui_import(&d.name) && externals.contains(&d.name))
        .filter(|d| !runtime.functions.contains_key(d.name.as_str()))
        .collect()
}

/// `map` with `extra` function indices free after the runtime's `imports`.
pub(crate) fn make_room(map: Vec<Option<u32>>, imports: usize, extra: usize) -> Vec<Option<u32>> {
    let extra = u32::try_from(extra).unwrap_or(u32::MAX);
    map.into_iter()
        .enumerate()
        .map(|(old, new)| new.map(|index| if old < imports { index } else { index + extra }))
        .collect()
}

/// Gives each `FerroUI` extern its import index (from `first`) and its signature.
pub(crate) fn register(
    cx: &mut Context<'_>,
    hosted: &[&Declaration],
    first: u32,
) -> Result<(), String> {
    for (offset, declaration) in (first..).zip(hosted) {
        let mut params = Vec::new();
        for ty in &declaration.params {
            params.push(cx.layout.val_type(ty).ok_or_else(|| {
                format!(
                    "FerroUI's `{}` takes a {ty:?}, which has no wasm form",
                    declaration.name
                )
            })?);
        }
        let results = match cx.layout.resolve(&declaration.ret) {
            Ty::Void => Vec::new(),
            ret => vec![cx.layout.val_type(ret).ok_or_else(|| {
                format!(
                    "FerroUI's `{}` returns a {ret:?}, which has no wasm form",
                    declaration.name
                )
            })?],
        };
        let ty = cx.types.index(params, results);
        let sym = FuncSym {
            index: offset,
            variadic: false,
            fixed: declaration.params.len(),
        };
        let _ = cx.functions.insert(declaration.name.clone(), sym);
        cx.hosted.push((declaration.name.clone(), ty));
    }
    Ok(())
}
