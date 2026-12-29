//! [CI-CODE-RULES] Rust: every function with its length, its searches in text, and every test with its steps.

use crate::flow::{self, Step};
use crate::lines::{code_lines, is_test};
use crate::rust_cfg::skipped;
use crate::{
    limits, probes, rust_flow, rust_macros, rust_names, rust_own, rust_sizes, rust_term, Module,
    Rule, Source,
};
use proc_macro2::{TokenStream, TokenTree};
use quote::ToTokens;
use std::collections::BTreeMap;
use std::rc::Rc;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Block, Signature};

/// What `source`, the file at `path`, holds.
pub(super) fn read(path: &str, source: &str) -> Result<Source, String> {
    let file = syn::parse_file(source).map_err(|e| format!("{e}"))?;
    let mut reader = Reader::of(path, source, &file);
    reader.visit_file(&file);
    reader.macros();
    for name in &reader.own.made {
        reader.out.note(Rule::HollowAssertion, name, 1);
    }
    reader.out.constants = reader.constants;
    Ok(reader.out)
}

fn is_test_file(path: &str) -> bool {
    path.split('/')
        .any(|part| matches!(part, "tests" | "benches"))
        || path.trim_end_matches(".rs").ends_with("tests")
        || path.trim_end_matches(".rs").ends_with("_test")
        || path.ends_with("testkit.rs")
}

fn runs_as_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let named = |name: &str| attr.path().segments.last().is_some_and(|s| s.ident == name);
        named("test")
            || (named("cfg_attr") && attr.meta.to_token_stream().to_string().contains(", test"))
    })
}

/// Whether the code around is compiled for tests only, and whether it is left out.
#[derive(Clone, Copy)]
struct Place {
    testing: bool,
    skipped: bool,
}

struct Reader<'s> {
    lines: Vec<&'s str>,
    constants: probes::Constants,
    sizes: rust_sizes::Sizes,
    own: Rc<rust_own::Own>,
    names: Vec<String>,
    /// The rules of the macros that tests may ask through, by their names.
    macros: BTreeMap<String, Vec<TokenStream>>,
    place: Place,
    /// Whether the file may hold helpers of tests, by its name: a parent decides whether it is compiled for them only.
    supports: bool,
    /// Whether the functions belong to a type.
    of_type: bool,
    out: Source,
}

impl<'s> Reader<'s> {
    fn of(path: &str, source: &'s str, file: &syn::File) -> Self {
        Self {
            lines: source.lines().collect(),
            constants: probes::constants(file),
            sizes: rust_sizes::of_constants(file),
            own: Rc::new(rust_own::Own::of(file)),
            names: Vec::new(),
            macros: BTreeMap::new(),
            place: Place {
                testing: is_test_file(path) || is_test(&file.attrs),
                skipped: skipped(&file.attrs),
            },
            supports: path
                .split(['/', '_', '.'])
                .any(|part| part.starts_with("test") || part == "support"),
            of_type: false,
            out: Source::default(),
        }
    }

    /// Visits what stands inside `name`, with the attributes of what holds it.
    fn inside(&mut self, name: String, attrs: &[Attribute], visit: impl FnOnce(&mut Self)) {
        let outer = self.place;
        self.place.testing |= is_test(attrs);
        self.place.skipped |= skipped(attrs);
        self.names.push(name);
        visit(self);
        drop(self.names.pop());
        self.place = outer;
    }

    /// `module::Type::own`.
    fn full_name(&self, own: &str) -> String {
        let names = self.names.iter().map(String::as_str);
        names.chain([own]).collect::<Vec<_>>().join("::")
    }

    fn function(&mut self, attrs: &[Attribute], sig: &Signature, body: &Block) {
        let own = sig.ident.to_string();
        let name = self.full_name(&own);
        self.out.measure(&name, self.length(sig, body));
        let steps = rust_flow::steps(sig, body, &self.sizes, &self.own);
        let testing = self.place.testing || is_test(attrs);
        if runs_as_test(attrs) {
            return self.test(attrs, name, steps);
        }
        if !testing {
            self.ship(sig, body, &steps);
            self.search(&name, body);
        }
        if testing || self.supports {
            self.help(sig, own, steps);
        }
    }

    /// Reads the macros. One name that a file gives twice may mean either.
    fn macros(&mut self) {
        for (name, all) in std::mem::take(&mut self.macros) {
            let read = match all.as_slice() {
                [only] => rust_macros::function(&name, only),
                _ => None,
            };
            let known = all.iter().cloned().collect();
            let known = rust_macros::written(&known, read.is_some());
            let _old = self.out.macros.insert(name.clone(), known);
            if let Some(own) = read {
                let steps = rust_flow::steps(&own.sig, &own.block, &self.sizes, &self.own);
                let params = own.sig.inputs.iter().filter_map(parameter).collect();
                self.out
                    .helper(&rust_names::macro_name(&name), params, steps);
            }
        }
    }

