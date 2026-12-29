//! [CI-CODE-RULES] The steps of a Rust function.

use crate::flow::{judged, Names, Step};
use crate::limits::Given;
use crate::rust_calls::{
    bare, callee, exits, function, is_optional, is_plain, is_question, never, Values, DRIVES, LAZY,
    WALKS,
};
use crate::rust_cfg::{is_partial, of_statement, skipped};
use crate::rust_names::{self, handed, macro_name, method_name, parts};
use crate::rust_own::Own;
use crate::rust_shape;
use crate::rust_sizes::{times, Sizes};
use crate::rust_term::{plain_name, Lets};
use crate::shape::{Shapes, Shows};
use crate::term::{differ, holds, same};
use quote::ToTokens;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Signature, Stmt, Token};

type Arguments = Punctuated<Expr, Token![,]>;

/// The steps of a function, in order. `sizes` has the lists of its file, and `own` its macros.
pub(super) fn steps(sig: &Signature, body: &Block, sizes: &Sizes, own: &Rc<Own>) -> Vec<Step> {
    let mut flow = Flow {
        values: Values::of(sig, body),
        sizes: sizes.clone(),
        own: Rc::clone(own),
        closed: is_optional(sig),
        ..Flow::default()
    };
    if sig.asyncness.is_some() {
        flow.steps.push(Step::Later);
    }
    flow.visit_block(body);
    if let Some(Stmt::Expr(last, None)) = body.stmts.last() {
        flow.steps.push(Step::Answers(rust_names::of(last)));
        flow.yields(last);
    }
    flow.steps
}

#[derive(Default)]
struct Flow {
    steps: Vec<Step>,
    lets: Lets,
    shapes: Shapes,
    sizes: Sizes,
    own: Rc<Own>,
    values: HashSet<String>,
    /// Closures by the names they were given. Nothing in them runs until the name is used.
    closures: HashMap<String, Vec<Step>>,
    /// Whether the steps stand in a closure, whose errors go to who calls it.
    closed: bool,
    /// Whether somebody awaits the call or the block that comes next.
    awaited: bool,
    /// Whether somebody takes every item of the iterator that comes next.
    driven: bool,
}

impl Flow {
    /// The steps that `visit` finds, apart from the ones around it.
    fn within(&mut self, visit: impl FnOnce(&mut Self)) -> Vec<Step> {
        let outer = std::mem::take(&mut self.steps);
        visit(self);
        std::mem::replace(&mut self.steps, outer)
    }

    /// What the assertion `name` asks. The build of a release leaves out what is asked for debugging.
    fn asks(&self, name: &str, args: &Arguments) -> Step {
        let mut terms = args.iter().map(|arg| self.lets.term(arg));
        let (first, second) = (terms.next(), terms.next());
        match (first, second) {
            (Some(a), Some(b)) if name.ends_with("_eq") => same(&a, &b),
            (Some(a), Some(b)) if name.ends_with("_ne") => differ(&a, &b),
            (Some(a), _) if is_plain(name) => holds(&a),
            _ => holds(&self.lets.text(args.to_token_stream())),
        }
    }

    fn assertion(&mut self, name: &str, args: &Arguments) {
        let step = self.asks(name, args);
        self.steps.push(Step::Aims(rust_names::of(args)));
        if matches!(step, Step::Asks(_)) {
            self.shows(name, args);
        }
        self.steps.push(if name.starts_with("debug_") {
            Step::Loop(None, vec![step])
        } else {
            step
        });
        for arg in args {
            let _called = self.lets.ran(arg);
        }
    }

    /// Notes what an assertion asks about. The text that it fails with is no part of that.
    fn shows(&mut self, name: &str, args: &Arguments) {
        let places = if is_plain(name) { 1 } else { 2 };
        let asked = args.iter().take(places);
        let shapes = asked.map(|arg| rust_shape::of(&self.shapes, arg));
        self.steps.push(Step::Shows(Shows::of(shapes)));
    }

    /// Notes that `to` may be something else from here on, made from `from`.
    fn changes(&mut self, to: &Expr, from: &Expr) {
        let shape = rust_shape::of(&self.shapes, from);
        self.shapes.change(self.held(rust_names::of(to)), &shape);
    }

