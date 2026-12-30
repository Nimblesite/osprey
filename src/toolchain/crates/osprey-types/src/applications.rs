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
use osprey_ast::{AstNode, Expr, Position, Program};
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
    functions: &'a HashMap<String, (Vec<Type>, Type)>,
    /// The addresses of the values written into a record, a list or a map.
    stored: HashSet<usize>,
    /// The addresses of the callees of the calls.
    callees: HashSet<usize>,
    /// The addresses of the functions named without their types.
    bare: HashSet<usize>,
    index: usize,
    calls: HashMap<usize, &'a Bindings>,
}

impl<'a> Collector<'a> {
    /// Whether `site` is given its types where it is written. A name that is
    /// not called has them when they are closed, when it belongs to a `let`, or
    /// when it is a function that is stored: its reader can't tell which one it
    /// is. Elsewhere the backend goes by the function's name. The initializer
    /// of `let alias = identity` keeps the types that its calls give it.
    fn carries(&self, site: &Expr, bindings: &Bindings) -> bool {
        if !matches!(site, Expr::Identifier(_) | Expr::Path(_)) {
            return true;
        }
        let address = std::ptr::from_ref(site).addr();
        let stored = self.stored.contains(&address) && self.is_function(site);
        let alias = self.is_alias(address);
        bindings.iter().all(|(var, ty)| {
            let of_let = self.lets.contains_key(var) && !alias;
            stored || of_let || !crate::has_type_var(ty)
        })
    }

    fn is_function(&self, site: &Expr) -> bool {
        match site {
            Expr::Identifier(name) => self.functions.contains_key(name),
            Expr::Path(path) => self.functions.contains_key(&path.to_string()),
            _ => false,
        }
    }

    /// Whether a `let` names what is written at `address`.
    fn is_alias(&self, address: usize) -> bool {
        self.lets.values().any(|value| *value == address)
    }

    /// Notes a function named without its types, such as `collect` in
    /// `foldList (nodes, [], collect)`: the instance that names it binds them.
    fn leave_bare(&mut self, site: &Expr) {
        let address = std::ptr::from_ref(site).addr();
        let called = self.callees.contains(&address);
        if !called && self.is_function(site) && !self.is_alias(address) {
            let _ = self.bare.insert(address);
        }
    }

    /// Notes the values that `expression` stores.
    fn store(&mut self, expression: &Expr) {
        let stores = matches!(
            expression,
            Expr::List(..)
                | Expr::Map(_)
                | Expr::Object(_)
                | Expr::TypeConstructor { .. }
                | Expr::Update { .. }
        );
        AstNode::Expression(expression).for_each_child(|child| {
            if let (true, AstNode::Expression(value)) = (stores, child) {
                let _ = self.stored.insert(std::ptr::from_ref(value).addr());
            }
        });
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
        self.store(expression);
        if let Expr::Call { function, .. } = expression {
            let _ = self.callees.insert(std::ptr::from_ref(&**function).addr());
        }
        match self.bindings(expression) {
            Some(bindings) if self.carries(expression, bindings) => {
                let _ = self.calls.insert(self.index, bindings);
            }
            Some(_) => self.leave_bare(expression),
            None => {}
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
        functions: &checker.fn_sigs,
        stored: HashSet::new(),
        callees: HashSet::new(),
        bare: HashSet::new(),
        index: 0,
        calls: HashMap::new(),
    };
    walk_program(program, &mut collector);
    let calls = collector.calls.into_iter();
    let calls = calls.map(|(site, bindings)| (site, bindings.clone()));
    let uses = Mentions::of(&origins, &checker.let_vars, &collector.bare);
    (calls.collect(), uses)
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
