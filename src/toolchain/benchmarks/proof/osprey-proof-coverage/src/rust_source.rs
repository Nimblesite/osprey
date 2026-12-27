//! [PROOF-COVERAGE-RUST] Function definitions in Rust source: free functions,
//! impl and trait methods with bodies, in nested modules too. Test code
//! (`#[cfg(test)]`, `#[test]`) is not product code and is not counted; nested
//! functions and closures count as part of the function that holds them.

use crate::report::code_lines;
use syn::punctuated::Punctuated;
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
    }
    Ok(parsed)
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
    use syn::spanned::Spanned;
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
