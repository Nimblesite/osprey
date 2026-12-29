//! [CI-CODE-RULES] How often a loop runs, as far as the source says: over a list written out, or from one number to another.

use std::collections::BTreeMap;
use syn::punctuated::Punctuated;
use syn::visit::{self, Visit};
use syn::{Expr, Lit, RangeLimits, Token};

/// The lists that names stand for, by their lengths.
pub(super) type Sizes = BTreeMap<String, u64>;

/// The lengths of the lists that the constants of a file hold.
pub(super) fn of_constants(file: &syn::File) -> Sizes {
    let mut found = Lists(Sizes::new());
    found.visit_file(file);
    found.0
}

struct Lists(Sizes);

impl Lists {
    fn note(&mut self, name: &syn::Ident, value: &Expr) {
        if let Some(size) = times(value, &self.0) {
            let _old = self.0.insert(name.to_string(), size);
        }
    }
}

impl<'ast> Visit<'ast> for Lists {
    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.note(&item.ident, &item.expr);
    }

    fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
        self.note(&item.ident, &item.expr);
    }

    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        visit::visit_item_fn(self, item);
    }
}

/// How many things a loop over `cases` meets, when the source says so.
pub(super) fn times(cases: &Expr, known: &Sizes) -> Option<u64> {
    match cases {
        Expr::Reference(e) => times(&e.expr, known),
        Expr::Paren(e) => times(&e.expr, known),
        Expr::Array(list) => u64::try_from(list.elems.len()).ok(),
        Expr::Path(path) => known
            .get(&path.path.segments.last()?.ident.to_string())
            .copied(),
        Expr::Range(range) => between(range),
        Expr::MethodCall(call) => adapted(call, known),
        Expr::Macro(e) if e.mac.path.is_ident("vec") => {
            let items = e
                .mac
                .parse_body_with(Punctuated::<Expr, Token![,]>::parse_terminated);
            u64::try_from(items.ok()?.len()).ok()
        }
        _ => None,
    }
}

/// `list.iter().enumerate()` meets as many things as `list`.
fn adapted(call: &syn::ExprMethodCall, known: &Sizes) -> Option<u64> {
    match call.method.to_string().as_str() {
        "iter" | "into_iter" | "enumerate" | "copied" | "cloned" | "rev" => {
            times(&call.receiver, known)
        }
        "zip" => {
            let other = call.args.first().and_then(|other| times(other, known));
            times(&call.receiver, known).or(other)
        }
        _ => None,
    }
}

fn between(range: &syn::ExprRange) -> Option<u64> {
    let first = range.start.as_deref().map_or(Some(0), number)?;
    let last = range.end.as_deref().and_then(number)?;
    let closed = matches!(range.limits, RangeLimits::Closed(_));
    Some(last.saturating_add(u64::from(closed)).saturating_sub(first))
}

fn number(value: &Expr) -> Option<u64> {
    match value {
        Expr::Lit(lit) => match &lit.lit {
            Lit::Int(number) => number.base10_parse().ok(),
            _ => None,
        },
        _ => None,
    }
}
