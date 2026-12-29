//! [CI-CODE-RULES] What an assertion of Rust asks, and an `if` that panics.

use crate::flow::Step;
use crate::rust_calls::is_plain;
use crate::rust_flow::{Arguments, Flow};
use crate::shape::Shows;
use crate::term::{differ, holds, same};
use crate::{rust_names, rust_shape};
use quote::ToTokens;
use syn::Expr;

impl Flow {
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

    pub(super) fn assertion(&mut self, name: &str, args: &Arguments) {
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

    /// `if cond { panic!() }`, which asks what `assert!(!cond)` does.
    pub(super) fn refuses(&mut self, cond: &Expr) {
        if !matches!(cond, Expr::Let(_)) {
            let holds: Expr = syn::parse_quote!(!(#cond));
            self.assertion("assert", &std::iter::once(holds).collect());
        }
    }

    /// Notes what an assertion asks about. The text that it fails with is no part of that.
    fn shows(&mut self, name: &str, args: &Arguments) {
        let places = if is_plain(name) { 1 } else { 2 };
        let asked = args.iter().take(places);
        let shapes = asked.map(|arg| rust_shape::of(&self.shapes, arg));
        self.steps.push(Step::Shows(Shows::of(shapes)));
    }
}
