//! A fold over a filtered or mapped list, fused into one pass with no list in
//! between [OPT-FOLD-FILTER-FUSION] [OPT-FOLD-MAP-FUSION] (#565).
//!
//! ```text
//! foldList(filterList(xs, fn(n) => n.at == i), seed, fn(acc, x) => step)
//!     =>
//! foldList(xs, seed, fn(acc, x) => match { let n = x  n.at == i } {
//!     true => step
//!     false => acc
//! })
//!
//! foldList(mapList(xs, fn(m) => mapped), seed, fn(acc, x) => step)
//!     =>
//! foldList(xs, seed, fn(acc, m) => { let x = mapped  step })
//! ```
//!
//! The inner pass ran every step before the fold ran any step; fused, they take
//! turns. That is the same program only when the inner body is total and pure:
//! no arbitrary call, no arithmetic that can fail, and no read of a mutable
//! binding. Repeating at each fold composes chains (`mapList(filterList(..))`,
//! `filterList(mapList(..))`, `mapList(mapList(..))`) into a single pass.

use super::folds::{arm, binding, block, fold_of, ident, mutable_names, Fold};
use super::top_level_names;
use crate::freevars::{binds, free_idents};
use crate::{mutate, Expr, Parameter, Pattern, Program, Stmt};
use std::collections::BTreeSet;

/// Operators that only answer: they cannot fail, allocate or run code.
const ANSWERS: [&str; 8] = ["==", "!=", "<", "<=", ">", ">=", "&&", "||"];

/// Total, pure scalar builtins that cannot fail, allocate, or perform effects.
const PURE_SCALAR: [&str; 10] = [
    "satAdd", "satSub", "satMul", "wrapAdd", "wrapSub", "wrapMul", "bitAnd", "bitOr", "bitXor",
    "toFloat",
];

struct Context<'a> {
    parameters: &'a [Parameter],
    body: &'a Expr,
    top_level: &'a BTreeSet<&'a str>,
    mutable: BTreeSet<String>,
    fresh: usize,
}

impl Context<'_> {
    fn locally_bound(&self, name: &str) -> bool {
        binds(self.body, name) || self.parameters.iter().any(|p| p.name == name)
    }

    /// Whether `name` means something other than the builtin here: bound in
    /// this function, or a top-level function, extern or `let`.
    fn rebound(&self, name: &str) -> bool {
        self.locally_bound(name) || self.top_level.contains(name)
    }

    fn pure_builtin(&self, name: &str) -> bool {
        PURE_SCALAR.contains(&name) && !self.rebound(name)
    }

    fn fresh_item(&mut self, avoid: &BTreeSet<String>, exprs: &[&Expr]) -> String {
        loop {
            let name = format!("fuse${}", self.fresh);
            self.fresh += 1;
            if !avoid.contains(&name) && exprs.iter().all(|e| !binds(e, &name)) {
                return name;
            }
        }
    }
}

/// `program` with every qualifying fold fused, or `None` when none is.
pub(super) fn fuse(program: &Program) -> Option<Program> {
    let top_level = top_level_names(program);
    let global_mut = program_mutables(program);
    let mut changed = false;
    let mut fused = program.clone();
    for statement in &mut fused.statements {
        let Stmt::Function {
            parameters, body, ..
        } = statement
        else {
            continue;
        };
        let mut mutable = mutable_names(body);
        mutable.extend(global_mut.iter().cloned());
        let snapshot = body.clone();
        let mut ctx = Context {
            parameters,
            body: &snapshot,
            top_level: &top_level,
            mutable,
            fresh: 0,
        };
        if !ctx.rebound("foldList") {
            rewrite(body, &mut ctx, &mut changed);
        }
    }
    changed.then_some(fused)
}

fn program_mutables(program: &Program) -> BTreeSet<String> {
    program
        .statements
        .iter()
        .filter_map(|s| match s {
            Stmt::Let {
                name,
                mutable: true,
                ..
            } => Some(name.clone()),
            _ => None,
        })
        .collect()
}

fn rewrite(expression: &mut Expr, ctx: &mut Context<'_>, changed: &mut bool) {
    crate::with_stack(|| {
        mutate::children_mut(expression, &mut |child| rewrite(child, ctx, changed));
        while let Some(replacement) = fused(expression, ctx) {
            *expression = replacement;
            *changed = true;
        }
    });
}

fn fused(expression: &Expr, ctx: &mut Context<'_>) -> Option<Expr> {
    let fold = fold_of(expression)?;
    let list = fold.list?;
    if !ctx.rebound("filterList")
        && let Some(step) = fuse_filter(expression, &fold, list, ctx)
    {
        return Some(step);
    }
    if !ctx.rebound("mapList")
        && let Some(step) = fuse_map(expression, &fold, list, ctx)
    {
        return Some(step);
    }
    None
}

/// Fuse `foldList(filterList(kept, fn(tested) => test), seed, fn(acc, x) => step)`.
fn fuse_filter(expression: &Expr, fold: &Fold<'_>, list: &Expr, ctx: &Context<'_>) -> Option<Expr> {
    let (kept, tested, test) = single_arg_pass(list, "filterList")?;
    let read = free_without(test, &[&tested.name]);
    let clash = read.contains(&fold.accumulator.name)
        || read.contains(&fold.item.name)
        || read.iter().any(|n| ctx.mutable.contains(n))
        || fold.accumulator.name == fold.item.name
        || tested.name == fold.accumulator.name
        || tested.inline_constraint;
    if clash || !only_pure(test, None) {
        return None;
    }
    let item = ident(&fold.item.name);
    let asked = if tested.name == fold.item.name {
        test.clone()
    } else {
        block(vec![binding(&tested.name, item)], test.clone())
    };
    let step = Expr::Match {
        value: Box::new(asked),
        arms: vec![
            arm(
                Pattern::Literal(Box::new(Expr::Bool(true))),
                fold.step.clone(),
            ),
            arm(
                Pattern::Literal(Box::new(Expr::Bool(false))),
                ident(&fold.accumulator.name),
            ),
        ],
    };
    Some(refolded(expression, kept, None, step))
}

