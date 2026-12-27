//! [PROOF-COVERAGE-RUST] Function definitions in Rust source: free functions,
//! impl and trait methods with bodies, in nested modules too. Test code
//! (`#[cfg(test)]`, `#[test]`) is not product code and is not counted; nested
//! functions and closures count as part of the function that holds them. What
//! stands outside every function, such as types and constants, is counted too.

use crate::report::code_lines;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::visit::{self, Visit};
use syn::{Attribute, ImplItem, Item, Token, TraitItem};

/// One Rust function definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    /// The path within its file: `Type::method` or `module::function`.
    pub name: String,
    /// Code lines from its signature to its closing brace.
    pub lines: u64,
}

/// A `mod name;` declaration whose body lives in another file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleFile {
    /// The inline modules around it, then its own name.
    pub nesting: Vec<String>,
    /// Its `#[path = "..."]`, when it has one.
    pub path: Option<String>,
}

/// What one file holds: its functions and its out-of-line child modules.
#[derive(Debug, Default)]
pub struct Parsed {
    /// Every function the file defines.
    pub functions: Vec<Definition>,
    /// Every non-test `mod name;` it declares.
    pub modules: Vec<ModuleFile>,
    /// Its code lines outside every function and outside its tests.
    pub outside: u64,
}

/// Every function and child module file `source` declares.
///
/// # Errors
/// When the source is not valid Rust.
pub fn parse(source: &str) -> Result<Parsed, String> {
    let file = syn::parse_file(source).map_err(|e| e.to_string())?;
    let mut parsed = Parsed::default();
    if !is_test(&file.attrs) {
        let lines: Vec<&str> = source.lines().collect();
        items(&file.items, &[], &lines, &mut parsed);
        let mut tests = Tests::default();
        tests.visit_file(&file);
        let product = lines.iter().enumerate().filter(|(at, _)| !tests.hold(*at));
        let inside = parsed.functions.iter().map(|f| f.lines).sum();
        parsed.outside = code_lines(product.map(|(_, line)| *line)).saturating_sub(inside);
    }
    Ok(parsed)
}

/// Every constant of `source` that holds LLVM IR in a field `ir`, and how many
/// lines of IR it holds.
///
/// # Errors
/// When the source is not valid Rust.
pub fn constants(source: &str) -> Result<Vec<(String, u64)>, String> {
    let file = syn::parse_file(source).map_err(|e| e.to_string())?;
    let held = file.items.iter().filter_map(|item| match item {
        Item::Const(one) => {
            let mut ir = Ir::default();
            ir.visit_expr(&one.expr);
            Some((one.ident.to_string(), ir.0))
        }
        _ => None,
    });
    Ok(held.collect())
}

/// Counts the lines of the string in every field `ir`.
#[derive(Default)]
struct Ir(u64);

impl<'ast> Visit<'ast> for Ir {
    fn visit_field_value(&mut self, field: &'ast syn::FieldValue) {
        if let (syn::Member::Named(name), syn::Expr::Lit(value)) = (&field.member, &field.expr) {
            if let (true, syn::Lit::Str(text)) = (name == "ir", &value.lit) {
                self.0 = self.0.saturating_add(code_lines(text.value().lines()));
            }
        }
        visit::visit_field_value(self, field);
    }
}

/// The lines of a file that are its tests, each item as `first..end`.
#[derive(Default)]
struct Tests(Vec<std::ops::Range<usize>>);

impl Tests {
    fn hold(&self, line: usize) -> bool {
        self.0.iter().any(|item| item.contains(&line))
    }

    fn note(&mut self, attrs: &[Attribute], item: proc_macro2::Span) {
        if is_test(attrs) {
            self.0
                .push(item.start().line.saturating_sub(1)..item.end().line);
        }
    }
}

impl<'ast> Visit<'ast> for Tests {
    fn visit_item(&mut self, item: &'ast Item) {
        self.note(attributes(item), item.span());
        visit::visit_item(self, item);
    }

    fn visit_impl_item_fn(&mut self, item: &'ast syn::ImplItemFn) {
        self.note(&item.attrs, item.span());
    }