    /// The ones of `names` that hold a value here: `got` in `Ok(got)`.
    fn held(&self, mut names: Names) -> Names {
        let is_value = |name: &String| !name.starts_with(char::is_uppercase);
        names.retain(|name| is_value(name) && self.values.contains(name));
        names
    }

    /// Notes what the function answers here.
    fn yields(&mut self, answer: &Expr) {
        let shape = rust_shape::of(&self.shapes, answer);
        self.steps.push(Step::Yields(shape));
    }

    /// Gives the names in `to` a part of what `from` is.
    fn shapes(&mut self, to: Names, from: &Expr) {
        let shape = rust_shape::of(&self.shapes, from);
        self.shapes.bind(self.held(to), &shape);
    }

    /// The steps of a closure's body.
    fn closure(&mut self, body: &Expr) -> Step {
        let outer = std::mem::replace(&mut self.closed, true);
        let inner = self.within(|flow| flow.visit_expr(body));
        self.closed = outer;
        Step::Closure(inner)
    }

    /// The steps of what a call is given. A function in it is only handed on.
    fn argument(&mut self, arg: &Expr) {
        let handed = matches!(bare(arg), Expr::Closure(_) | Expr::Path(_));
        let inner = self.within(|flow| flow.visit_expr(arg));
        if handed && !inner.is_empty() {
            self.steps.push(Step::Handed(inner));
        } else {
            self.steps.extend(inner);
        }
    }

    /// The steps of the arguments of the function `name`.
    fn arguments(&mut self, name: &str, args: &Arguments) {
        for arg in args {
            self.awaited = name.trim_start_matches('.') == "block_on";
            self.argument(arg);
            self.awaited = false;
        }
    }

    /// The steps of what a method is called on.
    fn receiver(&mut self, call: &syn::ExprMethodCall, driven: bool) {
        self.driven = driven || DRIVES.iter().any(|name| call.method == name);
        self.visit_expr(&call.receiver);
        self.driven = false;
    }

    /// How often a method runs what it is given for each thing in its receiver. An iterator does so only for who takes
    /// its items.
    fn cases(&self, call: &syn::ExprMethodCall, driven: bool) -> Option<u64> {
        let lazy = LAZY.iter().any(|name| call.method == name);
        let runs = driven || !lazy || matches!(bare(&call.receiver), Expr::Array(_));
        runs.then(|| times(&call.receiver, &self.sizes)).flatten()
    }

    /// Notes that the names in `to` get a value that is made of `from`.
    fn sets(&mut self, to: Names, from: &Names) {
        if !to.is_empty() {
            self.steps.push(Step::Sets(to, from.clone()));
        }
    }

    /// Notes that what a call is given ends up in the values that it may change, and in what its closures take.
    fn mixes(&mut self, args: &Arguments, from: &Names) {
        for arg in args {
            match bare(arg) {
                Expr::Closure(own) => self.sets(rust_names::of(&own.inputs), from),
                Expr::Reference(own) if own.mutability.is_some() => {
                    self.sets(rust_names::of(&own.expr), from);
                }
                _ => {}
            }
        }
    }

    /// Notes that what a method is given ends up in its receiver, and the receiver in what its closures take.
    fn passes(&mut self, call: &syn::ExprMethodCall) {
        let from = rust_names::of(call);
        let mut to = rust_names::of(&call.receiver);
        to.retain(|name| self.values.contains(name));
        self.sets(to, &from);
        self.mixes(&call.args, &from);
    }

    /// A macro that asks nothing by itself: `write!(out, "{}", check(9))` puts what it is given into the first.
    fn writes(&mut self, name: &str, args: &Arguments) {
        let from = rust_names::of(args);
        let first = args.first().map_or_else(Names::new, rust_names::of);
        self.sets(first, &from);
        self.steps.push(Step::Feeds(name.to_owned(), from));
        self.steps.push(Step::Call(name.to_owned()));
    }

    /// A closure that gets a name. Nothing in it runs until the name is used.
    fn named(&mut self, name: String, own: &syn::ExprClosure) {
        let steps = vec![self.closure(&own.body)];
        self.sets(Names::from([name.clone()]), &rust_names::of(&own.body));
        self.shapes(Names::from([name.clone()]), &own.body);
        self.steps.push(Step::Owns(name.clone()));
        drop(self.closures.insert(name, steps));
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
        let Some(name) = name else { return };
        self.steps
            .push(Step::Feeds(name.clone(), rust_names::of(args)));
        let places = args.iter().map(|arg| rust_shape::of(&self.shapes, arg));
        let shows = Shows::through(&name, places);
        self.steps.push(Step::Shows(shows));
        let args = args.iter().map(|arg| self.lets.term(arg)).collect();
        self.steps.push(Step::Gives(Given::of(name, args)));
    }

