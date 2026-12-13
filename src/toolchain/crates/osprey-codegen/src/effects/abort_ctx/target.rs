use super::{ctx_ptr, field_ptr, MOD_WASM_TARGET};
use crate::builder::Codegen;

const WASM_TARGET: &str = "@__osprey_abort_target";

/// Only LLVM wasm32 uses a WebAssembly global for the pending target.
pub(in crate::effects) fn wasm_target_address(cg: &mut Codegen) -> Option<&'static str> {
    if !cg.abort_mod.wasm_abort_target_global {
        return None;
    }
    if cg.abort_mod.take_once(MOD_WASM_TARGET) {
        cg.add_global(format!(
            "{WASM_TARGET} = internal addrspace(1) global i64 0"
        ));
    }
    Some("i64 addrspace(1)* @__osprey_abort_target")
}

/// The typed LLVM operand for the pending target. When the caller has no
/// context pointer yet, obtain the existing field-zero pointer directly.
pub(crate) fn abort_target_address(cg: &mut Codegen, ctx_p: Option<&str>) -> String {
    if let Some(address) = wasm_target_address(cg) {
        return address.to_owned();
    }
    let ptr = if let Some(ctx_p) = ctx_p {
        field_ptr(cg, ctx_p, 0)
    } else {
        let raw = ctx_ptr(cg);
        cg.emit_reg(format!("bitcast i8* {raw} to i64*"))
    };
    format!("i64* {ptr}")
}
