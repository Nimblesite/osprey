//! [CI-CODE-RULES] The steps of a Rust function.

use crate::flow::Step;
use crate::limits::Given;
use crate::rust_cfg::may_hold;
use crate::rust_sizes::{times, Sizes};
use crate::rust_term::{plain_name, Lets};
use crate::term::{differ, holds, same};
use quote::ToTokens;
use std::collections::{HashMap, HashSet};
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Signature, Stmt, Token};

type Arguments = Punctuated<Expr, Token![,]>;

/// The names that hold a value inside a function, so that they are no function themselves.
#[derive(Default)]
struct Values(HashSet<String>);

impl<'ast> Visit<'ast> for Values {
    fn visit_item(&mut self, _: &'ast syn::Item) {}

    fn visit_pat_ident(&mut self, own: &'ast syn::PatIdent) {
        let _new = self.0.insert(own.ident.to_string());
        visit::visit_pat_ident(self, own);
    }
}

/// The steps of a function, in order. `sizes` has the lists of its file.
pub(super) fn steps(sig: &Signature, body: &Block, sizes: &Sizes) -> Vec<Step> {
    let mut values = Values::default();
    values.visit_signature(sig);
    values.visit_block(body);
    let mut flow = Flow {
        values: values.0,
        sizes: sizes.clone(),
        ..Flow::default()
    };
    flow.visit_block(body);
    flow.steps
}

/// The name a method is known by among the functions that ask: `worker.run()` is no call of a function `run`.
pub(super) fn method_name(name: &str) -> String {
    format!(".{name}")
}

/// The name a macro is known by among the functions that ask.
pub(super) fn macro_name(name: &str) -> String {
    format!("{name}!")
}

#[derive(Default)]
struct Flow {
    steps: Vec<Step>,
    lets: Lets,
    sizes: Sizes,
    values: HashSet<String>,
    /// Closures by the names they were given. Nothing in them runs until the name is used.
    closures: HashMap<String, Vec<Step>>,
    /// Whether the steps stand in a closure, whose errors go to who calls it.
    closed: bool,
}

impl Flow {
    /// The steps that `visit` finds, apart from the ones around it.
    fn within(&mut self, visit: impl FnOnce(&mut Self)) -> Vec<Step> {
        let outer = std::mem::take(&mut self.steps);
        visit(self);
        std::mem::replace(&mut self.steps, outer)
    }

    fn assertion(&mut self, name: &str, args: &Arguments) {
        let mut terms = args.iter().map(|arg| self.lets.term(arg));
        let (first, second) = (terms.next(), terms.next());
        let step = match (first, second) {
            (Some(a), Some(b)) if name.ends_with("_eq") => same(&a, &b),
            (Some(a), Some(b)) if name.ends_with("_ne") => differ(&a, &b),
            (Some(a), _) if matches!(name, "assert" | "debug_assert" | "prop_assert") => holds(&a),
            _ => holds(&self.lets.text(args.to_token_stream())),
        };
        self.steps.push(step);
        for arg in args {
            let _called = self.lets.ran(arg);
        }
    }

    /// The steps of a closure's body.
    fn closure(&mut self, body: &Expr) -> Step {
        let outer = std::mem::replace(&mut self.closed, true);
        let inner = self.within(|flow| flow.visit_expr(body));
        self.closed = outer;
        Step::Closure(inner)
    }

    fn repeated(&mut self, times: Option<u64>, body: &Block) {
        let inner = self.within(|flow| flow.visit_block(body));
        self.steps.push(Step::Loop(times, inner));
    }

    /// Binds what is no closure to its name.
    fn bind(&mut self, pattern: &syn::Pat, value: &Expr) {
        if let Some(name) = plain_name(pattern) {
            drop(self.closures.remove(&name));
            let _old = match times(value, &self.sizes) {
                Some(size) => self.sizes.insert(name, size),
                None => self.sizes.remove(&name),
            };
        }
        self.lets.bind(pattern, value);
    }

    /// Notes what a call hands over, for a function that asks in the test's place.
    fn gives(&mut self, name: Option<String>, args: &Arguments) {
        let args = args.iter().map(|arg| self.lets.term(arg)).collect();
        let given = name.map(|name| Step::Gives(Given::of(name, args)));
        self.steps.extend(given);
    }

