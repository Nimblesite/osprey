//! Tail-position call scanner for general self-tail recursion (#507, #512).
//!
//! Finds every self-tail call reachable through blocks, match arms, and
//! inlined generic helpers whose call-only lambda argument sits in tail
//! position, and records which parameters stay invariant across all jumps.

use super::unwrap_block;
use crate::builder::Codegen;
use osprey_ast::{Expr, NamedArgument, Parameter, Stmt};
use std::collections::BTreeSet;

/// Peel single-expression blocks and type applications around a callee.
pub(super) fn callee_ident(mut expr: &Expr) -> Option<&str> {
    loop {
        match expr {
            Expr::Block {
                statements,
                value: Some(inner),
                ..
            } if statements.is_empty() => expr = inner,
            Expr::TypeApply { function, .. } => expr = function,
            Expr::Identifier(name) => return Some(name.as_str()),
            _ => return None,
        }
    }
}

/// Ordered argument references for a call to `param_names` (positional or named).
pub(super) fn match_call_args<'a>(
    param_names: &[String],
    arguments: &'a [Expr],
    named_arguments: &'a [NamedArgument],
) -> Option<Vec<&'a Expr>> {
    if named_arguments.is_empty() {
        return (arguments.len() == param_names.len()).then(|| arguments.iter().collect());
    }
    if !arguments.is_empty() || named_arguments.len() != param_names.len() {
        return None;
    }
    param_names
        .iter()
        .map(|p| {
            named_arguments
                .iter()
                .find(|n| &n.name == p)
                .map(|n| &n.value)
        })
        .collect()
}

pub(super) struct SelfTailScan {
    pub(super) varying: Vec<bool>,
    pub(super) view_only: Vec<bool>,
    pub(super) non_tail_self_ref: bool,
}

/// Scan `body` for tail-position self-calls; returns `Some`
/// when at least one self-tail call exists. `view_only[i]` is true when every
/// self-tail call passes either parameter `i` itself or a `...rest` pattern tail
/// derived directly from parameter `i`.
pub(super) fn scan_self_tail(
    cg: &Codegen,
    name: &str,
    param_names: &[String],
    body: &Expr,
) -> Option<SelfTailScan> {
    let mut scan = TailScan::new(cg, name, param_names);
    let views: Vec<BTreeSet<String>> = param_names
        .iter()
        .map(|p| BTreeSet::from([p.clone()]))
        .collect();
    scan.visit(body, &BTreeSet::new(), &views);
    scan.found_tail_call.then_some(SelfTailScan {
        varying: scan.varying,
        view_only: scan.view_only,
        non_tail_self_ref: scan.non_tail_self_ref,
    })
}

struct TailScan<'a> {
    cg: &'a Codegen,
    name: &'a str,
    param_names: &'a [String],
    found_tail_call: bool,
    non_tail_self_ref: bool,
    varying: Vec<bool>,
    view_only: Vec<bool>,
    visited_helpers: BTreeSet<String>,
}

impl<'a> TailScan<'a> {
    fn new(cg: &'a Codegen, name: &'a str, param_names: &'a [String]) -> Self {
        Self {
            cg,
            name,
            param_names,
            found_tail_call: false,
            non_tail_self_ref: false,
            varying: vec![false; param_names.len()],
            view_only: vec![true; param_names.len()],
            visited_helpers: BTreeSet::new(),
        }
    }

    fn visit(&mut self, expr: &Expr, shadowed: &BTreeSet<String>, views: &[BTreeSet<String>]) {
        if shadowed.contains(self.name) {
            return;
        }
        match expr {
            Expr::Block {
                statements,
                value: Some(tail),
                ..
            } => self.visit_block(statements, tail, shadowed, views),
            Expr::Match { value, arms } => self.visit_match(value, arms, shadowed, views),
            Expr::Call {
                function,
                arguments,
                named_arguments,
            } => self.visit_call(function, arguments, named_arguments, shadowed, views),
            _ => self.record_non_tail_expr(expr),
        }
    }

    fn record_non_tail_expr(&mut self, expr: &Expr) {
        if !self.non_tail_self_ref {
            let mut free = BTreeSet::new();
            osprey_ast::freevars::free_idents(expr, &mut free);
            self.non_tail_self_ref = free.contains(self.name);
        }
    }

    fn visit_block(
        &mut self,
        stmts: &[Stmt],
        tail: &Expr,
        shadowed: &BTreeSet<String>,
        views: &[BTreeSet<String>],
    ) {
        if !self.non_tail_self_ref {
            let mut free = BTreeSet::new();
            osprey_ast::freevars::free_idents_of_stmts(stmts, None, &mut free);
            self.non_tail_self_ref = free.contains(self.name);
        }
        let mut inner = shadowed.clone();
        let mut next_views = views.to_vec();
        for stmt in stmts {
            match stmt {
                Stmt::Let { name, .. } | Stmt::Function { name, .. } => {
                    let _ = inner.insert(name.clone());
                    for set in &mut next_views {
                        let _ = set.remove(name);
                    }
                }
                _ => {}
            }
        }
        self.visit(tail, &inner, &next_views);
    }

