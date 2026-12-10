//! List pattern lowering.
use super::{
    bind_value, close_chain, finish_checked_arm, finish_phi, match_state, open_guarded_arm,
};
use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::{LType, Value};
use osprey_ast::{Expr, MatchArm, Pattern};

/// List-pattern match: each arm is length-guarded — `== n` for a fixed-length
/// `[a, b]`, `>= n` for a `[a, ...rest]` — then its prefix elements and tail are
/// bound from the runtime list. Coexists with a trailing catch-all
/// (`xs => …` / `_`). Implements [TYPE-LIST-PATTERNS].
///
/// A flat list **literal** is a different layout from an `OspreyList` handle, so
/// the scrutinee is rebuilt into a runtime list first (a no-op for one that
/// already is). Without that, `osprey_list_length` read the literal's foreign
/// `{ i64, i8* }` header and the program **segfaulted** — reachable from ordinary
/// code, since `fn headOf(xs) = match xs { [] => -1  [h, ...t] => h }` crashed on
/// `headOf([7, 8])` while the same call on a `listAppend` chain worked.
///
/// The catch-all arm binds the ORIGINAL scrutinee, not the rebuilt list: a
/// literal bound by `xs => xs[0]` must keep the literal layout, because
/// [`crate::listlit::gen_index`] reads its element type off the literal's owner
/// tag. A literal carries no `payload_owner`, so the rebuilt value loses no
/// element-owner information the guarded arms could have used.
pub(super) fn gen_list_match(
    cg: &mut Codegen,
    disc: &Value,
    scrut_ident: Option<&str>,
    arms: &[MatchArm],
) -> Result<Value> {
    let original = crate::cast::coerce_to(cg, disc.clone(), LType::Ptr)?;
    let list_val = runtime(cg, disc.clone())?;
    let len = inline_list_length(cg, &list_val.operand);
    let (end, mut phi_in, last, mark) = match_state(cg, arms);

    for (i, arm) in arms.iter().enumerate() {
        let Pattern::List { elements, rest } = &arm.pattern else {
            close_chain(
                cg,
                &arm.pattern,
                arm,
                &original,
                &mut phi_in,
                "non-list arm in list match",
            )?;
            break;
        };
        let n = elements.len();
        let op = if rest.is_some() { "sge" } else { "eq" };
        let cond = cg.emit_reg(format!("icmp {op} i64 {len}, {n}"));
        let next_lbl = open_guarded_arm(cg, &cond);
        let captured = super::nested::elements(cg, &list_val, elements, &next_lbl)?;
        finish_checked_arm(cg, arm, &mut phi_in, &next_lbl, i == last, |cg| {
            super::nested::bind(cg, captured)?;
            let tail = rest
                .as_deref()
                .filter(|name| *name != "_" && body_references(&arm.body, name));
            let stack =
                tail.is_some_and(|name| can_stack_view(cg, scrut_ident, elements, &arm.body, name));
            bind_list_arm_mode(cg, &list_val, &[], tail, n, stack);
            Ok(())
        })?;
    }
    finish_phi(cg, &phi_in, &end, mark)
}

/// Inline null-checked load of `OspreyList.length` (at byte offset 0).
fn inline_list_length(cg: &mut Codegen, list_ptr: &str) -> String {
    let is_null = cg.emit_reg(format!("icmp eq i8* {list_ptr}, null"));
    let (null_bb, non_null_bb, done_bb) = cg.diamond(&is_null);
    cg.start_block(&null_bb);
    cg.emit(format!("br label %{done_bb}"));
    cg.start_block(&non_null_bb);
    let p = cg.emit_reg(format!("bitcast i8* {list_ptr} to i64*"));
    let n = cg.emit_reg(format!("load i64, i64* {p}"));
    cg.emit(format!("br label %{done_bb}"));
    cg.start_block(&done_bb);
    cg.emit_reg(format!(
        "phi i64 [ 0, %{null_bb} ], [ {n}, %{non_null_bb} ]"
    ))
}

fn body_references(body: &Expr, name: &str) -> bool {
    let mut free = std::collections::BTreeSet::new();
    osprey_ast::freevars::free_idents(body, &mut free);
    free.contains(name)
}

fn can_stack_view(
    cg: &Codegen,
    scrut_ident: Option<&str>,
    elements: &[Pattern],
    body: &Expr,
    tail_name: &str,
) -> bool {
    if !crate::arc::expr_non_escaping(cg, body, tail_name) {
        return false;
    }
    if let Some(scrut) = scrut_ident
        && scrut != tail_name
        && !crate::arc::expr_non_escaping(cg, body, scrut)
    {
        return false;
    }
    if let Some(loop_state) = &cg.tail.active {
        if let Some(scrut) = scrut_ident
            && scrut != tail_name
            && !elements.iter().any(|p| {
                osprey_ast::freevars::pattern_bindings(p)
                    .iter()
                    .any(|b| b == scrut)
            })
            && body_references(body, scrut)
        {
            return false;
        }
        if body_references(body, &loop_state.name) {
            return scrut_ident.is_some_and(|s| loop_state.is_borrowed_view(s));
        }
    }
    true
}