    /// Notes what a macro is given that may write tests.
    fn rows(&mut self, call: &syn::Macro) {
        let name = call.path.segments.last().map(|own| own.ident.to_string());
        let rows = self.out.rows.entry(name.unwrap_or_default()).or_default();
        rows.extend(rust_macros::rows(&call.tokens));
    }

    fn help(&mut self, sig: &Signature, own: String, steps: Vec<Step>) {
        let params = sig.inputs.iter().filter_map(parameter).collect();
        let inner = self.names.last().map(|module| format!("{module}::{own}"));
        self.out.scopes.inner.extend(inner);
        self.out.helper(&self.known_as(own), params, steps);
    }

    fn ship(&mut self, sig: &Signature, body: &Block, steps: &[Step]) {
        let (inputs, output) = (&sig.inputs, &sig.output);
        let head = quote::quote!(#inputs #output).to_string();
        let own = body.to_token_stream().to_string();
        self.out.ship(&sig.ident.to_string(), (&head, &own), steps);
    }

    fn search(&mut self, name: &str, body: &Block) {
        let found = probes::in_rust(body, &self.constants);
        self.out.probes(name, found.asked);
        let elsewhere = found.elsewhere.into_iter();
        self.out
            .borrowed
            .extend(elsewhere.map(|constant| (name.to_owned(), constant)));
    }

    /// The name that a call of the function goes by: a method's starts with a dot.
    fn known_as(&self, own: String) -> String {
        if self.of_type {
            rust_names::method_name(&own)
        } else {
            own
        }
    }

    fn test(&mut self, attrs: &[Attribute], name: String, mut steps: Vec<Step>) {
        self.out
            .note(Rule::HollowAssertion, &name, flow::hollow(&steps));
        if let Some(how) = panics(attrs) {
            if steps.contains(&Step::Throw) {
                steps.clear();
            } else {
                steps.insert(0, Step::Throw);
            }
            steps.insert(0, Step::Panics(how));
        }
        if self.place.skipped || skipped(attrs) {
            self.out.note(Rule::SkippedTest, &name, 1);
        }
        self.out.test(name, steps);
    }

    fn length(&self, sig: &Signature, body: &Block) -> u64 {
        self.lines_of(
            sig.span().start().line,
            body.brace_token.span.close().end().line,
        )
    }

    /// The lines of code from `first` to `last`.
    fn lines_of(&self, first: usize, last: usize) -> u64 {
        let own = self.lines.get(first.saturating_sub(1)..last);
        code_lines(own.unwrap_or_default().iter().copied())
    }

    /// A closure outside every function is one by itself.
    fn value(&mut self, name: &syn::Ident, value: &syn::Expr) {
        if let syn::Expr::Closure(own) = value {
            let (first, last) = (own.span().start().line, own.span().end().line);
            self.out
                .measure(&name.to_string(), self.lines_of(first, last));
        }
        let number = limits::number(&value.to_token_stream().to_string());
        self.out
            .numbers
            .extend(number.map(|number| (name.to_string(), number)));
    }

    /// Notes what the names stand for that `tree` takes in from the module `from`.
    fn takes(&mut self, from: &str, tree: &syn::UseTree) {
        let mut take = |new: &syn::Ident, old: &syn::Ident| {
            drop(
                self.out
                    .aliases
                    .insert(new.to_string(), format!("{from}::{old}")),
            );
        };
        match tree {
            syn::UseTree::Path(path) => self.takes(&path.ident.to_string(), &path.tree),
            syn::UseTree::Name(own) => take(&own.ident, &own.ident),
            syn::UseTree::Rename(own) => take(&own.rename, &own.ident),
            syn::UseTree::Group(all) => all.items.iter().for_each(|one| self.takes(from, one)),
            syn::UseTree::Glob(_) => drop(self.out.scopes.whole.replace(from.to_owned())),
        }
    }

    /// Every `fn name(…) { … }` that a macro writes.
    fn written(&mut self, tokens: TokenStream) {
        use TokenTree::{Group, Ident};
        let all: Vec<_> = tokens.into_iter().collect();
        for (at, token) in all.iter().enumerate() {
            let rest = all.get(at..).unwrap_or_default();
            match (token, rest.get(1), last_line(rest)) {
                (Ident(word), Some(Ident(name)), Some(last)) if word == "fn" => {
                    let first = word.span().start().line;
                    self.out
                        .measure(&name.to_string(), self.lines_of(first, last));
                }
                (Group(inner), ..) => self.written(inner.stream()),
                _ => {}
            }
        }
    }
}

/// What the attributes say about how a test panics, where that is what passes.
fn panics(attrs: &[Attribute]) -> Option<String> {
    let mut said = attrs.iter().map(|attr| attr.meta.to_token_stream());
    said.find_map(panicking)
}

/// What follows `should_panic`, wherever it stands: also in `cfg_attr(unix, should_panic)`.
fn panicking(tokens: TokenStream) -> Option<String> {
    let mut tokens = tokens.into_iter();
    while let Some(token) = tokens.next() {
        match token {
            TokenTree::Ident(name) if name == "should_panic" => {
                return Some(tokens.collect::<TokenStream>().to_string());
            }
            TokenTree::Group(inner) => {
                if let Some(said) = panicking(inner.stream()) {
                    return Some(said);
                }
            }
            _ => {}
        }
    }
    None
}

/// The name of a parameter, empty where it has none, or nothing for `self`.
fn parameter(input: &syn::FnArg) -> Option<String> {
    match input {
        syn::FnArg::Receiver(_) => None,
        syn::FnArg::Typed(own) => Some(rust_term::plain_name(&own.pat).unwrap_or_default()),
    }
}

/// The line that closes the next block in braces.
fn last_line(tokens: &[TokenTree]) -> Option<usize> {
    tokens.iter().find_map(|token| match token {
        TokenTree::Group(body) if body.delimiter() == proc_macro2::Delimiter::Brace => {
            Some(body.span_close().end().line)
        }
        _ => None,
    })
}

impl<'ast> Visit<'ast> for Reader<'_> {
    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        if item.content.is_none() && !skipped(&item.attrs) && !self.place.skipped {
            let module = Module::of(item, &self.names);
            let file = module.stem().map(|file| format!("::{file}"));
            let known = file.map(|file| (item.ident.to_string(), file));
            self.out.aliases.extend(known);
            self.out.modules.push(module);
        }
        self.inside(item.ident.to_string(), &item.attrs, |reader| {
            visit::visit_item_mod(reader, item);
        });
    }

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        let name = item.self_ty.to_token_stream().to_string().replace(' ', "");
        let outer = std::mem::replace(&mut self.of_type, true);
        self.inside(name, &item.attrs, |reader| {
            visit::visit_item_impl(reader, item);
        });
        self.of_type = outer;
    }

    fn visit_item_trait(&mut self, item: &'ast syn::ItemTrait) {
        let outer = std::mem::replace(&mut self.of_type, true);
        self.inside(item.ident.to_string(), &item.attrs, |reader| {
            visit::visit_item_trait(reader, item);
        });
        self.of_type = outer;
    }

    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        let outer = std::mem::replace(&mut self.of_type, false);
        self.function(&item.attrs, &item.sig, &item.block);
        self.of_type = outer;
        self.inside(item.sig.ident.to_string(), &item.attrs, |reader| {
            visit::visit_item_fn(reader, item);
        });
    }

    fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
        self.function(&item.attrs, &item.sig, &item.block);
        self.inside(item.sig.ident.to_string(), &item.attrs, |reader| {
            visit::visit_impl_item_fn(reader, item);
        });
    }

    fn visit_trait_item_fn(&mut self, item: &'ast syn::TraitItemFn) {
        if let Some(body) = &item.default {
            self.function(&item.attrs, &item.sig, body);
        }
    }

    fn visit_item_use(&mut self, item: &'ast syn::ItemUse) {
        self.takes("", &item.tree);
    }

    fn visit_item_const(&mut self, item: &'ast syn::ItemConst) {
        self.value(&item.ident, &item.expr);
    }

    fn visit_item_static(&mut self, item: &'ast syn::ItemStatic) {
        self.value(&item.ident, &item.expr);
    }

    fn visit_item_macro(&mut self, item: &'ast syn::ItemMacro) {
        self.written(item.mac.tokens.clone());
        if item.mac.path.is_ident("include") {
            self.out.modules.extend(Module::included(&item.mac));
        }
        let tokens = &item.mac.tokens;
        let for_tests = self.place.testing || self.supports;
        let Some(name) = item.ident.as_ref().map(ToString::to_string) else {
            if for_tests {
                self.rows(&item.mac);
            }
            return;
        };
        let asks = for_tests || rust_macros::may_fail(tokens);
        if asks && !rust_own::is_assertion(&name) && !skipped(&item.attrs) {
            self.macros.entry(name).or_default().push(tokens.clone());
        }
    }
}
