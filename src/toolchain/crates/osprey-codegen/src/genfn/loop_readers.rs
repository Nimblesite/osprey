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

/// The parameters and the body of a recorded function.
type Definition = (Vec<Parameter>, Expr);

/// Small functions that are lowered in place at some of their calls.
#[derive(Default)]
pub(crate) struct SmallFns {
    /// Pure ones that read a list, at loop sites, so that `list_cursor` can
    /// hoist their chunk cursors (#619).
    readers: HashMap<String, Definition>,
    /// Ones that only call the function they are given, where a lambda literal
    /// is given to them.
    pub(crate) callers: HashMap<String, Definition>,
}

/// Record small pure non-recursive scalar-returning borrowing helpers that
/// read a list directly or transitively through other recorded helpers.
pub(crate) fn record(cg: &mut Codegen, program: &Program) {
    let mut candidates: HashMap<String, Definition> = HashMap::new();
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
            drop(cg.small_fns.readers.insert(name, def));
        }
    }
}

/// Record small non-recursive helpers that do nothing with a function they are
/// given but call it, such as `then_ (value, f) = match value ...`. A lambda
/// literal handed to one is lowered in place and never becomes a closure.
pub(crate) fn record_callers(cg: &mut Codegen, program: &Program) {
    for stmt in &program.statements {
        if let Stmt::Function {
            name,
            parameters,
            body,
            ..
        } = stmt
            && plain(cg, name, body)
            && pure_small(body)
            && !function_parameters(cg, name, parameters, body).is_empty()
        {
            let definition = (parameters.clone(), body.clone());
            drop(cg.small_fns.callers.insert(name.clone(), definition));
        }
    }
}

/// Whether `name` is a function with one type that does not call itself.
fn plain(cg: &Codegen, name: &str, body: &Expr) -> bool {
    name != "main" && !cg.fn_defs.contains_key(name) && !crate::monofn::calls_itself(name, body)
}

/// The positions of the parameters that `body` only calls.
fn function_parameters(
    cg: &Codegen,
    name: &str,
    parameters: &[Parameter],
    body: &Expr,
) -> Vec<usize> {
    let types = cg.prog.param_types(name).unwrap_or_default();
    let pairs = parameters.iter().zip(types).enumerate();
    pairs
        .filter(|(_, (parameter, ty))| only_called(body, parameter, ty))
        .map(|(index, _)| index)
        .collect()
}

/// Whether `parameter` is a function that `body` does nothing with but call.
fn only_called(body: &Expr, parameter: &Parameter, ty: &osprey_types::Type) -> bool {
    matches!(ty, osprey_types::Type::Fun { params, .. }
        if super::called_only(body, &parameter.name, params.len()))
}

/// Inline a recorded caller of lambdas where a lambda literal is given to it.
fn try_inline_caller(
    cg: &mut Codegen,
    name: &str,
    args: &[Expr],
    named: &[NamedArgument],
    is_tail: crate::tco::TailPosition,
) -> Result<Option<Value>> {
    let lambdas = lambda_positions(args);
    let recorded = cg.small_fns.callers.get(name).cloned();
    let Some(definition) = recorded.filter(|_| named.is_empty() && !lambdas.is_empty()) else {
        return Ok(None);
    };
    let called = function_parameters(cg, name, &definition.0, &definition.1);
    if lambdas.iter().all(|index| called.contains(index)) {
        return lower_in_place(cg, name, &definition, args, named, is_tail);
    }
    Ok(None)
}

/// The positions of the lambda literals in `args`.
fn lambda_positions(args: &[Expr]) -> Vec<usize> {
    let numbered = args.iter().enumerate();
    numbered
        .filter(|(_, arg)| matches!(arg, Expr::Lambda { .. }))
        .map(|(index, _)| index)
        .collect()
}

/// Lower the body of `name` where it is called.
fn lower_in_place(
    cg: &mut Codegen,
    name: &str,
    (params, body): &Definition,
    args: &[Expr],
    named: &[NamedArgument],
    is_tail: crate::tco::TailPosition,
) -> Result<Option<Value>> {
    let lowered = super::lower_inline_args(cg, name, params, body, args, named)?;
    super::inline_body(cg, name, params, body, lowered, &[], is_tail).map(Some)
}

/// Inline a recorded monomorphic list-reading helper when called inside an open
/// loop with at least one loop-invariant pointer argument.
pub(crate) fn try_inline(
    cg: &mut Codegen,
    name: &str,
    args: &[Expr],
    named: &[NamedArgument],
    is_tail: crate::tco::TailPosition,
) -> Result<Option<Value>> {
    if cg.emits_debug_info() || cg.coverage.is_some() || cg.inlining.contains(name) {
        return Ok(None);
    }
    let caller = try_inline_caller(cg, name, args, named, is_tail)?;
    if caller.is_some() || !cg.in_open_loop() || !has_loop_invariant_ptr(cg, args, named) {
        return Ok(caller);
    }
    match cg.small_fns.readers.get(name).cloned() {
        Some(definition) => lower_in_place(cg, name, &definition, args, named, is_tail),
        None => Ok(None),
    }
}

fn eligible(cg: &Codegen, name: &str, body: &Expr) -> bool {
    if !plain(cg, name, body) || crate::arc::owns_a_parameter(cg, name) {
        return false;
    }
    let scalar_ret = cg.prog.return_type(name);
    scalar_ret.is_some_and(|ty| !crate::types::is_managed(ty)) && pure_small(body)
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
        && (callee == "listGet" || callee == "byteAt" || kept.contains(callee))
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
