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

/// The two blocks under comparison, by their pointers.
type Blocks = (String, String);

/// The same slot of both blocks.
fn slots(cg: &mut Codegen, blocks: &Blocks, index: usize, ty: &str) -> (String, String) {
    let first = slot(cg, &blocks.0, index, ty);
    (first, slot(cg, &blocks.1, index, ty))
}

/// A `Result`: the same discriminant, then the slot that discriminant fills.
pub(super) fn compare_result(
    cg: &mut Codegen,
    (success, failure): (&Type, &Type),
    (a, b): (&str, &str),
) -> Result<String> {
    let first = typed_ptr(cg, a, RESULT_STRUCT);
    let blocks = (first, typed_ptr(cg, b, RESULT_STRUCT));
    let res = true_slot(cg);
    let arms = dispatch(cg, &blocks, &res);
    cg.start_block(&arms.success);
    let same = same_word(cg, success, &blocks)?;
    settle(cg, &res, &same, &arms.join);
    compare_errors(cg, failure, &blocks, (&arms, &res))?;
    cg.start_block(&arms.join);
    Ok(load_slot(cg, &res))
}

/// The arms of two failures: typed errors, then text ones.
fn compare_errors(
    cg: &mut Codegen,
    failure: &Type,
    blocks: &Blocks,
    (arms, res): (&Arms, &str),
) -> Result<()> {
    cg.start_block(&arms.typed);
    let same = same_box(cg, failure, blocks)?;
    settle(cg, res, &same, &arms.join);
    cg.start_block(&arms.text);
    let same = same_text(cg, blocks);
    settle(cg, res, &same, &arms.join);
    Ok(())
}

/// Two successes: equal words in their first slots.
fn same_word(cg: &mut Codegen, success: &Type, blocks: &Blocks) -> Result<String> {
    let words = slots(cg, blocks, 0, "i64");
    compare_word(cg, success, &words.0, &words.1)
}

/// Two typed errors: equal words in their boxes.
fn same_box(cg: &mut Codegen, failure: &Type, blocks: &Blocks) -> Result<String> {
    let boxes = slots(cg, blocks, 2, "i8*");
    let first = crate::anybox::typed_word(cg, &boxes.0);
    let second = crate::anybox::typed_word(cg, &boxes.1);
    compare_word(cg, failure, &first, &second)
}

/// Branch on the two discriminants: unequal ones write `0` and rejoin, equal
/// ones enter the arm they name.
fn dispatch(cg: &mut Codegen, blocks: &Blocks, res: &str) -> Arms {
    let discs = slots(cg, blocks, 1, "i8");
    let arms = Arms {
        success: cg.fresh_label(),
        typed: cg.fresh_label(),
        text: cg.fresh_label(),
        join: cg.fresh_label(),
    };
    let (alike, differ, failed) = (cg.fresh_label(), cg.fresh_label(), cg.fresh_label());
    branch(cg, &discs, (&alike, &differ));
    cg.start_block(&differ);
    settle(cg, res, "0", &arms.join);
    cg.start_block(&alike);
    let of = |disc: &str| (discs.0.clone(), disc.to_owned());
    branch(cg, &of("0"), (&arms.success, &failed));
    cg.start_block(&failed);
    branch(cg, &of(TYPED_ERROR), (&arms.typed, &arms.text));
    arms
}

/// Go to the first label when both discriminants are the same, or else to the second.
fn branch(cg: &mut Codegen, discs: &(String, String), (same, other): (&str, &str)) {
    let equal = cg.emit_reg(format!("icmp eq i8 {}, {}", discs.0, discs.1));
    cg.emit(format!("br i1 {equal}, label %{same}, label %{other}"));
}

/// Close an arm: write its answer and rejoin.
fn settle(cg: &mut Codegen, res: &str, same: &str, join: &str) {
    cg.emit(format!("store i1 {same}, i1* {res}"));
    cg.emit(format!("br label %{join}"));
}

/// Two text errors: equal messages, a missing one reading as [`NO_MESSAGE`].
fn same_text(cg: &mut Codegen, blocks: &Blocks) -> String {
    let fallback = cg.string_constant(NO_MESSAGE).operand;
    let [left, right] = [&blocks.0, &blocks.1].map(|block| {
        let raw = slot(cg, block, 2, "i8*");
        let missing = cg.emit_reg(format!("icmp eq i8* {raw}, null"));
        cg.emit_reg(format!("select i1 {missing}, i8* {fallback}, i8* {raw}"))
    });
    let order = cg.call("i32", "osp_string_compare", "i8*, i8*", &[&left, &right]);
    cg.emit_reg(format!("icmp eq i32 {order}, 0"))
}
