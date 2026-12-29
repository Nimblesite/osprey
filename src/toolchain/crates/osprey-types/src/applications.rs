//! Retain inferred call substitutions across backend AST cloning.
//!
//! Implements [TYPE-GENERICS-APPLY] for implicit and explicit applications.
//! Expression ordinals are local to the unchanged source tree; the backend
//! copy carries them in synthetic application positions outside source lines.

use crate::ctx::InferCtx;
use crate::info::ProgramTypes;
use crate::ty::{Type, VarId};
use osprey_ast::{walk_program, AstVisitor};
use osprey_ast::{Expr, Position, Program};
use std::collections::{HashMap, HashSet};

type Bindings = HashMap<VarId, Type>;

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

/// Every origin binding, filed under each variable its type mentions. Growing
/// a site's bindings can only rewrite the origin bindings that mention one of
/// them, so composing through this index visits those alone instead of every
/// binding of every site.
pub(crate) struct Mentions<'a> {
    origins: HashMap<VarId, Vec<(VarId, &'a Type)>>,
    /// The different types the uses of a `let` bind each of its variables to.
    uses: HashMap<VarId, Vec<&'a Type>>,
    /// Every variable that some use binds.
    bound: HashSet<VarId>,
}

impl<'a> Mentions<'a> {
    /// The index of `origins`, where the variables in `lets` belong to `let`
    /// bindings.
    pub(crate) fn of(origins: &'a HashMap<usize, Bindings>, lets: &HashSet<VarId>) -> Self {
        let mut index = Mentions {
            origins: HashMap::new(),
            uses: HashMap::new(),
            bound: origins.values().flat_map(HashMap::keys).copied().collect(),
        };
        for (var, ty) in origins.values().flatten() {
            for v in crate::ty::vars_of(ty) {
                index.origins.entry(v).or_default().push((*var, ty));
            }
            if lets.contains(var) {
                let uses = index.uses.entry(*var).or_default();
                if !uses.contains(&ty) {
                    uses.push(ty);
                }
            }
        }
        index
    }

    /// Whether `ty` is what every use of a `let` binds its variable `var` to
    /// under `result`. A lambda called at `string` and at `int` in one instance
    /// of its function has no single type, also where only the `string` comes
    /// from that instance ([TYPE-GENERICS-FN]). A function's own variable is
    /// bound by one call at a time, so its other calls say nothing.
    fn agree(&self, var: VarId, ty: &Type, result: &Bindings) -> bool {
        self.uses.get(&var).is_none_or(|uses| {
            uses.iter()
                .all(|other| self.fits(&crate::env::subst_vars(other, result), ty))
        })
    }

    /// Whether `used` is `ty`, but for variables that nothing binds: the
    /// element of an empty list that nobody fills is of every type.
    fn fits(&self, used: &Type, ty: &Type) -> bool {
        let all = |used: &[Type], tys: &[Type]| {
            used.len() == tys.len() && used.iter().zip(tys).all(|(used, ty)| self.fits(used, ty))
        };
        match (used, ty) {
            (Type::Var(open), _) if !self.bound.contains(open) => true,
            (
                Type::Con { name, args },
                Type::Con {
                    name: other,
                    args: given,
                },
            ) => name == other && all(args, given),
            (
                Type::Fun { params, ret },
                Type::Fun {
                    params: given,
                    ret: answer,
                },
            ) => all(params, given) && self.fits(ret, answer),
            // A declared record is also written by its name alone.
            (Type::Con { name, args }, Type::Record { name: other, .. })
            | (Type::Record { name: other, .. }, Type::Con { name, args }) => {
                args.is_empty() && name == other
            }
            _ => used == ty,
        }
    }
}

/// Compose origins through let aliases and generic wrapper parameters.
/// A source variable with competing replacements remains unspecialized.
pub(crate) fn expanded(bindings: &Bindings, mentions: &Mentions<'_>) -> Bindings {
    let mut result = bindings.clone();
    loop {
        let candidates = replacements(&result, mentions);
        let before = result.len();
        result.extend(
            candidates
                .into_iter()
                .filter_map(|(var, ty)| ty.map(|ty| (var, ty))),
        );
        if before == result.len() {
            return result;
        }
    }
}

/// What `result` rewrites each still-unbound origin variable to, or `None`
/// when two origins disagree. An origin binding mentioning none of `result`'s
/// variables is unchanged by it, so only the indexed ones are tried.
fn replacements(result: &Bindings, mentions: &Mentions<'_>) -> HashMap<VarId, Option<Type>> {
    let mut candidates: HashMap<VarId, Option<Type>> = HashMap::new();
    for key in result.keys() {
        for &(var, ty) in mentions.origins.get(key).into_iter().flatten() {
            if result.contains_key(&var) {
                continue;
            }
            let replacement = crate::env::subst_vars(ty, result);
            if replacement == *ty {
                continue;
            }
            let _ = candidates
                .entry(var)
                .and_modify(|candidate| {
                    if candidate.as_ref() != Some(&replacement) {
                        *candidate = None;
                    }
                })
                .or_insert_with(|| {
                    mentions
                        .agree(var, &replacement, result)
                        .then_some(replacement)
                });
        }
    }
    candidates
}

pub(crate) fn collect(
    program: &Program,
    checker: &mut crate::check::Checker,
) -> HashMap<usize, Bindings> {
    struct Collector<'a> {
        sites: &'a HashMap<usize, Bindings>,
        lets: &'a HashSet<VarId>,
        ctx: &'a mut InferCtx,
        index: usize,
        calls: HashMap<usize, Bindings>,
    }
    impl AstVisitor for Collector<'_> {
        fn expression(&mut self, expression: &Expr) {
            let site = match expression {
                Expr::Call { function, .. } => Some(function.as_ref()),
                Expr::MethodCall { .. } | Expr::Identifier(_) | Expr::Path(_) => Some(expression),
                _ => None,
            };
            if let Some(bindings) = site
                .filter(|e| {
                    matches!(
                        e,
                        Expr::Identifier(_) | Expr::Path(_) | Expr::MethodCall { .. }
                    )
                })
                .and_then(|e| self.sites.get(&std::ptr::from_ref(e).addr()))
                .filter(|b| !b.is_empty())
            {
                let bindings: Bindings = bindings
                    .iter()
                    .map(|(v, t)| (*v, self.ctx.apply(t)))
                    .collect();
                let standalone = matches!(expression, Expr::Identifier(_) | Expr::Path(_));
                let kept =
                    |var: &VarId, ty: &Type| self.lets.contains(var) || !crate::has_type_var(ty);
                if !standalone || bindings.iter().all(|(var, ty)| kept(var, ty)) {
                    drop(self.calls.insert(self.index, bindings));
                }
            }
            self.index += 1;
        }
    }
    let mut collector = Collector {
        sites: &checker.instantiations,
        lets: &checker.let_vars,
        ctx: &mut checker.ctx,
        index: 0,
        calls: HashMap::new(),
    };
    walk_program(program, &mut collector);
    let origins: HashMap<_, _> = collector
        .sites
        .iter()
        .map(|(site, bindings)| {
            (
                *site,
                bindings
                    .iter()
                    .map(|(var, ty)| (*var, collector.ctx.apply(ty)))
                    .collect(),
            )
        })
        .collect();
    let mentions = Mentions::of(&origins, collector.lets);
    collector
        .calls
        .into_iter()
        .map(|(site, bindings)| (site, expanded(&bindings, &mentions)))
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
