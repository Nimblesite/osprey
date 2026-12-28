//! A failure read as an `any` ([ERR-PAYLOAD], [TYPE-ANY-REIFIED]).
//!
//! An `Error` keeps its payload whole, at the type it was built with
//! ([`super::typed`]). A record, a `None` or a `Result` with an open side is another
//! block as an `any`, so the arm of its type declines the box the `Error` holds. A
//! reader at `any` asks `@osp.any.erased` for the box the value has as an `any`.
//! That function names every such failure the module builds, so it is defined last.
//! A module that reads a failure as an `any` and builds none of those pays nothing
//! ([TYPE-ANY-ZERO-COST]): the box is read as it is, and only when one turns up is
//! the module lowered again with the call in place.

use super::{box_any, desc_operand, descriptor, load_box, owned_call, typed, DescKey};
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::{LType, Value};

/// The emitted `box -> box` function a reader calls.
const ERASED_FN: &str = "osp.any.erased";

/// What [`define_erased`] needs to know of the whole module.
#[derive(Default)]
pub(super) struct Whole {
    /// The [`DescKey::Typed`] key of each failure kept whole, in order of building.
    built: Vec<String>,
    /// Whether anything reads a failure as an `any`.
    read: bool,
    /// Whether a reader calls [`ERASED_FN`].
    pub(super) converts: bool,
}

/// The descriptor of the failure `v`, whose form as an `any` is another block.
pub(super) fn key(cg: &mut Codegen, v: &Value) -> DescKey {
    let key = typed::key(cg, v);
    if let DescKey::Typed(name) = &key
        && !cg.anys.whole.built.contains(name)
    {
        cg.anys.whole.built.push(name.clone());
    }
    key
}

/// The box of a failure as the `any` it is, owned by the current region.
pub(crate) fn erased(cg: &mut Codegen, boxed: &str) -> Value {
    cg.anys.whole.read = true;
    if cg.anys.whole.converts {
        return owned_call(cg, LType::Any, ERASED_FN, boxed);
    }
    // One of two owners holds it: the Result or the new box of a text.
    crate::arc::retain_operand(cg, boxed);
    let erased = Value::new(boxed, LType::Any);
    crate::arc::own(cg, &erased);
    erased
}

/// Whether the module reads a failure as an `any` and builds one that is another
/// block as an `any`, but was lowered without the call that converts it.
pub(crate) fn misses_conversion(cg: &Codegen) -> bool {
    let whole = &cg.anys.whole;
    whole.read && !whole.built.is_empty() && !cg.anys.whole.converts
}

/// Define `@osp.any.erased` where the module calls it: one test for each failure
/// kept whole, and every other box as it is.
pub(crate) fn define_erased(cg: &mut Codegen) -> Result<()> {
    if !(cg.anys.whole.read && cg.anys.whole.converts) {
        return Ok(());
    }
    let mut converters = Vec::new();
    // Converting a failure can build another one inside it.
    while let Some(key) = cg.anys.whole.built.get(converters.len()).cloned() {
        converters.push(define_converter(cg, key, converters.len())?);
    }
    let saved = cg.enter_nested_fn();
    let (desc, payload) = load_box(cg, "%box");
    for (known, converter) in converters {
        let same = cg.emit_reg(format!("icmp eq i8* {desc}, {}", desc_operand(&known)));
        let (hit, next) = (cg.fresh_label(), cg.fresh_label());
        cg.emit(format!("br i1 {same}, label %{hit}, label %{next}"));
        cg.start_block(&hit);
        let made = cg.emit_reg(format!("call i8* @{converter}(i64 {payload})"));
        cg.emit(format!("ret i8* {made}"));
        cg.start_block(&next);
    }
    crate::arc::retain_operand(cg, "%box");
    cg.emit("ret i8* %box");
    cg.exit_nested_fn(saved, "i8*", ERASED_FN, &[(LType::Ptr, "box".into())]);
    Ok(())
}

/// The descriptor of the failure `key` and the function that gives its payload word
/// as an owned `any`.
fn define_converter(cg: &mut Codegen, key: String, serial: usize) -> Result<(String, String)> {
    let proto = cg.anys.typed.get(&key).cloned();
    let proto = proto.unwrap_or_else(Value::unit);
    let known = descriptor(cg, &DescKey::Typed(key))?;
    let name = format!("{ERASED_FN}.{serial}");
    let saved = cg.enter_nested_fn();
    let whole = typed::restore(cg, "%payload", &proto);
    let made = box_any(cg, whole)?;
    crate::arc::epilogue(cg, Some(&made));
    cg.emit(format!("ret i8* {}", made.operand));
    cg.exit_nested_fn(saved, "i8*", &name, &[(LType::I64, "payload".into())]);
    Ok((known, name))
}
