//! A `Result` block and its typed `Error` payload read at a checked type.
//! Implements [ERR-PAYLOAD].

use super::{load_disc, load_errmsg, TYPED_ERROR};
use crate::builder::Codegen;
use crate::llty::{LType, Value};

/// The payload word of a typed Error read back as `ty`; zero on every other
/// discriminant, whose slot holds no box.
pub(super) fn typed_error_payload(cg: &mut Codegen, v: &Value, ty: &osprey_types::Type) -> Value {
    let slot = load_errmsg(cg, v);
    if crate::types::ltype_of(ty) == LType::Any {
        let mut erased = Value::new(slot.operand, LType::Any);
        erased.inferred_type = Some(ty.clone());
        return erased;
    }
    let (typed, plain, end) = typed_branch(cg, v);
    cg.start_block(&typed);
    let word = crate::anybox::typed_word(cg, &slot.operand);
    let from_typed = cg.snapshot_to(&end);
    cg.start_block(&plain);
    let from_plain = cg.snapshot_to(&end);
    cg.start_block(&end);
    let word = cg.emit_reg(format!(
        "phi i64 [ {word}, %{from_typed} ], [ 0, %{from_plain} ]"
    ));
    value_of_word(cg, &word, ty)
}

/// Branch on whether `v` is a typed Error: `(typed, plain, end)` labels.
pub(super) fn typed_branch(cg: &mut Codegen, v: &Value) -> (String, String, String) {
    let disc = load_disc(cg, v);
    let typed = cg.emit_reg(format!("icmp eq i8 {disc}, {TYPED_ERROR}"));
    cg.diamond(&typed)
}

/// A machine word read as a value of the checked type `ty`.
fn value_of_word(cg: &mut Codegen, word: &str, ty: &osprey_types::Type) -> Value {
    if ty.is_named(osprey_types::names::RESULT) {
        let block = cg.emit_reg(format!(
            "inttoptr i64 {word} to {}",
            crate::llty::result_pointer()
        ));
        return typed_result(cg, block, ty);
    }
    let owner = crate::types::owner_name(&cg.prog, ty);
    let mut value =
        crate::conv::unbox_from_i64(cg, word, crate::types::ltype_of(ty)).with_owner(owner);
    value.inferred_type = Some(ty.clone());
    value
}

/// The Result block `block` as a value of the checked Result type `ty`.
pub(crate) fn typed_result(cg: &Codegen, block: String, ty: &osprey_types::Type) -> Value {
    let mut whole = Value::result(block, crate::types::ltype_of(ty));
    whole.payload_owner = crate::types::result_payload_owner(&cg.prog, ty);
    whole.inferred_type = Some(ty.clone());
    whole
}
