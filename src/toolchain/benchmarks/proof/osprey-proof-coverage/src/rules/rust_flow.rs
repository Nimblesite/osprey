//! [CI-CODE-RULES] The steps of a Rust function.

use super::flow::Step;
use super::rust_term::Lets;
use super::term::{differ, holds, same};
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Block, Expr, Stmt, Token};

type Arguments = Punctuated<Expr, Token![,]>;

/// The steps of `body`, in order.
pub(super) fn steps(body: &Block) -> Vec<Step> {
    let mut flow = Flow::default();
    flow.visit_block(body);
    flow.steps
}

/// The name a macro is known by among the functions that ask.
pub(super) fn macro_name(name: &str) -> String {
    format!("{name}!")
}

#[derive(Default)]
struct Flow {
    steps: Vec<Step>,
    lets: Lets,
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
            _ => Step::Assert(true),
        };
        self.steps.push(step);
    }

    fn caught(&mut self, call: &syn::ExprCall) {
        let inner = self.within(|flow| visit::visit_expr_call(flow, call));
        self.steps.push(Step::Dropped(inner));
    }
}

fn callee(call: &syn::ExprCall) -> Option<String> {
    match &*call.func {
        Expr::Path(path) => Some(path.path.segments.last()?.ident.to_string()),
        _ => None,
    }
}

/// `if false`, whose body never runs.
fn never(condition: &Expr, lets: &Lets) -> bool {
    super::term::Term::Not(Box::new(lets.term(condition))).holds()
}

impl<'ast> Visit<'ast> for Flow {
    fn visit_item(&mut self, _: &'ast syn::Item) {}

    fn visit_stmt(&mut self, stmt: &'ast Stmt) {
        visit::visit_stmt(self, stmt);
        let asks = matches!(stmt, Stmt::Macro(m) if m.mac.path.segments.last().is_some_and(|s| s.ident.to_string().starts_with("assert")));
        if !asks && !matches!(stmt, Stmt::Local(_)) {
            self.lets.act();
        }
    }

    fn visit_local(&mut self, local: &'ast syn::Local) {
        let Some(init) = &local.init else { return };
        self.visit_expr(&init.expr);
        if let Some((_, otherwise)) = &init.diverge {
            let inner = self.within(|flow| flow.visit_expr(otherwise));
            self.steps.push(Step::When(inner));
        }
        self.lets.bind(&local.pat, &init.expr);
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
        self.steps
            .push(if error { Step::Throw } else { Step::Exit });
    }

    /// A function that is handed on is called by who gets it: `cases.for_each(asks)`.
    fn visit_expr_path(&mut self, e: &'ast syn::ExprPath) {
        self.steps.extend(
            e.path
                .segments
                .last()
                .map(|name| Step::Call(name.ident.to_string())),
        );
    }

    fn visit_expr_closure(&mut self, e: &'ast syn::ExprClosure) {
        let inner = self.within(|flow| flow.visit_expr(&e.body));
        self.steps.push(Step::Closure(inner));
    }

    fn visit_expr_call(&mut self, call: &'ast syn::ExprCall) {
        match callee(call) {
            Some(name) if name == "catch_unwind" => self.caught(call),
            _ => {
                call.args.iter().for_each(|arg| self.visit_expr(arg));
                self.visit_expr(&call.func);
            }
        }
    }

    fn visit_expr_method_call(&mut self, call: &'ast syn::ExprMethodCall) {
        visit::visit_expr_method_call(self, call);
        self.steps.push(Step::Call(call.method.to_string()));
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
