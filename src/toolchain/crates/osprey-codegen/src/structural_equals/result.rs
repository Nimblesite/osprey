//! The `Result<T, E>` half of a comparator body ([`super`]). Implements
//! [BUILTIN-STRUCTURAL-EQUALS]: "both are `Success` with equal values or both
//! are `Error` with equal errors", and "a `Success` never equals a `Error`".
//!
//! Both operands are borrowed `{ i64 bits, i8 disc, i8* errmsg }` blocks
//! ([`crate::result`], [ERR-PAYLOAD]). Equal discriminants are required first,
//! so a typed box is never read as text nor text as a box; then the one arm
//! that discriminant names compares its slot: the success word at `T`, the
//! typed error's boxed word at `E`, or the error text.

use super::{compare_word, load_slot, true_slot, typed_ptr, Codegen, Result, Type};
use crate::llty::RESULT_STRUCT;
use crate::result::TYPED_ERROR;

/// What a message-less `Error` reads as wherever its message is bound
/// ([`crate::result::load_errmsg_str`]), so it compares as that text too.
const NO_MESSAGE: &str = "Error";

/// The three arms of one comparison and the block they all rejoin at.
struct Arms {
    success: String,
    typed: String,
    text: String,
    join: String,
}

/// One slot of a `Result` block, loaded at its own LLVM type.
fn slot(cg: &mut Codegen, block: &str, index: usize, ty: &str) -> String {
    let at = cg.emit_reg(format!(
        "getelementptr {RESULT_STRUCT}, {RESULT_STRUCT}* {block}, i32 0, i32 {index}"
    ));
    cg.emit_reg(format!("load {ty}, {ty}* {at}"))
}

/// A `Result`: the same discriminant, then the slot that discriminant fills.
pub(super) fn compare_result(
    cg: &mut Codegen,
    success: &Type,
    failure: &Type,
    a: &str,
    b: &str,
) -> Result<String> {
    let blocks = (
        typed_ptr(cg, a, RESULT_STRUCT),
        typed_ptr(cg, b, RESULT_STRUCT),
    );
    let res = true_slot(cg);
    let arms = dispatch(cg, &blocks, &res);
    cg.start_block(&arms.success);
    let words = (slot(cg, &blocks.0, 0, "i64"), slot(cg, &blocks.1, 0, "i64"));
    let same = compare_word(cg, success, &words.0, &words.1)?;
    settle(cg, &res, &same, &arms.join);
    cg.start_block(&arms.typed);
    let boxes = (slot(cg, &blocks.0, 2, "i8*"), slot(cg, &blocks.1, 2, "i8*"));
    let words = (
        crate::anybox::typed_word(cg, &boxes.0),
        crate::anybox::typed_word(cg, &boxes.1),
    );
    let same = compare_word(cg, failure, &words.0, &words.1)?;
    settle(cg, &res, &same, &arms.join);
    cg.start_block(&arms.text);
    let same = same_text(cg, &blocks);
    settle(cg, &res, &same, &arms.join);
    cg.start_block(&arms.join);
    Ok(load_slot(cg, &res))
}

/// Branch on the two discriminants: unequal ones write `0` and rejoin, equal
/// ones enter the arm they name.
fn dispatch(cg: &mut Codegen, blocks: &(String, String), res: &str) -> Arms {
    let discs = (slot(cg, &blocks.0, 1, "i8"), slot(cg, &blocks.1, 1, "i8"));
    let arms = Arms {
        success: cg.fresh_label(),
        typed: cg.fresh_label(),
        text: cg.fresh_label(),
        join: cg.fresh_label(),
    };
    let (alike, differ, failed) = (cg.fresh_label(), cg.fresh_label(), cg.fresh_label());
    let same = cg.emit_reg(format!("icmp eq i8 {}, {}", discs.0, discs.1));
    cg.emit(format!("br i1 {same}, label %{alike}, label %{differ}"));
    cg.start_block(&differ);
    settle(cg, res, "0", &arms.join);
    cg.start_block(&alike);
    let succeeded = cg.emit_reg(format!("icmp eq i8 {}, 0", discs.0));
    cg.emit(format!(
        "br i1 {succeeded}, label %{}, label %{failed}",
        arms.success
    ));
    cg.start_block(&failed);
    let boxed = cg.emit_reg(format!("icmp eq i8 {}, {TYPED_ERROR}", discs.0));
    cg.emit(format!(
        "br i1 {boxed}, label %{}, label %{}",
        arms.typed, arms.text
    ));
    arms
}

/// Close an arm: write its answer and rejoin.
fn settle(cg: &mut Codegen, res: &str, same: &str, join: &str) {
    cg.emit(format!("store i1 {same}, i1* {res}"));
    cg.emit(format!("br label %{join}"));
}

/// Two text errors: equal messages, a missing one reading as [`NO_MESSAGE`].
fn same_text(cg: &mut Codegen, blocks: &(String, String)) -> String {
    let fallback = cg.string_constant(NO_MESSAGE).operand;
    let [left, right] = [&blocks.0, &blocks.1].map(|block| {
        let raw = slot(cg, block, 2, "i8*");
        let missing = cg.emit_reg(format!("icmp eq i8* {raw}, null"));
        cg.emit_reg(format!("select i1 {missing}, i8* {fallback}, i8* {raw}"))
    });
    let order = cg.call("i32", "osp_string_compare", "i8*, i8*", &[&left, &right]);
    cg.emit_reg(format!("icmp eq i32 {order}, 0"))
}
