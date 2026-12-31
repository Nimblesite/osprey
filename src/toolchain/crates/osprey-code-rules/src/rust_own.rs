//! [CI-CODE-RULES] Which macros are the language's assertions. A file may bring one of its own by the same name.

use crate::flow::Names;
use crate::rust_names::parts;
use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;
use syn::visit::Visit;

const ASSERTIONS: [&str; 11] = [
    "assert",
    "assert_eq",
    "assert_ne",
    "assert_matches",
    "debug_assert",
    "debug_assert_eq",
    "debug_assert_ne",
    "debug_assert_matches",
    "prop_assert",
    "prop_assert_eq",
    "prop_assert_ne",
];

/// The crates that bring them.
const LIBRARIES: [&str; 7] = [
    "std",
    "core",
    "alloc",
    "proptest",
    "pretty_assertions",
    "similar_asserts",
    "assert_matches",
];

/// The macros of a file that have the name of an assertion.
#[derive(Debug, Clone, Default)]
pub(super) struct Own {
    /// The ones that it makes.
    pub(super) made: Names,
    /// The ones that it takes in from elsewhere.
    taken: Names,
}

impl Own {
    pub(super) fn of(file: &syn::File) -> Self {
        let mut own = Self::default();
        made(file.to_token_stream(), &mut own.made);
        own.visit_file(file);
        own
    }

    /// Whether the macro that `path` names is an assertion of the language.
    pub(super) fn asserts(&self, path: &syn::Path) -> bool {
        let parts = parts(path);
        match parts.as_slice() {
            [name] => is_assertion(name) && !self.made.contains(name) && !self.taken.contains(name),
            [from, .., name] => is_assertion(name) && LIBRARIES.contains(&from.as_str()),
            [] => false,
        }
    }

    fn takes(&mut self, tree: &syn::UseTree) {
        match tree {
            syn::UseTree::Path(path) => self.takes(&path.tree),
            syn::UseTree::Group(all) => all.items.iter().for_each(|one| self.takes(one)),
            syn::UseTree::Name(own) => self.take(&own.ident),
            syn::UseTree::Rename(own) => self.take(&own.rename),
            syn::UseTree::Glob(_) => {}
        }
    }

    fn take(&mut self, name: &syn::Ident) {
        let name = name.to_string();
        self.taken.extend(is_assertion(&name).then_some(name));
    }
}

impl<'ast> Visit<'ast> for Own {
    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        match &item.tree {
            syn::UseTree::Path(from) if LIBRARIES.iter().any(|own| from.ident == own) => {}
            tree => self.takes(tree),
        }
    }
}

pub(super) fn is_assertion(name: &str) -> bool {
    ASSERTIONS.contains(&name)
}

/// Every `macro_rules! assert…`, also where another macro writes it.
fn made(tokens: TokenStream, found: &mut Names) {
    let all: Vec<_> = tokens.into_iter().collect();
    for at in all.windows(3) {
        if let [TokenTree::Ident(word), TokenTree::Punct(_), TokenTree::Ident(name)] = at {
            let name = name.to_string();
            let makes = word == "macro_rules" && is_assertion(&name);
            found.extend(makes.then_some(name));
        }
    }
    for token in all {
        if let TokenTree::Group(inner) = token {
            made(inner.stream(), found);
        }
    }
}
