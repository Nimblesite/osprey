//! The single "declare + call" emission seam. Every runtime / libc builtin in
//! `collections.rs`, `strings.rs`, `iter.rs`, … goes through here instead of
//! repeating the `add_extern(declare …)` + `fresh_reg` + `emit("… = call …")`
//! triple by hand. `params` is the LLVM parameter-type list (`"i8*, i64"`);
//! `args` the rendered operands, one per parameter in the same order.

use crate::builder::Codegen;

/// Pure read-only C runtime struct queries (never touch ARC caches or locks):
/// `readonly nounwind willreturn` lets LLVM DCE dead queries and CSE loads.
const READONLY_RUNTIME_QUERIES: [&str; 9] = [
    "osprey_list_length",
    "osprey_list_elem_managed",
    "osprey_list_in_bounds",
    "osprey_list_get",
    "osprey_map_length",
    "osprey_map_key_managed",
    "osprey_map_value_managed",
    "osprey_map_contains",
    "osprey_map_get",
];

/// Non-throwing string queries that may probe `osp_mem_string_length` (updating
/// ARC lookup caches or taking `g_arc_mutex` in MT mode): `nounwind willreturn`
/// without `readonly`.
const NOUNWIND_RUNTIME_QUERIES: [&str; 8] = [
    "osp_strlen",
    "osp_string_is_empty",
    "osp_string_starts_with",
    "osp_string_ends_with",
    "osp_string_index_of",
    "osp_string_compare",
    "osp_string_byte_length",
    "osp_string_index_of_byte",
];

/// Render `declare {ret} @{cname}({params})` once (idempotent) and the typed
/// argument list `{ty} {op}, …` shared by [`Codegen::call`] / [`Codegen::call_void`].
fn declare_and_args(
    cg: &mut Codegen,
    ret: &str,
    cname: &str,
    params: &str,
    args: &[&str],
) -> String {
    let attrs = if READONLY_RUNTIME_QUERIES.contains(&cname) {
        " readonly nounwind willreturn"
    } else if NOUNWIND_RUNTIME_QUERIES.contains(&cname) {
        " nounwind willreturn"
    } else {
        ""
    };
    cg.add_extern(format!("declare {ret} @{cname}({params}){attrs}"));
    params
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .zip(args.iter())
        .map(|(ty, op)| format!("{ty} {op}"))
        .collect::<Vec<_>>()
        .join(", ")
}

impl Codegen {
    /// C narrow integers carry target ABI extension attributes [FFI-NUMERIC-WIDTH].
    /// Host-adapted imports get these on their boundary thunk instead.
    pub(crate) fn foreign_extension(&self, name: &str, ty: crate::llty::LType) -> &'static str {
        if self.import_abi != crate::builder::ImportAbi::Direct
            || !self.extern_params.contains_key(name)
        {
            return "";
        }
        self.c_scalar_extension(ty)
    }

    pub(crate) fn c_scalar_extension(&self, ty: crate::llty::LType) -> &'static str {
        if self.pointer_bytes != 4
            && cfg!(any(
                target_os = "windows",
                all(target_os = "linux", target_arch = "aarch64")
            ))
        {
            return "";
        }
        match ty {
            crate::llty::LType::Num(numeric) => numeric.c_extension(),
            _ => "",
        }
    }

    pub(crate) fn foreign_return(&self, name: &str) -> String {
        let ty = if self.fn_ret_result_inner(name).is_some() {
            crate::llty::LType::Ptr
        } else {
            self.fn_ret_ltype(name).unwrap_or(crate::llty::LType::I64)
        };
        format!(
            "{}{}",
            self.foreign_extension(name, ty),
            self.fn_ret_spelling(name)
        )
    }

    pub(crate) fn foreign_parameter(&self, name: &str, value: &crate::llty::Value) -> String {
        format!(
            "{} {}",
            value.llvm_ty(),
            self.foreign_extension(name, value.ty)
        )
        .trim_end()
        .to_owned()
    }

    /// Declare `cname` and emit `r = call {ret} @{cname}(args)`, returning the
    /// result register `r`.
    pub(crate) fn call(&mut self, ret: &str, cname: &str, params: &str, args: &[&str]) -> String {
        let typed = declare_and_args(self, ret, cname, params, args);
        self.emit_call_result(ret, cname, &typed)
    }

    /// Declare `cname` and emit a `void` call (no result register).
    pub(crate) fn call_void(&mut self, cname: &str, params: &str, args: &[&str]) {
        let typed = declare_and_args(self, "void", cname, params, args);
        drop(self.emit_call_result("void", cname, &typed));
    }

    /// C `void` has no SSA result; its Osprey Unit value is the scalar zero.
    pub(crate) fn emit_call_result(&mut self, ret: &str, name: &str, typed: &str) -> String {
        let instruction = format!("call {ret} @{name}({typed})");
        if ret == "void" {
            self.emit(instruction);
            String::from("0")
        } else {
            self.emit_reg(instruction)
        }
    }
}