    fn awaits(&mut self, awaited: bool, name: Option<String>) {
        self.steps
            .extend(name.filter(|_| awaited).map(Step::Awaits));
    }

    fn caught(&mut self, call: &syn::ExprCall) {
        let inner = self.within(|flow| visit::visit_expr_call(flow, call));
        self.steps.push(Step::Dropped(inner));
    }
}

impl<'ast> Visit<'ast> for Flow {
    /// A function inside this one is no part of it until it is called.
    fn visit_item(&mut self, item: &'ast syn::Item) {
        if let syn::Item::Fn(own) = item {
            self.steps.push(Step::Owns(own.sig.ident.to_string()));
        }
    }

    /// What the build leaves out is no part of the function, and what some builds leave out is asked in some.
    fn visit_stmt(&mut self, stmt: &'ast Stmt) {
        let attrs = of_statement(stmt);
        if skipped(&attrs) {
            return;
        }
        let steps = self.within(|flow| visit::visit_stmt(flow, stmt));
        if is_partial(&attrs) {
            self.steps.push(Step::When(steps));
        } else {
            self.steps.extend(steps);
        }
        let asks = matches!(stmt, Stmt::Macro(m) if self.own.asserts(&m.mac.path));
        if let Stmt::Expr(Expr::MethodCall(call), Some(_)) = stmt {
            self.changes(&call.receiver, &call.receiver);
        }
        if !asks && !matches!(stmt, Stmt::Local(_)) {
            self.lets.act();
        }
    }

    fn visit_local(&mut self, local: &'ast syn::Local) {
        let Some(init) = &local.init else { return };
        if let (Expr::Closure(own), Some(name)) = (&*init.expr, plain_name(&local.pat)) {
            return self.named(name, own);
        }
        self.visit_expr(&init.expr);
        if let Some((_, otherwise)) = &init.diverge {
            let inner = self.within(|flow| flow.visit_expr(otherwise));
            let from = rust_names::of(&init.expr);
            self.steps
                .extend(judged(from, std::slice::from_ref(&inner)));
            self.steps.push(Step::When(inner));
        }
        self.sets(rust_names::of(&local.pat), &rust_names::of(&init.expr));
        self.bind(&local.pat, &init.expr);
        self.shapes(rust_names::of(&local.pat), &init.expr);
    }

    fn visit_expr_for_loop(&mut self, e: &'ast syn::ExprForLoop) {
        self.driven = true;
        self.visit_expr(&e.expr);
        self.driven = false;
        self.sets(rust_names::of(&e.pat), &rust_names::of(&e.expr));
        self.shapes(rust_names::of(&e.pat), &e.expr);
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
        let mut ways = vec![self.within(|flow| flow.visit_block(&e.then_branch))];
        if let Some((_, other)) = &e.else_branch {
            ways.push(self.within(|flow| flow.visit_expr(other)));
        }
        self.steps.extend(judged(rust_names::of(&e.cond), &ways));
        self.steps.push(match (ways.len(), ways.pop()) {
            (1, Some(then)) => Step::When(then),
            (_, last) => Step::Either(ways.into_iter().chain(last).collect()),
        });
    }

    fn visit_expr_let(&mut self, e: &'ast syn::ExprLet) {
        self.visit_expr(&e.expr);
        self.sets(rust_names::of(&e.pat), &rust_names::of(&e.expr));
        self.shapes(rust_names::of(&e.pat), &e.expr);
    }

    fn visit_expr_assign(&mut self, e: &'ast syn::ExprAssign) {
        visit::visit_expr_assign(self, e);
        self.sets(rust_names::of(&e.left), &rust_names::of(&e.right));
        self.changes(&e.left, &e.right);
    }

    /// `sum += value`, among the others.
    fn visit_expr_binary(&mut self, e: &'ast syn::ExprBinary) {
        visit::visit_expr_binary(self, e);
        if e.op.to_token_stream().to_string().len() > 1 && !is_question(&e.op) {
            self.sets(rust_names::of(&e.left), &rust_names::of(&e.right));
            self.changes(&e.left, &e.right);
        }
    }

