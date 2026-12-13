//! Inline a checked scalar primitive at the success edge of a Wasm abort guard.

use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::Value;

pub(crate) fn call(cg: &mut Codegen, name: &str, args: &[Value]) -> Result<Option<Value>> {
    // An intervening instruction or block invalidates the observed zero.
    // Inlining can enlarge a self-tail loop's spill frame on non-tail recursion.
    if cg.abort.wasm_clear_at != Some(cg.emission_position())
        || cg.local_try.is_some()
        || cg.tail.active.is_some()
        || cg.abort_mod.has_timed_spawn
        || cg.abort_mod.arith_trace_file.is_some()
    {
        return Ok(None);
    }
    let (Some(&stem), [left, right]) = (cg.arith_summaries.wasm_primitives.get(name), args) else {
        return Ok(None);
    };
    let result = crate::arithmetic::binary(cg, stem, left.clone(), right.clone())?;
    cg.abort.wasm_clear_at = Some(cg.emission_position());
    Ok(Some(result))
}