    fn caught(&mut self, call: &syn::ExprCall) {
        let inner = self.within(|flow| visit::visit_expr_call(flow, call));
        self.steps.push(Step::Dropped(inner));
    }
}

/// What calls a function once for each thing in a list, or for the one thing in an `Option`.
const WALKS: [&str; 12] = [
    "for_each",
    "try_for_each",
    "map",
    "filter",
    "filter_map",
    "flat_map",
    "inspect",
    "fold",
    "all",
    "any",
    "and_then",
    "is_some_and",
];

fn callee(call: &syn::ExprCall) -> Option<String> {
    match &*call.func {
        Expr::Path(path) => called(&path.path),
        _ => None,
    }
}

/// Modules of the standard library whose functions are called through them: `fs::write` is no `write` of ours.
const STANDARD: [&str; 8] = [
    "std", "core", "alloc", "fs", "env", "thread", "process", "mem",
];

/// The function of ours that `path` hands on, with its module when it is called through one.
fn handed(path: &syn::Path) -> Option<String> {
    let names: Vec<String> = path.segments.iter().map(|s| s.ident.to_string()).collect();
    match names.as_slice() {
        [first, _, ..] if STANDARD.contains(&first.as_str()) => None,
        [.., module, name] if !module.starts_with(char::is_uppercase) => {
            Some(format!("{module}::{name}"))
        }
        _ => called(path),
    }
}

/// `run` for `run` and `module::run`, and `.run` for `Worker::run`.
fn called(path: &syn::Path) -> Option<String> {
    let mut names = path.segments.iter().rev().map(|s| s.ident.to_string());
    let name = names.next()?;
    let of_type = names
        .next()
        .is_some_and(|of| of.starts_with(char::is_uppercase));
    Some(if of_type { method_name(&name) } else { name })
}

/// `std::process::exit(…)`, after which no test asks anything.
fn exits(call: &syn::ExprCall) -> bool {
    matches!(&*call.func, Expr::Path(path) if path.path.segments.len() > 1 && path.path.segments.last().is_some_and(|name| name.ident == "exit"))
}

/// `if false`, whose body never runs.
fn never(condition: &Expr, lets: &Lets) -> bool {
    let off = matches!(condition, Expr::Macro(own) if own.mac.path.is_ident("cfg") && !may_hold(&own.mac.tokens));
    off || lets.term(condition).negated().holds()
}

impl<'ast> Visit<'ast> for Flow {
    /// A function inside this one is no part of it until it is called.
    fn visit_item(&mut self, item: &'ast syn::Item) {
        if let syn::Item::Fn(own) = item {
            self.steps.push(Step::Owns(own.sig.ident.to_string()));
        }
    }

    fn visit_stmt(&mut self, stmt: &'ast Stmt) {
        visit::visit_stmt(self, stmt);
        let asks = matches!(stmt, Stmt::Macro(m) if m.mac.path.segments.last().is_some_and(|s| s.ident.to_string().starts_with("assert")));
        if !asks && !matches!(stmt, Stmt::Local(_)) {
            self.lets.act();
        }
    }

    fn visit_local(&mut self, local: &'ast syn::Local) {
        let Some(init) = &local.init else { return };
        if let (Expr::Closure(own), Some(name)) = (&*init.expr, plain_name(&local.pat)) {
            let steps = vec![self.closure(&own.body)];
            self.steps.push(Step::Owns(name.clone()));
            drop(self.closures.insert(name, steps));
            return;
        }
        self.visit_expr(&init.expr);
        if let Some((_, otherwise)) = &init.diverge {
            let inner = self.within(|flow| flow.visit_expr(otherwise));
            self.steps.push(Step::When(inner));
        }
        self.bind(&local.pat, &init.expr);
    }

    fn visit_expr_for_loop(&mut self, e: &'ast syn::ExprForLoop) {
        self.visit_expr(&e.expr);
        self.repeated(times(&e.expr, &self.sizes), &e.body);
    }

