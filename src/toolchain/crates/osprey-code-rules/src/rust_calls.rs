//! [CI-CODE-RULES] What a call in Rust does with what it is given.

use crate::rust_cfg::may_hold;
use crate::rust_names::{called, handed, parts};
use crate::rust_term::Lets;
use std::collections::HashSet;
use syn::visit::{self, Visit};
use syn::{Expr, Signature};

/// The names that hold a value inside a function, so that they are no function themselves.
#[derive(Default)]
pub(super) struct Values(HashSet<String>);

impl Values {
    /// The values in the function of `sig` and `body`.
    pub(super) fn of(sig: &Signature, body: &syn::Block) -> HashSet<String> {
        let mut values = Self::default();
        values.visit_signature(sig);
        values.visit_block(body);
        values.0
    }
}

impl<'ast> Visit<'ast> for Values {
    fn visit_item(&mut self, _: &'ast syn::Item) {}

    fn visit_pat_ident(&mut self, own: &'ast syn::PatIdent) {
        let _new = self.0.insert(own.ident.to_string());
        visit::visit_pat_ident(self, own);
    }
}

/// Whether the assertion asks about its first argument alone.
pub(super) fn is_plain(name: &str) -> bool {
    matches!(name, "assert" | "debug_assert" | "prop_assert")
}

/// What calls a function once for each thing in a list, or for the one thing in an `Option`.
pub(super) const WALKS: [&str; 12] = [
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

/// The ones of these that an iterator only does once somebody takes its items.
pub(super) const LAZY: [&str; 5] = ["map", "filter", "filter_map", "flat_map", "inspect"];

/// What takes every item of an iterator.
pub(super) const DRIVES: [&str; 14] = [
    "collect",
    "count",
    "for_each",
    "try_for_each",
    "fold",
    "sum",
    "product",
    "last",
    "min",
    "max",
    "min_by_key",
    "max_by_key",
    "partition",
    "unzip",
];

/// Whether a function answers an `Option`: who calls it may never look whether there was something.
pub(super) fn is_optional(sig: &Signature) -> bool {
    let syn::ReturnType::Type(_, answer) = &sig.output else {
        return false;
    };
    matches!(&**answer, syn::Type::Path(own) if own.path.segments.last().is_some_and(|name| name.ident == "Option"))
}

/// The function that is called, as it is written.
pub(super) fn function(call: &syn::ExprCall) -> Option<String> {
    match &*call.func {
        Expr::Path(path) => handed(&parts(&path.path)),
        _ => None,
    }
}

pub(super) fn callee(call: &syn::ExprCall) -> Option<String> {
    match &*call.func {
        Expr::Path(path) => called(&parts(&path.path)),
        _ => None,
    }
}

/// The expression without what stands around it and changes nothing.
pub(super) fn bare(arg: &Expr) -> &Expr {
    match arg {
        Expr::Paren(own) => bare(&own.expr),
        Expr::Group(own) => bare(&own.expr),
        Expr::Reference(own) if own.mutability.is_none() => bare(&own.expr),
        own => own,
    }
}

/// Whether the operator compares two values.
pub(super) const fn is_question(op: &syn::BinOp) -> bool {
    use syn::BinOp::{And, Eq, Ge, Le, Ne, Or, Shl, Shr};
    matches!(
        op,
        And(_) | Eq(_) | Ge(_) | Le(_) | Ne(_) | Or(_) | Shl(_) | Shr(_)
    )
}

/// `std::process::exit(…)`, after which no test asks anything.
pub(super) fn exits(call: &syn::ExprCall) -> bool {
    matches!(&*call.func, Expr::Path(path) if path.path.segments.len() > 1 && path.path.segments.last().is_some_and(|name| name.ident == "exit"))
}

/// `if false`, whose body never runs.
pub(super) fn never(condition: &Expr, lets: &Lets) -> bool {
    let off = matches!(condition, Expr::Macro(own) if own.mac.path.is_ident("cfg") && !may_hold(&own.mac.tokens));
    off || lets.term(condition).negated().holds()
}
