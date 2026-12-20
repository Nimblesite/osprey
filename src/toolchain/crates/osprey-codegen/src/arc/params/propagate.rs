//! Call-chain propagation for owned parameters ([MEM-OWNERSHIP-STATIC-PARAMETERS], #619).
//!
//! If function `f` forwards parameter `x` directly into an owned parameter slot
//! of checked callee `g` (e.g. `Inflate::repeated -> Inflate::copied`), `f`
//! takes ownership of `x` too so the caller transfers `+1` straight through
//! without retaining and copying at every boundary.

use super::{is_named, named_callee, rebinds, OwnedParameters};
use crate::builder::Codegen;
use osprey_ast::{AstNode, Expr, Program, Stmt};
use std::collections::BTreeSet;

/// Whether some expression `e` can evaluate to, through blocks, `match` arms,
/// or a `fold`/`foldList` seed (returned directly when empty), something
/// satisfying `found`.
pub(super) fn yields_some(e: &Expr, found: &dyn Fn(&Expr) -> bool) -> bool {
    match e {
        Expr::Block {
            value: Some(tail), ..
        } => yields_some(tail, found),
        Expr::Match { arms, .. } => arms.iter().any(|arm| yields_some(&arm.body, found)),
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } if named_arguments.is_empty()
            && matches!(
                named_callee(function),
                Some(Expr::Identifier(callee)) if callee == "fold" || callee == "foldList"
            ) =>
        {
            arguments
                .get(1)
                .is_some_and(|seed| yields_some(seed, found))
        }
        _ => found(e),
    }
}

/// Propagate owned parameters to a fixed point across direct calls.
pub(super) fn propagate(cg: &mut Codegen, program: &Program, values: &BTreeSet<String>) {
    loop {
        let mut changed = false;
        for statement in &program.statements {
            changed |= propagate_fn(cg, statement, values);
        }
        if !changed {
            break;
        }
    }
}

fn propagate_fn(cg: &mut Codegen, statement: &Stmt, values: &BTreeSet<String>) -> bool {
    let Stmt::Function {
        name,
        parameters,
        body,
        ..
    } = statement
    else {
        return false;
    };
    if name == "main" || values.contains(name) {
        return false;
    }
    let current = cg
        .ownership
        .owned_parameters
        .get(name)
        .cloned()
        .unwrap_or_else(|| vec![false; parameters.len()]);
    let mut next = current.clone();
    for (slot, p) in next.iter_mut().zip(parameters) {
        if !*slot
            && passes_to_owned(
                AstNode::Expression(body),
                &p.name,
                &cg.ownership.owned_parameters,
            )
            && !rebinds(AstNode::Expression(body), &p.name)
        {
            *slot = true;
        }
    }
    if next == current {
        return false;
    }
    drop(cg.ownership.owned_parameters.insert(name.clone(), next));
    true
}

fn passes_to_owned(node: AstNode<'_>, name: &str, owned: &OwnedParameters) -> bool {
    let here = match node {
        AstNode::Expression(Expr::Lambda { .. }) => return false,
        // A curried head `f(a)` applied at once (`f(a)(b)`, ML's `f a b`) only
        // builds the closure the outer call runs, so it reads like the flat
        // call `f(a, b)`: `a` is not handed on through `f`'s owned slot.
        AstNode::Expression(Expr::Call {
            function,
            arguments,
            ..
        }) if matches!(function.as_ref(), Expr::Call { .. }) => {
            return curried_head_passes(function, name, owned)
                || arguments
                    .iter()
                    .any(|arg| passes_to_owned(AstNode::Expression(arg), name, owned));
        }
        AstNode::Expression(Expr::Call {
            function,
            arguments,
            named_arguments,
        }) if named_arguments.is_empty() => named_callee(function)
            .and_then(|callee| match callee {
                Expr::Identifier(target) => owned.get(target),
                _ => None,
            })
            .is_some_and(|flags| {
                arguments
                    .iter()
                    .enumerate()
                    .any(|(i, arg)| flags.get(i).copied().unwrap_or(false) && is_named(arg, name))
            }),
        _ => false,
    };
    let mut below = false;
    node.for_each_child(|child| below = below || passes_to_owned(child, name, owned));
    here || below
}

/// [`passes_to_owned`] below a curried head: its own arguments are searched,
/// but the head call itself never counts as a hand-off.
fn curried_head_passes(head: &Expr, name: &str, owned: &OwnedParameters) -> bool {
    let Expr::Call {
        function,
        arguments,
        ..
    } = head
    else {
        return passes_to_owned(AstNode::Expression(head), name, owned);
    };
    curried_head_passes(function, name, owned)
        || arguments
            .iter()
            .any(|arg| passes_to_owned(AstNode::Expression(arg), name, owned))
}