    fn visit_match(
        &mut self,
        value: &Expr,
        arms: &[osprey_ast::MatchArm],
        shadowed: &BTreeSet<String>,
        views: &[BTreeSet<String>],
    ) {
        self.record_non_tail_expr(value);
        let scrut = match unwrap_block(value) {
            Expr::Identifier(id) if !shadowed.contains(id) => Some(id.as_str()),
            _ => None,
        };
        for arm in arms {
            let mut inner = shadowed.clone();
            let mut next_views = views.to_vec();
            let bound = osprey_ast::freevars::pattern_bindings(&arm.pattern);
            for b in &bound {
                for set in &mut next_views {
                    let _ = set.remove(b);
                }
            }
            if let (
                Some(s),
                osprey_ast::Pattern::List {
                    rest: Some(tail), ..
                },
            ) = (scrut, &arm.pattern)
                && tail != "_"
            {
                self.record_list_tail(s, tail, &bound, &arm.body, views, &mut next_views);
            }
            inner.extend(bound);
            self.visit(&arm.body, &inner, &next_views);
        }
    }

    fn record_list_tail(
        &mut self,
        scrut: &str,
        tail: &str,
        bound: &[String],
        body: &Expr,
        views: &[BTreeSet<String>],
        next_views: &mut [BTreeSet<String>],
    ) {
        let mut free = BTreeSet::new();
        osprey_ast::freevars::free_idents(body, &mut free);
        let uses_tail = free.contains(tail);
        let uses_scrut = !bound.iter().any(|b| b == scrut) && free.contains(scrut);
        for (i, ((param, orig), next)) in self
            .param_names
            .iter()
            .zip(views.iter())
            .zip(next_views.iter_mut())
            .enumerate()
        {
            if param == scrut && orig.contains(scrut) {
                if uses_tail && uses_scrut {
                    if let Some(slot) = self.view_only.get_mut(i) {
                        *slot = false;
                    }
                } else if !uses_scrut {
                    let _ = next.insert(tail.to_owned());
                }
            }
        }
    }

    fn visit_call(
        &mut self,
        function: &Expr,
        arguments: &[Expr],
        named_arguments: &[NamedArgument],
        shadowed: &BTreeSet<String>,
        views: &[BTreeSet<String>],
    ) {
        if callee_ident(function) == Some(self.name) {
            return self.record_self_call(arguments, named_arguments, shadowed, views);
        }
        self.record_arguments(arguments, named_arguments);
        let given = arguments.len() + named_arguments.len();
        if let Some((parameters, body)) = called_lambda(function, given) {
            return self.visit_called_lambda(parameters, body, shadowed, views);
        }
        self.record_non_tail_expr(function);
        self.visit_inline_helper_tail(function, arguments, named_arguments, shadowed);
    }

    /// What a call is given is worked out before the call: no tail of the loop.
    fn record_arguments(&mut self, arguments: &[Expr], named_arguments: &[NamedArgument]) {
        let given = arguments.iter();
        for expr in given.chain(named_arguments.iter().map(|arg| &arg.value)) {
            self.record_non_tail_expr(expr);
        }
    }

    /// A lambda called where it stands, as `value |> \x => body` is: its body
    /// is lowered in place, so its tail is the caller's.
    fn visit_called_lambda(
        &mut self,
        parameters: &[Parameter],
        body: &Expr,
        shadowed: &BTreeSet<String>,
        views: &[BTreeSet<String>],
    ) {
        let mut inner = shadowed.clone();
        let mut next_views = views.to_vec();
        for parameter in parameters {
            let _ = inner.insert(parameter.name.clone());
            for set in &mut next_views {
                let _ = set.remove(&parameter.name);
            }
        }
        self.visit(body, &inner, &next_views);
    }

    fn record_self_call(
        &mut self,
        arguments: &[Expr],
        named_arguments: &[NamedArgument],
        shadowed: &BTreeSet<String>,
        views: &[BTreeSet<String>],
    ) {
        let Some(args) = match_call_args(self.param_names, arguments, named_arguments) else {
            return;
        };
        self.found_tail_call = true;
        for arg in &args {
            self.record_non_tail_expr(arg);
        }
        for (i, (param, arg)) in self.param_names.iter().zip(args).enumerate() {
            let same = !shadowed.contains(param)
                && matches!(unwrap_block(arg), Expr::Identifier(id) if id == param);
            if !same && let Some(slot) = self.varying.get_mut(i) {
                *slot = true;
            }
            let is_view = matches!(unwrap_block(arg), Expr::Identifier(id)
                if views.get(i).is_some_and(|set| set.contains(id)));
            if !is_view && let Some(slot) = self.view_only.get_mut(i) {
                *slot = false;
            }
        }
    }