/// Fuse `foldList(mapList(source, fn(m) => mapped), seed, fn(acc, x) => step)`.
fn fuse_map(
    expression: &Expr,
    fold: &Fold<'_>,
    list: &Expr,
    ctx: &mut Context<'_>,
) -> Option<Expr> {
    let (source, mapped_param, mapped) = single_arg_pass(list, "mapList")?;
    let read = free_without(mapped, &[&mapped_param.name]);
    let clash = read.contains(&fold.accumulator.name)
        || read.iter().any(|n| ctx.mutable.contains(n))
        || fold.accumulator.name == fold.item.name
        || fold.item.inline_constraint
        || mapped_param.inline_constraint;
    if clash || !only_pure(mapped, Some(ctx)) {
        return None;
    }
    let step_free = free_without(fold.step, &[&fold.accumulator.name, &fold.item.name]);
    let (item_param, value) = map_binding(fold, mapped_param, mapped, &read, &step_free, ctx);
    let step = block(vec![typed_binding(fold.item, value)], fold.step.clone());
    Some(refolded(expression, source, Some(item_param), step))
}

fn map_binding(
    fold: &Fold<'_>,
    mapped_param: &Parameter,
    mapped: &Expr,
    read: &BTreeSet<String>,
    step_free: &BTreeSet<String>,
    ctx: &mut Context<'_>,
) -> (Parameter, Expr) {
    let direct = mapped_param.name != fold.accumulator.name
        && mapped_param.name != fold.item.name
        && !step_free.contains(&mapped_param.name);
    if direct {
        return (mapped_param.clone(), mapped.clone());
    }
    let mut avoid: BTreeSet<String> = read.union(step_free).cloned().collect();
    avoid.extend([
        fold.accumulator.name.clone(),
        fold.item.name.clone(),
        mapped_param.name.clone(),
    ]);
    let fresh = ctx.fresh_item(&avoid, &[mapped, fold.step]);
    let param = Parameter {
        name: fresh.clone(),
        ty: mapped_param.ty.clone(),
        inline_constraint: false,
    };
    let bound = block(
        vec![binding(&mapped_param.name, ident(&fresh))],
        mapped.clone(),
    );
    (param, bound)
}

fn typed_binding(param: &Parameter, value: Expr) -> Stmt {
    Stmt::Let {
        name: param.name.clone(),
        mutable: false,
        ty: param.ty.clone(),
        value,
        doc: None,
        position: None,
    }
}

fn free_without(expr: &Expr, bound: &[&str]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    free_idents(expr, &mut names);
    for name in bound {
        let _ = names.remove(*name);
    }
    names
}

/// `expression`'s fold, reading `kept` with optional replacement item param and `step`.
fn refolded(expression: &Expr, kept: &Expr, item: Option<Parameter>, step: Expr) -> Expr {
    let mut fold = expression.clone();
    if let Expr::Call { arguments, .. } = &mut fold
        && let [source, _, Expr::Lambda {
            parameters, body, ..
        }] = arguments.as_mut_slice()
    {
        *source = kept.clone();
        if let (Some(param), [_, slot]) = (item, parameters.as_mut_slice()) {
            *slot = param;
        }
        **body = step;
    }
    fold
}

/// `<pass>(source, fn(param) => body)`.
fn single_arg_pass<'a>(
    source: &'a Expr,
    pass: &str,
) -> Option<(&'a Expr, &'a Parameter, &'a Expr)> {
    let Expr::Call {
        function,
        arguments,
        named_arguments,
    } = source
    else {
        return None;
    };
    let named = matches!(function.as_ref(), Expr::Identifier(id) if id == pass);
    let [kept, Expr::Lambda {
        parameters, body, ..
    }] = arguments.as_slice()
    else {
        return None;
    };
    let [param] = parameters.as_slice() else {
        return None;
    };
    (named && named_arguments.is_empty()).then_some((kept, param, body))
}

/// Whether `expr` is total and pure: names, literals, field reads, comparisons,
/// boolean ops, and (when `allow_scalar` is `Some`) unshadowed total scalar builtins.
fn only_pure(expr: &Expr, allow_scalar: Option<&Context<'_>>) -> bool {
    match expr {
        Expr::Integer(_) | Expr::Float(_) | Expr::Str(_) | Expr::Bool(_) | Expr::Identifier(_) => {
            true
        }
        Expr::FieldAccess { target, .. } => only_pure(target, allow_scalar),
        Expr::Binary {
            op, left, right, ..
        } => {
            ANSWERS.contains(&op.as_str())
                && only_pure(left, allow_scalar)
                && only_pure(right, allow_scalar)
        }
        Expr::Unary { op, operand, .. } => op == "!" && only_pure(operand, allow_scalar),
        Expr::Call {
            function,
            arguments,
            named_arguments,
        } if named_arguments.is_empty() => {
            let Some(ctx) = allow_scalar else {
                return false;
            };
            matches!(function.as_ref(), Expr::Identifier(id) if ctx.pure_builtin(id))
                && arguments.iter().all(|a| only_pure(a, allow_scalar))
        }
        _ => false,
    }
}
