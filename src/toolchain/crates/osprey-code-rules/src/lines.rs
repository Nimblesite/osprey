//! [CI-CODE-RULES] Which lines are code, and which of it is for tests only.

use syn::punctuated::Punctuated;
use syn::{Attribute, Token};

/// Code lines among `lines`: not blank and not only a `//` comment.
pub fn code_lines<'a>(lines: impl Iterator<Item = &'a str>) -> u64 {
    let counted = lines.filter(|line| {
        let trimmed = line.trim();
        !trimmed.is_empty() && !trimmed.starts_with("//")
    });
    u64::try_from(counted.count()).unwrap_or(u64::MAX)
}

/// Whether `attrs` mark test-only code: `#[test]`, or a `cfg` that holds only
/// under `test` (`test`, or `all(..)` with such a member).
#[must_use]
pub fn is_test(attrs: &[Attribute]) -> bool {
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
