//! [CI-CODE-RULES] Rust: every function with its length, its searches in text, and every test with its steps.

use super::flow::{self, Step};
use super::{probes, rust_flow, Body, Rule, Source};
use crate::report::code_lines;
use crate::rust_source::is_test;
use quote::ToTokens;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, Block, Signature};

/// What `source`, the file at `path`, holds.
pub(super) fn read(path: &str, source: &str) -> Result<Source, String> {
    let file = syn::parse_file(source).map_err(|e| format!("{e}"))?;
    let mut reader = Reader {
        lines: source.lines().collect(),
        constants: probes::constants(&file),
        names: Vec::new(),
        testing: is_test_file(path) || is_test(&file.attrs),
        supports: path
            .split(['/', '_', '.'])
            .any(|part| part.starts_with("test") || part == "support"),
        skipped: skipped(&file.attrs),
        out: Source::default(),
    };
    reader.visit_file(&file);
    Ok(reader.out)
}

fn is_test_file(path: &str) -> bool {
    path.split('/')
        .any(|part| matches!(part, "tests" | "benches"))
        || path.trim_end_matches(".rs").ends_with("tests")
        || path.trim_end_matches(".rs").ends_with("_test")
        || path.ends_with("testkit.rs")
}

/// Whether the attributes keep a test from running: `#[ignore]`, or a `cfg` that no CI run turns on.
fn skipped(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let text = attr.meta.to_token_stream().to_string();
        let words: Vec<&str> = text
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .filter(|w| !w.is_empty())
            .collect();
        let conditional = matches!(words.first(), Some(&"cfg" | &"cfg_attr"));
        matches!(words.first(), Some(&"ignore"))
            || (conditional
                && words
                    .iter()
                    .any(|w| matches!(*w, "ignore" | "feature" | "false")))
            || matches!(words.as_slice(), ["cfg", "any"])
    })
}

fn runs_as_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let named = |name: &str| attr.path().segments.last().is_some_and(|s| s.ident == name);
        named("test")
            || (named("cfg_attr") && attr.meta.to_token_stream().to_string().contains(", test"))
    })
}

struct Reader<'s> {
    lines: Vec<&'s str>,
    constants: probes::Constants,
    names: Vec<String>,
    testing: bool,
    /// Whether the file may hold helpers of tests, by its name: a parent decides whether it is compiled for them only.
    supports: bool,
    skipped: bool,
    out: Source,
}

impl Reader<'_> {
    /// Visits what stands inside `name`, with the attributes of what holds it.
    fn inside(&mut self, name: String, attrs: &[Attribute], visit: impl FnOnce(&mut Self)) {
        let outer = (self.testing, self.skipped);
        self.testing |= is_test(attrs);
        self.skipped |= skipped(attrs);
        self.names.push(name);
        visit(self);
        drop(self.names.pop());
        (self.testing, self.skipped) = outer;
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
        let steps = rust_flow::steps(body);
        let testing = self.testing || is_test(attrs);
        if runs_as_test(attrs) {
            self.out
                .note(Rule::HollowAssertion, &name, flow::hollow(&steps));
            return self.test(attrs, name, steps);
        }
        if !testing {
            self.out
                .probes(&name, probes::in_rust(body, &self.constants));
        }
        if testing || self.supports {
            self.out.helper(&own, steps);
        }
    }

    fn test(&mut self, attrs: &[Attribute], name: String, mut steps: Vec<Step>) {
        if attrs
            .iter()
            .any(|attr| attr.path().is_ident("should_panic"))
        {
            steps.insert(0, Step::Throw);
        }
        if self.skipped || skipped(attrs) {
            self.out.note(Rule::SkippedTest, &name, 1);
        }
        self.out.test(name, steps);
    }

    fn length(&self, sig: &Signature, body: &Block) -> u64 {
        let first = sig.span().start().line.saturating_sub(1);
        let last = body.brace_token.span.close().end().line;
        code_lines(
            self.lines
                .get(first..last)
                .unwrap_or_default()
                .iter()
                .copied(),
        )
    }
}

impl<'ast> Visit<'ast> for Reader<'_> {
    fn visit_item_mod(&mut self, item: &'ast syn::ItemMod) {
        self.inside(item.ident.to_string(), &item.attrs, |reader| {
            visit::visit_item_mod(reader, item);
        });
    }

    fn visit_item_impl(&mut self, item: &'ast syn::ItemImpl) {
        let name = item.self_ty.to_token_stream().to_string().replace(' ', "");
        self.inside(name, &item.attrs, |reader| {
            visit::visit_item_impl(reader, item);
        });
    }

    fn visit_item_trait(&mut self, item: &'ast syn::ItemTrait) {
        self.inside(item.ident.to_string(), &item.attrs, |reader| {
            visit::visit_item_trait(reader, item);
        });
    }

    fn visit_item_fn(&mut self, item: &'ast syn::ItemFn) {
        self.function(&item.attrs, &item.sig, &item.block);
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

    fn visit_item_macro(&mut self, item: &'ast syn::ItemMacro) {
        let text = item.mac.tokens.to_string();
        if let Some(name) = &item.ident
            && text
                .split(|c: char| !c.is_alphanumeric() && c != '_')
                .any(|w| w == "panic" || w.starts_with("assert"))
        {
            let name = rust_flow::macro_name(&name.to_string());
            self.out.helpers.push(Body {
                name,
                steps: vec![Step::Assert(true)],
            });
        }
    }
}