    fn visit_expr_match(&mut self, e: &'ast syn::ExprMatch) {
        self.visit_expr(&e.expr);
        let from = rust_names::of(&e.expr);
        for arm in &e.arms {
            self.sets(rust_names::of(&arm.pat), &from);
            self.shapes(rust_names::of(&arm.pat), &e.expr);
        }
        let arms = e.arms.iter();
        let arms: Vec<_> = arms
            .map(|arm| self.within(|flow| flow.visit_expr(&arm.body)))
            .collect();
        self.steps.extend(judged(from, &arms));
        self.steps.push(Step::Either(arms));
    }

    fn visit_expr_return(&mut self, e: &'ast syn::ExprReturn) {
        visit::visit_expr_return(self, e);
        let error = matches!(e.expr.as_deref(), Some(Expr::Call(call)) if callee(call).is_some_and(|name| name == "Err"));
        let fails = error && !self.closed;
        self.steps.push(Step::Answers(rust_names::of(e)));
        if let Some(answer) = &e.expr {
            self.yields(answer);
        }
        self.steps
            .push(if fails { Step::Throw } else { Step::Exit });
    }

    /// A function that is handed on is called by who gets it: `cases.for_each(asks)`.
    fn visit_expr_path(&mut self, e: &'ast syn::ExprPath) {
        let own = e.path.get_ident().map(ToString::to_string);
        match own.as_ref().and_then(|name| self.closures.get(name)) {
            Some(steps) => self.steps.extend(steps.clone()),
            None if own.is_some_and(|name| self.values.contains(&name)) => {}
            None => self.steps.extend(handed(&parts(&e.path)).map(Step::Call)),
        }
    }

    fn visit_expr_closure(&mut self, e: &'ast syn::ExprClosure) {
        let step = self.closure(&e.body);
        self.steps.push(match e.asyncness {
            Some(_) => Step::Handed(vec![step]),
            None => step,
        });
    }

    fn visit_expr_await(&mut self, e: &'ast syn::ExprAwait) {
        self.awaited = true;
        self.visit_expr(&e.base);
        self.awaited = false;
    }

    /// Nothing in the block runs until somebody awaits it.
    fn visit_expr_async(&mut self, e: &'ast syn::ExprAsync) {
        let awaited = std::mem::take(&mut self.awaited);
        let outer = std::mem::replace(&mut self.closed, true);
        let inner = vec![Step::Closure(
            self.within(|flow| flow.visit_block(&e.block)),
        )];
        self.closed = outer;
        self.steps.push(if awaited {
            Step::Closure(inner)
        } else {
            Step::Handed(inner)
        });
    }

    /// `check(9)?` leaves a closure without a word where the answer is an error.
    fn visit_expr_try(&mut self, e: &'ast syn::ExprTry) {
        self.visit_expr(&e.expr);
        if self.closed {
            self.steps.push(Step::When(vec![Step::Exit]));
        }
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        let awaited = std::mem::take(&mut self.awaited);
        self.driven = false;
        match callee(call) {
            Some(name) if name == "catch_unwind" => self.caught(call),
            Some(_) if exits(call) => self.steps.push(Step::Exit),
            name => {
                self.arguments(name.as_deref().unwrap_or_default(), &call.args);
                self.mixes(&call.args, &rust_names::of(call));
                self.awaits(awaited, function(call));
                self.gives(name, &call.args);
                self.visit_expr(&call.func);
            }
        }
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        let method = call.method.to_string();
        let awaited = std::mem::take(&mut self.awaited);
        let driven = std::mem::take(&mut self.driven);
        self.receiver(call, driven);
        if WALKS.contains(&method.as_str()) {
            let given = self.within(|flow| call.args.iter().for_each(|arg| flow.visit_expr(arg)));
            let cases = self.cases(call, driven);
            self.steps.push(Step::Loop(cases, given));
        } else {
            self.arguments(&method, &call.args);
        }
        self.passes(call);
        self.awaits(awaited, Some(method_name(&method)));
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
            name if self.own.asserts(&mac.path) => self.assertion(name, &args),
            _ => self.writes(&macro_name(&name), &args),
        }
    }
}
