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

/// One variable that a use binds, and the type it binds it to.
struct Origin<'a> {
    var: VarId,
    ty: &'a Type,
    /// Whether `var` belongs to a `let`.
    of_let: bool,
    /// Whether the use is what the `let` of the variable in `ty` names:
    /// `identity` in `let alias = identity`.
    named: bool,
}

/// Every origin binding, filed under each variable its type mentions. Growing
/// a site's bindings can only rewrite the origin bindings that mention one of
/// them, so composing through this index visits those alone instead of every
/// binding of every site.
pub(crate) struct Mentions<'a> {
    origins: HashMap<VarId, Vec<Origin<'a>>>,
    /// The different types the uses of a `let` bind each of its variables to.
    uses: HashMap<VarId, Vec<&'a Type>>,
    /// Every variable that some use binds.
    bound: HashSet<VarId>,
}

impl<'a> Mentions<'a> {
    /// The index of `origins`, where the variables in `lets` belong to `let`
    /// bindings, each with the address of its initializer.
    pub(crate) fn of(origins: &'a HashMap<usize, Bindings>, lets: &HashMap<VarId, usize>) -> Self {
        let mut index = Mentions {
            origins: HashMap::new(),
            uses: HashMap::new(),
            bound: origins.values().flat_map(HashMap::keys).copied().collect(),
        };
        for (site, bindings) in origins {
            for (var, ty) in bindings {
                index.add(*site, *var, ty, lets);
            }
        }
        index
    }

    fn add(&mut self, site: usize, var: VarId, ty: &'a Type, lets: &HashMap<VarId, usize>) {
        let of_let = lets.contains_key(&var);
        for v in crate::ty::vars_of(ty) {
            self.origins.entry(v).or_default().push(Origin {
                var,
                ty,
                of_let,
                named: lets.get(&v) == Some(&site),
            });
        }
        let uses = self.uses.entry(var).or_default();
        if of_let && !uses.contains(&ty) {
            uses.push(ty);
        }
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
        match (used, ty) {
            (Type::Var(open), _) if !self.bound.contains(open) => true,
            (Type::Con { name, args }, Type::Con { name: n, args: a }) => {
                name == n && self.all_fit(args, a)
            }
            (Type::Fun { params, ret }, Type::Fun { params: p, ret: r }) => {
                self.all_fit(params, p) && self.fits(ret, r)
            }
            // A declared record is also written by its name alone.
            (Type::Con { name, args }, Type::Record { name: n, .. })
            | (Type::Record { name: n, .. }, Type::Con { name, args }) => {
                args.is_empty() && name == n
            }
            _ => used == ty,
        }
    }

    fn all_fit(&self, used: &[Type], tys: &[Type]) -> bool {
        used.len() == tys.len() && used.iter().zip(tys).all(|(used, ty)| self.fits(used, ty))
    }
}

/// Compose origins through let aliases and generic wrapper parameters.
/// A source variable with competing replacements remains unspecialized.
pub(crate) fn expanded(bindings: &Bindings, mentions: &Mentions<'_>) -> Bindings {
    composed(bindings, mentions, |_| true)
}

/// What one call binds in the body it instantiates. A function that the body
/// calls has variables of its own, which that call binds: bound here as well,
/// the first call decided the type of every other one (#995). Only a call of
/// `alias` in `let alias = identity` goes straight to `identity`, and binds its
/// variables too.
fn instantiated(bindings: &Bindings, mentions: &Mentions<'_>) -> Bindings {
    let callee = composed(bindings, mentions, |origin| origin.named);
    composed(&callee, mentions, |origin| origin.of_let)
}

fn composed(
    bindings: &Bindings,
    mentions: &Mentions<'_>,
    follows: impl Fn(&Origin<'_>) -> bool,
) -> Bindings {
    let mut result = bindings.clone();
    loop {
        let candidates = replacements(&result, mentions, &follows);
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
fn replacements(
    result: &Bindings,
    mentions: &Mentions<'_>,
    follows: &impl Fn(&Origin<'_>) -> bool,
) -> HashMap<VarId, Option<Type>> {
    let mut candidates: HashMap<VarId, Option<Type>> = HashMap::new();
    let origins = result.keys().filter_map(|key| mentions.origins.get(key));
    for origin in origins.flatten().filter(|origin| follows(origin)) {
        let Some(ty) = replacement(origin, result) else {
            continue;
        };
        let _ = candidates
            .entry(origin.var)
            .and_modify(|known| *known = known.take().filter(|known| *known == ty))
            .or_insert_with(|| mentions.agree(origin.var, &ty, result).then_some(ty));
    }
    candidates
}

/// The type that `result` gives the variable of `origin`, unless it has one or
/// `result` says nothing of it.
fn replacement(origin: &Origin<'_>, result: &Bindings) -> Option<Type> {
    let ty = crate::env::subst_vars(origin.ty, result);
    (!result.contains_key(&origin.var) && ty != *origin.ty).then_some(ty)
}

/// Every call and name of a program that is given its types where it is
/// written, by its place in the walk.
struct Collector<'a> {
    sites: &'a HashMap<usize, Bindings>,
    lets: &'a HashMap<VarId, usize>,
    functions: &'a HashMap<String, (Vec<Type>, Type)>,
    index: usize,
    calls: HashMap<usize, &'a Bindings>,
}

impl<'a> Collector<'a> {
    /// Whether `site` is given its types where it is written. A name that is
    /// not called has them when they are closed, when it belongs to a `let`, or
    /// when it is a function of the program. The initializer of
    /// `let alias = identity` keeps those that its calls give it.
    fn carries(&self, site: &Expr, bindings: &Bindings) -> bool {
        let name = match site {
            Expr::Identifier(name) => name.clone(),
            Expr::Path(path) => path.to_string(),
            _ => return true,
        };
        let address = std::ptr::from_ref(site).addr();
        let alias = self.lets.values().any(|value| *value == address);
        bindings.iter().all(|(var, ty)| {
            let owned = self.lets.contains_key(var) || self.functions.contains_key(&name);
            !crate::has_type_var(ty) || (!alias && owned)
        })
    }

    /// What the use at `expression` binds: the callee's when it is a call.
    fn bindings(&self, expression: &Expr) -> Option<&'a Bindings> {
        let site = match expression {
            Expr::Call { function, .. } => function.as_ref(),
            _ => expression,
        };
        let named = matches!(
            site,
            Expr::Identifier(_) | Expr::Path(_) | Expr::MethodCall { .. }
        );
        let bindings = self.sites.get(&std::ptr::from_ref(site).addr())?;
        (named && !bindings.is_empty()).then_some(bindings)
    }
}

impl AstVisitor for Collector<'_> {
    fn expression(&mut self, expression: &Expr) {
        if let Some(bindings) = self.bindings(expression)
            && self.carries(expression, bindings)
        {
            let _ = self.calls.insert(self.index, bindings);
        }
        self.index += 1;
    }
}

pub(crate) fn collect(
    program: &Program,
    checker: &mut crate::check::Checker,
) -> HashMap<usize, Bindings> {
    let origins = resolved_sites(checker);
    let mut collector = Collector {
        sites: &origins,
        lets: &checker.let_vars,
        functions: &checker.fn_sigs,
        index: 0,
        calls: HashMap::new(),
    };
    walk_program(program, &mut collector);
    let mentions = Mentions::of(&origins, &checker.let_vars);
    let calls = collector.calls.into_iter();
    calls
        .map(|(site, bindings)| (site, instantiated(bindings, &mentions)))
        .collect()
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
