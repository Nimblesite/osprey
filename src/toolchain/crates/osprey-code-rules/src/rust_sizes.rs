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
        Expr::Repeat(list) => number(&list.len),
        Expr::Call(call) => is_new(&call.func).then_some(0),
        Expr::Lit(lit) => match &lit.lit {
            Lit::Str(text) => u64::try_from(text.value().chars().count()).ok(),
            _ => None,
        },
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

/// `Vec::new()`, `iter::empty()`: a list that nothing was put into.
fn is_new(made: &Expr) -> bool {
    let named = |path: &syn::Path| {
        let mut names = path
            .segments
            .iter()
            .rev()
            .map(|part| part.ident.to_string());
        let own = names.next().unwrap_or_default();
        let of = names.next().unwrap_or_default();
        matches!(
            (of.as_str(), own.as_str()),
            (
                "Vec" | "VecDeque" | "HashMap" | "HashSet" | "BTreeMap" | "BTreeSet" | "String",
                "new" | "default"
            ) | ("iter", "empty")
        )
    };
    matches!(made, Expr::Path(own) if named(&own.path))
}

/// `list.iter().enumerate()` meets as many things as `list`.
fn adapted(call: &syn::ExprMethodCall, known: &Sizes) -> Option<u64> {
    match call.method.to_string().as_str() {
        "iter" | "into_iter" | "iter_mut" | "enumerate" | "copied" | "cloned" | "rev"
        | "to_vec" | "map" | "chars" | "collect" | "peekable" => times(&call.receiver, known),
        "take" | "skip" => {
            let (all, some) = (times(&call.receiver, known), number(call.args.first()?));
            let taken = call.method == "take";
            match (all, some?) {
                (_, 0) if taken => Some(0),
                (all, some) if taken => all.map(|all| all.min(some)),
                (all, some) => all.map(|all| all.saturating_sub(some)),
            }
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
