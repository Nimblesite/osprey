//! Retain inferred call substitutions across backend AST cloning.
//!
//! Implements [TYPE-GENERICS-APPLY] for implicit and explicit applications.
//! Expression ordinals are local to the unchanged source tree; the backend
//! copy carries them in synthetic application positions outside source lines.

use crate::ctx::InferCtx;
use crate::info::ProgramTypes;
use crate::mentions::Mentions;
use crate::site_applications::Bindings;
use crate::ty::{Type, VarId};
use osprey_ast::{walk_program, AstVisitor};
use osprey_ast::{Expr, Position, Program};
use std::collections::{HashMap, HashSet};

/// The instantiations every recorded use of a generalized binding AGREES on,
/// for the variables a published site type still leaves open.
///
/// A `let` quantifies its unconstrained variables, so a site type inside its
/// initializer — a lambda's ABI above all — keeps the quantified variable
/// while every later use instantiates it fresh. One agreeing, concrete
/// instantiation across all uses is the ABI the one evaluated value actually
/// has, so it resolves the variable in the published tables; uses that
/// disagree leave it open and the backend still rejects the closure loudly.
/// Implements [TYPE-GENERICS-APPLY] (docs/specs/language/0004-TypeSystem.md).
pub(crate) fn alias_resolutions(
    sites: &HashMap<usize, Bindings>,
    candidates: &HashSet<VarId>,
    ctx: &mut InferCtx,
) -> Bindings {
    let mut agreed: HashMap<VarId, Option<Type>> = HashMap::new();
    for bindings in sites.values() {
        record_agreements(bindings, candidates, ctx, &mut agreed);
    }
    agreed
        .into_iter()
        .filter_map(|(var, ty)| ty.map(|ty| (var, ty)))
        .collect()
}

/// Fold one origin's bindings into `agreed`, marking a variable `None` when
/// a use instantiates it at a different type, or at a type that is itself
/// still generic: a use inside a generic function is a different type at
/// each of ITS instantiations, so it can never agree with a concrete one.
fn record_agreements(
    bindings: &Bindings,
    candidates: &HashSet<VarId>,
    ctx: &mut InferCtx,
    agreed: &mut HashMap<VarId, Option<Type>>,
) {
    for (var, ty) in bindings {
        if candidates.contains(var) {
            let ty = Some(ctx.apply(ty)).filter(|ty| !crate::has_type_var(ty));
            let candidate = agreed.entry(*var).or_insert_with(|| ty.clone());
            if *candidate != ty {
                *candidate = None;
            }
        }
    }
}

/// Every call and name of a program that is given its types where it is
/// written, by its place in the walk.
struct Collector<'a> {
    sites: &'a HashMap<usize, Bindings>,
    lets: &'a HashMap<VarId, usize>,
    index: usize,
    calls: HashMap<usize, Bindings>,
}

impl Collector<'_> {
    /// What the use at `expression` binds: the callee's when it is a call.
    fn bindings(&self, expression: &Expr) -> Option<Bindings> {
        let site = match expression {
            Expr::Call { function, .. } => function.as_ref(),
            _ => expression,
        };
        let named = matches!(
            site,
            Expr::Identifier(_) | Expr::Path(_) | Expr::MethodCall { .. }
        );
        let address = std::ptr::from_ref(site).addr();
        let mut bindings = self.sites.get(&address).filter(|_| named)?.clone();
        if self.of_let(address) {
            bindings.retain(|_, ty| !crate::has_type_var(ty));
        }
        (!bindings.is_empty()).then_some(bindings)
    }

    /// Whether the use at `address` is the function that a `let` names, as in
    /// `let alias = identity`, or takes its value from, as in `let f = picked()`.
    /// Each use of the `let` binds the types that are still open there.
    fn of_let(&self, address: usize) -> bool {
        self.lets.values().any(|value| *value == address)
    }
}

impl AstVisitor for Collector<'_> {
    fn expression(&mut self, expression: &Expr) {
        if let Some(bindings) = self.bindings(expression) {
            drop(self.calls.insert(self.index, bindings));
        }
        self.index += 1;
    }
}

/// What each call of a program binds, and what every use of it does.
pub(crate) fn collect(
    program: &Program,
    checker: &mut crate::check::Checker,
) -> (HashMap<usize, Bindings>, Mentions) {
    let origins = resolved_sites(checker);
    let mut collector = Collector {
        sites: &origins,
        lets: &checker.let_vars,
        index: 0,
        calls: HashMap::new(),
    };
    walk_program(program, &mut collector);
    let calls = collector.calls;
    (calls, Mentions::of(&origins, &checker.let_vars))
}

/// What every recorded use binds, under the final substitution.
pub(crate) fn resolved_sites(checker: &mut crate::check::Checker) -> HashMap<usize, Bindings> {
    let ctx = &mut checker.ctx;
    let resolved = |bindings: &Bindings| {
        let types = bindings.iter().map(|(var, ty)| (*var, ctx.apply(ty)));
        types.collect()
    };
    checker
        .instantiations
        .iter()
        .map(|(site, bindings)| (*site, resolved(bindings)))
        .collect()
}

pub(crate) fn elaborate(program: &Program, types: &mut ProgramTypes) -> Program {
    let mut result = program.clone();
    let mut index = 0;
    for statement in &mut result.statements {
        osprey_ast::mutate::statement_children_mut(statement, &mut |e| {
            elaborate_expr(e, &mut index, types);
        });
    }
    result
}

fn elaborate_expr(expression: &mut Expr, index: &mut usize, types: &mut ProgramTypes) {
    let current = *index;
    *index += 1;
    osprey_ast::mutate::children_mut(expression, &mut |child| elaborate_expr(child, index, types));
    if let Some(target) = types.methods.get(&current) {
        crate::methods::lower(expression, target);
    }
    let Some(bindings) = types.call_bindings.get(&current).cloned() else {
        return;
    };
    let Ok(column) = u32::try_from(current) else {
        return;
    };
    let function = if matches!(expression, Expr::Identifier(_) | Expr::Path(_))
        || matches!(
            types.methods.get(&current),
            Some(crate::methods::Target::Deferred(_))
        ) {
        expression
    } else {
        match expression {
            Expr::Call { function, .. } => function.as_mut(),
            _ => return,
        }
    };
    types.applications.insert((0, column), bindings);
    *function = Expr::TypeApply {
        function: Box::new(function.clone()),
        type_args: Vec::new(),
        position: Some(Position { line: 0, column }),
    };
}
