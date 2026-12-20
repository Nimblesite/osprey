//! Inlining small pure monomorphic list-reading helpers inside open loops
//! ([BUILTIN-LIST-GET], #619) so [`crate::list_cursor`] can hoist 32-slot chunk
//! cursors for loop-invariant lists (e.g. `Png::packed` -> `Png::at`,
//! `Inflate::entry` -> `Inflate::peek` -> `Inflate::byte`).

use crate::builder::Codegen;
use crate::error::Result;
use crate::expr::arg_exprs;
use crate::llty::Value;
use osprey_ast::{AstNode, Expr, NamedArgument, Parameter, Program, Stmt};
use std::collections::{BTreeSet, HashMap};

const MAX_READER_NODES: usize = 80;

/// Record small pure non-recursive scalar-returning borrowing helpers that
/// read a list directly or transitively through other recorded helpers.
pub(crate) fn record(cg: &mut Codegen, program: &Program) {
    let mut candidates: HashMap<String, (Vec<Parameter>, Expr)> = HashMap::new();
    for stmt in &program.statements {
        if let Stmt::Function {
            name,
            parameters,
            body,
            ..
        } = stmt
            && eligible(cg, name, body)
        {
            drop(candidates.insert(name.clone(), (parameters.clone(), body.clone())));
        }
    }
    let mut kept = BTreeSet::new();
    loop {
        let before = kept.len();
        for (name, (_, body)) in &candidates {
            if !kept.contains(name) && reads_list_via(body, &kept) {
                let _ = kept.insert(name.clone());
            }
        }
        if kept.len() == before {
            break;
        }
    }
    for name in kept {
        if let Some(def) = candidates.remove(&name) {
            drop(cg.mono_readers.insert(name, def));
        }
    }
}

/// Inline a recorded monomorphic list-reading helper when called inside an open
/// loop with at least one loop-invariant pointer argument.
pub(crate) fn try_inline(
    cg: &mut Codegen,
    name: &str,
    args: &[Expr],
    named: &[NamedArgument],
    is_tail: bool,
) -> Result<Option<Value>> {
    if !cg.in_open_loop()
        || cg.emits_debug_info()
        || cg.coverage.is_some()
        || cg.inlining.contains(name)
        || !has_loop_invariant_ptr(cg, args, named)
    {
        return Ok(None);
    }
    let Some((params, body)) = cg.mono_readers.get(name).cloned() else {
        return Ok(None);
    };
    let lowered = super::lower_inline_args(cg, name, &params, &body, args, named)?;
    super::inline_body(cg, name, &params, &body, lowered, &[], is_tail).map(Some)
}

fn eligible(cg: &Codegen, name: &str, body: &Expr) -> bool {
    if name == "main"
        || cg.fn_defs.contains_key(name)
        || crate::arc::owns_a_parameter(cg, name)
        || crate::monofn::calls_itself(name, body)
    {
        return false;
    }
    let scalar_ret = cg.prog.return_type(name).is_some_and(|ty| {
        !crate::types::ltype_of(ty).is_managed_ptr()
            && !matches!(ty, osprey_types::Type::Con { name: n, .. } if n == osprey_types::names::RESULT)
    });
    scalar_ret && pure_small(body)
}

fn pure_small(body: &Expr) -> bool {
    let mut nodes = 0usize;
    let mut ok = true;
    visit_pure(AstNode::Expression(body), &mut nodes, &mut ok);
    ok && nodes <= MAX_READER_NODES
}

fn visit_pure(node: AstNode<'_>, nodes: &mut usize, ok: &mut bool) {
    *nodes += 1;
    if !*ok || *nodes > MAX_READER_NODES {
        *ok = false;
        return;
    }
    match node {
        AstNode::Expression(
            Expr::Lambda { .. }
            | Expr::Spawn { .. }
            | Expr::Handler { .. }
            | Expr::Perform { .. }
            | Expr::Select { .. }
            | Expr::Await { .. },
        )
        | AstNode::Statement(
            Stmt::Function { .. } | Stmt::Assignment { .. } | Stmt::Let { mutable: true, .. },
        ) => {
            *ok = false;
            return;
        }
        _ => {}
    }
    node.for_each_child(|child| visit_pure(child, nodes, ok));
}

fn reads_list_via(body: &Expr, kept: &BTreeSet<String>) -> bool {
    let mut found = false;
    visit_reads(AstNode::Expression(body), kept, &mut found);
    found
}

fn visit_reads(node: AstNode<'_>, kept: &BTreeSet<String>, found: &mut bool) {
    if *found {
        return;
    }
    if let AstNode::Expression(expr @ Expr::Call { .. }) = node
        && let Some(callee) = crate::expr::callee_name(expr)
        && (callee == "listGet" || kept.contains(callee))
    {
        *found = true;
        return;
    }
    node.for_each_child(|child| visit_reads(child, kept, found));
}

fn has_loop_invariant_ptr(cg: &Codegen, args: &[Expr], named: &[NamedArgument]) -> bool {
    arg_exprs(args, named).into_iter().any(|arg| {
        matches!(arg, Expr::Identifier(id) if cg.lookup(id).is_some_and(|v| {
            v.ty.is_managed_ptr()
                && (cg.loop_after_definition(&v.operand).is_some()
                    || cg.tail.is_append_fold_acc(&v.operand))
        }))
    })
}