/// Bind a matched list arm's prefix elements (`osprey_list_get(l, i)`) and its
/// `...rest` tail (`osprey_list_drop(l, n)`). The length guard at the call site
/// proves every index is in bounds. Elements cross as the uniform `i64`,
/// carrying the scrutinee's element owner so a list-of-handles stays usable; a
/// `_` element binds nothing.
///
/// A head binding BORROWS: `osprey_list_get` hands back the list's own
/// reference with no count, and the `i64` spelling keeps the ARC ledger from
/// ever registering it as an owner — so nothing dups it and nothing drops it,
/// and it stays valid exactly as long as the scrutinee does. The `...rest`
/// view below is either a stack-allocated non-escaping view (0 heap allocs,
/// 0 retains, 0 drops) or a real +1 heap view the arm owns. [GC-ARC-PERCEUS]
pub(super) fn bind_list_arm(
    cg: &mut Codegen,
    list_val: &Value,
    elements: &[Pattern],
    rest: Option<&str>,
    n: usize,
) {
    bind_list_arm_mode(cg, list_val, elements, rest, n, false);
}

fn bind_list_arm_mode(
    cg: &mut Codegen,
    list_val: &Value,
    elements: &[Pattern],
    rest: Option<&str>,
    n: usize,
    stack_view: bool,
) {
    for (idx, el) in elements.iter().enumerate() {
        if let Pattern::Binding(name) = el {
            let elem = element(cg, list_val, idx);
            bind_value(cg, name.clone(), elem);
        }
    }
    if let Some(name) = rest {
        if stack_view {
            let v = view_on_stack(cg, list_val, n);
            if cg.ownership.on {
                crate::arc::mark_lent(cg, &v);
            }
            bind_value(cg, name.to_string(), v);
            return;
        }
        // Under ownership the tail is a view lent by the matched list: it takes no
        // reference to the nodes it shares, frees only its own header, and may
        // not be stored or returned [MEM-OWNERSHIP-STATIC-SHARING].
        let lent = cg.ownership.on;
        let v = view(
            cg,
            list_val,
            n,
            if lent {
                "osprey_list_view"
            } else {
                "osprey_list_drop"
            },
        );
        crate::arc::own(cg, &v);
        if lent {
            crate::arc::mark_lent(cg, &v);
        }
        bind_value(cg, name.to_string(), v);
    }
}

fn view_on_stack(cg: &mut Codegen, list_val: &Value, n: usize) -> Value {
    let slot = cg.hoist_slot("[7 x i64]");
    let dst = cg.emit_reg(format!("bitcast [7 x i64]* {slot} to i8*"));
    let tail = cg.call(
        "i8*",
        "osprey_list_view_into",
        "i8*, i8*, i64",
        &[&dst, &list_val.operand, &n.to_string()],
    );
    tag_tail(list_val, tail)
}

/// The list after its first `n` elements, +1 and not yet owned by any region:
/// the caller owns it once, on the one path that binds it.
pub(super) fn tail(cg: &mut Codegen, list_val: &Value, n: usize) -> Value {
    view(cg, list_val, n, "osprey_list_drop")
}

/// [`tail`] through the runtime entry `runtime`.
fn view(cg: &mut Codegen, list_val: &Value, n: usize, runtime: &str) -> Value {
    let tail = cg.call(
        "i8*",
        runtime,
        "i8*, i64",
        &[&list_val.operand, &n.to_string()],
    );
    tag_tail(list_val, tail)
}

fn tag_tail(list_val: &Value, tail: String) -> Value {
    let tail_owner =
        crate::collections::list_owner(crate::collections::tagged_elem(list_val).as_deref());
    let mut v = Value::handle(tail, tail_owner).with_payload_owner(list_val.payload_owner.clone());
    // The tail is a list of the same type. Without it a self-recursive
    // `walk rest` keyed a second instantiation with no element type, and a
    // field two records declare was quarantined on its elements
    // ([`crate::monofn`], [TYPE-FIELD-ACCESS-NON-RECORD]).
    v.inferred_type.clone_from(&list_val.inferred_type);
    v
}

pub(super) fn runtime(cg: &mut Codegen, value: Value) -> Result<Value> {
    let rebuilt = crate::listlit::to_runtime_list(cg, value);
    crate::cast::coerce_to(cg, rebuilt, LType::Ptr)
}

pub(super) fn element(cg: &mut Codegen, list: &Value, index: usize) -> Value {
    let raw = cg.call(
        "i64",
        "osprey_list_get",
        "i8*, i64",
        &[&list.operand, &index.to_string()],
    );
    let value = crate::collections::elem_value(cg, list, &raw);
    let owner = value.osp_ty.clone().or_else(|| list.payload_owner.clone());
    value.with_owner(owner)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_pattern_preserves_the_elements_record_and_nested_list_owners() {
        for owner in ["Binder", "List#i64"] {
            let mut cg = Codegen::new();
            cg.begin_function("pattern", None);
            let rows = Value::handle("%rows", format!("List#{owner}"));
            bind_list_arm(&mut cg, &rows, &[Pattern::Binding("head".into())], None, 1);
            assert_eq!(
                cg.lookup("head").and_then(|value| value.osp_ty),
                Some(owner.to_string())
            );
        }
    }
}