    fn visit_expr_while(&mut self, e: &'ast syn::ExprWhile) {
        self.visit_expr(&e.cond);
        let runs = never(&e.cond, &self.lets).then_some(0);
        self.repeated(runs, &e.body);
    }

    fn visit_expr_loop(&mut self, e: &'ast syn::ExprLoop) {
        self.repeated(Some(1), &e.body);
    }

    fn visit_expr_break(&mut self, e: &'ast syn::ExprBreak) {
        visit::visit_expr_break(self, e);
        self.steps.push(Step::Next);
    }

    fn visit_expr_continue(&mut self, _: &'ast syn::ExprContinue) {
        self.steps.push(Step::Next);
    }

    fn visit_expr_if(&mut self, e: &'ast syn::ExprIf) {
        self.visit_expr(&e.cond);
        if never(&e.cond, &self.lets) {
            return;
        }
        let then = self.within(|flow| flow.visit_block(&e.then_branch));
        match &e.else_branch {
            Some((_, other)) => {
                let other = self.within(|flow| flow.visit_expr(other));
                self.steps.push(Step::Either(vec![then, other]));
            }
            None => self.steps.push(Step::When(then)),
        }
    }

    fn visit_expr_match(&mut self, e: &'ast syn::ExprMatch) {
        self.visit_expr(&e.expr);
        let arms = e
            .arms
            .iter()
            .map(|arm| self.within(|flow| flow.visit_expr(&arm.body)))
            .collect();
        self.steps.push(Step::Either(arms));
    }

    fn visit_expr_return(&mut self, e: &'ast syn::ExprReturn) {
        visit::visit_expr_return(self, e);
        let error = matches!(e.expr.as_deref(), Some(Expr::Call(call)) if callee(call).is_some_and(|name| name == "Err"));
        let fails = error && !self.closed;
        self.steps
            .push(if fails { Step::Throw } else { Step::Exit });
    }

    /// A function that is handed on is called by who gets it: `cases.for_each(asks)`.
    fn visit_expr_path(&mut self, e: &'ast syn::ExprPath) {
        let own = e.path.get_ident().map(ToString::to_string);
        match own.as_ref().and_then(|name| self.closures.get(name)) {
            Some(steps) => self.steps.extend(steps.clone()),
            None if own.is_some_and(|name| self.values.contains(&name)) => {}
            None => self.steps.extend(handed(&e.path).map(Step::Call)),
        }
    }

    fn visit_expr_closure(&mut self, e: &'ast syn::ExprClosure) {
        let step = self.closure(&e.body);
        self.steps.push(step);
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        match callee(call) {
            Some(name) if name == "catch_unwind" => self.caught(call),
            Some(_) if exits(call) => self.steps.push(Step::Exit),
            name => {
                call.args.iter().for_each(|arg| self.visit_expr(arg));
                self.gives(name, &call.args);
                self.visit_expr(&call.func);
            }
        }
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let method = call.method.to_string();
        self.visit_expr(&call.receiver);
        let given = self.within(|flow| call.args.iter().for_each(|arg| flow.visit_expr(arg)));
        if WALKS.contains(&method.as_str()) {
            let cases = times(&call.receiver, &self.sizes);
            self.steps.push(Step::Loop(cases, given));
        } else {
            self.steps.extend(given);
        }
        self.gives(Some(method_name(&method)), &call.args);
        self.steps.push(Step::Call(method_name(&method)));
    }

    fn visit_macro(&mut self, mac: &'ast syn::Macro) {
        let Some(name) = mac.path.segments.last().map(|s| s.ident.to_string()) else {
            return;
        };
        let args = mac.parse_body_with(Arguments::parse_terminated);
        let args = args.unwrap_or_default();
        let inner = self.within(|flow| args.iter().for_each(|arg| flow.visit_expr(arg)));
        self.steps.extend(inner);
        match name.as_str() {
            "panic" | "unreachable" | "todo" | "unimplemented" | "bail" => {
                self.steps.push(Step::Throw);
            }
            name if name.split('_').any(|word| word == "assert") => self.assertion(name, &args),
            _ => self.steps.push(Step::Call(macro_name(&name))),
        }
    }
}