    fn visit_item_fn(&mut self, _whole: &'ast syn::ItemFn) {}
}

fn attributes(item: &Item) -> &[Attribute] {
    match item {
        Item::Const(i) => &i.attrs,
        Item::Enum(i) => &i.attrs,
        Item::ExternCrate(i) => &i.attrs,
        Item::Fn(i) => &i.attrs,
        Item::ForeignMod(i) => &i.attrs,
        Item::Impl(i) => &i.attrs,
        Item::Macro(i) => &i.attrs,
        Item::Mod(i) => &i.attrs,
        Item::Static(i) => &i.attrs,
        Item::Struct(i) => &i.attrs,
        Item::Trait(i) => &i.attrs,
        Item::Type(i) => &i.attrs,
        Item::Use(i) => &i.attrs,
        _ => &[],
    }
}

fn items(list: &[Item], nesting: &[String], lines: &[&str], parsed: &mut Parsed) {
    let prefix: String = nesting.iter().flat_map(|m| [m.as_str(), "::"]).collect();
    for item in list {
        match item {
            Item::Fn(f) if !is_test(&f.attrs) => parsed
                .functions
                .push(measure(&prefix, &f.sig, &f.block, lines)),
            Item::Mod(m) if !is_test(&m.attrs) => module(m, nesting, lines, parsed),
            Item::Impl(i) if !is_test(&i.attrs) => {
                impl_items(i, &prefix, lines, &mut parsed.functions);
            }
            Item::Trait(t) if !is_test(&t.attrs) => {
                trait_items(t, &prefix, lines, &mut parsed.functions);
            }
            _ => {}
        }
    }
}

fn module(m: &syn::ItemMod, nesting: &[String], lines: &[&str], parsed: &mut Parsed) {
    let mut inner = nesting.to_vec();
    inner.push(m.ident.to_string());
    match &m.content {
        Some((_, list)) => items(list, &inner, lines, parsed),
        None => parsed.modules.push(ModuleFile {
            nesting: inner,
            path: path_attribute(&m.attrs),
        }),
    }
}

fn path_attribute(attrs: &[Attribute]) -> Option<String> {
    attrs
        .iter()
        .find(|a| a.path().is_ident("path"))
        .and_then(|a| match &a.meta {
            syn::Meta::NameValue(syn::MetaNameValue {
                value: syn::Expr::Lit(lit),
                ..
            }) => match &lit.lit {
                syn::Lit::Str(s) => Some(s.value()),
                _ => None,
            },
            _ => None,
        })
}

fn impl_items(block: &syn::ItemImpl, prefix: &str, lines: &[&str], found: &mut Vec<Definition>) {
    let owner = format!("{prefix}{}::", type_name(&block.self_ty));
    for item in &block.items {
        if let ImplItem::Fn(f) = item
            && !is_test(&f.attrs)
        {
            found.push(measure(&owner, &f.sig, &f.block, lines));
        }
    }
}

fn trait_items(block: &syn::ItemTrait, prefix: &str, lines: &[&str], found: &mut Vec<Definition>) {
    let owner = format!("{prefix}{}::", block.ident);
    for item in &block.items {
        if let TraitItem::Fn(f) = item
            && let Some(body) = &f.default
            && !is_test(&f.attrs)
        {
            found.push(measure(&owner, &f.sig, body, lines));
        }
    }
}

/// The last path segment of an impl's self type, or `impl` for any other type.
fn type_name(ty: &syn::Type) -> String {
    match ty {
        syn::Type::Path(p) => p
            .path
            .segments
            .last()
            .map_or_else(|| "impl".to_owned(), |s| s.ident.to_string()),
        syn::Type::Reference(r) => type_name(&r.elem),
        _ => "impl".to_owned(),
    }
}

/// Code lines from the signature (not its attributes or docs) to the body's
/// closing brace.
fn measure(prefix: &str, sig: &syn::Signature, body: &syn::Block, lines: &[&str]) -> Definition {
    let ident = &sig.ident;
    let first = sig.span().start().line.saturating_sub(1);
    let last = body.brace_token.span.close().end().line;
    let body = lines.get(first..last).unwrap_or_default();
    Definition {
        name: format!("{prefix}{ident}"),
        lines: code_lines(body.iter().copied()),
    }
}

/// Whether `attrs` mark test-only code: `#[test]`, or a `cfg` that holds only
/// under `test` (`test`, or `all(..)` with such a member).
pub(crate) fn is_test(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| {
        let path = attr.path();
        path.is_ident("test")
            || (path.is_ident("cfg") && attr.parse_args::<syn::Meta>().is_ok_and(|m| test_only(&m)))
    })
}

fn test_only(predicate: &syn::Meta) -> bool {
    match predicate {
        syn::Meta::Path(path) => path.is_ident("test"),
        syn::Meta::List(list) if list.path.is_ident("all") => list
            .parse_args_with(Punctuated::<syn::Meta, Token![,]>::parse_terminated)
            .is_ok_and(|members| members.iter().any(test_only)),
        syn::Meta::List(_) | syn::Meta::NameValue(_) => false,
    }
}