    fn visit_inline_helper_tail(
        &mut self,
        function: &Expr,
        arguments: &[Expr],
        named_arguments: &[NamedArgument],
        shadowed: &BTreeSet<String>,
    ) {
        let Some((helper, groups)) = call_spine(function, arguments, named_arguments) else {
            return;
        };
        if shadowed.contains(helper) || !self.visited_helpers.insert(helper.to_owned()) {
            return;
        }
        if let Some((hparams, hbody)) = inlined_helper(self.cg, helper)
            && !crate::monofn::calls_itself(helper, hbody)
            && let Some((pairs, inner_body)) = peel_helper_groups(hparams, hbody, &groups)
        {
            let mut later = BTreeSet::new();
            for (params, args, named) in pairs.into_iter().rev() {
                self.visit_helper_lambdas(params, inner_body, args, named, shadowed, &later);
                later.extend(params.iter().map(|p| p.name.clone()));
            }
        }
        let _ = self.visited_helpers.remove(helper);
    }

    fn visit_helper_lambdas(
        &mut self,
        hparams: &[Parameter],
        hbody: &Expr,
        arguments: &[Expr],
        named_arguments: &[NamedArgument],
        shadowed: &BTreeSet<String>,
        shadowed_in_helper: &BTreeSet<String>,
    ) {
        let hnames: Vec<String> = hparams.iter().map(|p| p.name.clone()).collect();
        let Some(args) = match_call_args(&hnames, arguments, named_arguments) else {
            return;
        };
        for (hp, arg) in hparams.iter().zip(args) {
            if !shadowed_in_helper.contains(&hp.name)
                && let Expr::Lambda {
                    parameters, body, ..
                } = arg
                && crate::genfn::called_only(hbody, &hp.name, parameters.len())
                && crate::genfn::tail_calls_param(hbody, &hp.name)
            {
                let mut inner = shadowed.clone();
                inner.extend(parameters.iter().map(|p| p.name.clone()));
                let empty_views = vec![BTreeSet::new(); self.param_names.len()];
                self.visit(body, &inner, &empty_views);
            }
        }
    }
}

/// The parameters and the body of a lambda that takes as many arguments as it
/// is given.
fn called_lambda(function: &Expr, given: usize) -> Option<(&[Parameter], &Expr)> {
    match unwrap_block(function) {
        Expr::Lambda {
            parameters, body, ..
        } if parameters.len() == given => Some((parameters, body)),
        _ => None,
    }
}

/// The parameters and the body of `helper`, when a call of it may be lowered
/// in place.
fn inlined_helper<'a>(cg: &'a Codegen, helper: &str) -> Option<(&'a [Parameter], &'a Expr)> {
    let generic = cg.fn_defs.get(helper);
    generic
        .map(|(params, body, _)| (params.as_slice(), body.as_ref()))
        .or_else(|| {
            let caller = cg.small_fns.callers.get(helper);
            caller.map(|(params, body)| (params.as_slice(), body))
        })
}

type ArgGroups<'a> = Vec<(&'a [Expr], &'a [NamedArgument])>;
type HelperPairs<'a> = Vec<(&'a [Parameter], &'a [Expr], &'a [NamedArgument])>;

fn call_spine<'a>(
    mut expr: &'a Expr,
    arguments: &'a [Expr],
    named_arguments: &'a [NamedArgument],
) -> Option<(&'a str, ArgGroups<'a>)> {
    let mut groups = vec![(arguments, named_arguments)];
    loop {
        match unwrap_block(expr) {
            Expr::TypeApply { function, .. } => expr = function,
            Expr::Call {
                function,
                arguments,
                named_arguments,
            } => {
                groups.push((arguments.as_slice(), named_arguments.as_slice()));
                expr = function;
            }
            Expr::Identifier(name) => {
                groups.reverse();
                return Some((name.as_str(), groups));
            }
            _ => return None,
        }
    }
}

fn peel_helper_groups<'a>(
    hparams: &'a [Parameter],
    mut hbody: &'a Expr,
    groups: &[(&'a [Expr], &'a [NamedArgument])],
) -> Option<(HelperPairs<'a>, &'a Expr)> {
    let (first, rest) = groups.split_first()?;
    let mut pairs = vec![(hparams, first.0, first.1)];
    for &(args, named) in rest {
        let Expr::Lambda {
            parameters, body, ..
        } = unwrap_block(hbody)
        else {
            return None;
        };
        pairs.push((parameters.as_slice(), args, named));
        hbody = body;
    }
    Some((pairs, hbody))
}
