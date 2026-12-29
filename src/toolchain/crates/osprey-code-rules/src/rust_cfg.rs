//! [CI-CODE-RULES] Attributes that keep a test from running: `#[ignore]`, or a `cfg` that no CI run turns on.

use proc_macro2::{TokenStream, TokenTree};
use syn::{Attribute, Meta};

/// The systems that Osprey's CI and its users have.
const SYSTEMS: [&str; 7] = [
    "linux", "macos", "windows", "ios", "android", "freebsd", "wasi",
];

/// Whether the attributes keep what they stand on from running.
pub(super) fn skipped(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| match &attr.meta {
        Meta::Path(path) => path.is_ident("ignore"),
        Meta::NameValue(pair) => pair.path.is_ident("ignore"),
        Meta::List(list) if list.path.is_ident("cfg") => !may_hold(&list.tokens),
        Meta::List(list) if list.path.is_ident("cfg_attr") => parts(&list.tokens)
            .iter()
            .any(|part| first(part).is_some_and(|name| name == "ignore")),
        Meta::List(_) => false,
    })
}

/// The parts of a list between its commas.
fn parts(tokens: &TokenStream) -> Vec<TokenStream> {
    let mut parts = vec![TokenStream::new()];
    for token in tokens.clone() {
        if matches!(&token, TokenTree::Punct(mark) if mark.as_char() == ',') {
            parts.push(TokenStream::new());
        } else if let Some(last) = parts.last_mut() {
            last.extend([token]);
        }
    }
    parts.retain(|part| !part.is_empty());
    parts
}

fn first(tokens: &TokenStream) -> Option<String> {
    match tokens.clone().into_iter().next() {
        Some(TokenTree::Ident(name)) => Some(name.to_string()),
        _ => None,
    }
}

/// Whether some run of the tests turns this `cfg` on.
pub(super) fn may_hold(condition: &TokenStream) -> bool {
    let last = condition.clone().into_iter().last();
    let inner = match &last {
        Some(TokenTree::Group(group)) => parts(&group.stream()),
        _ => Vec::new(),
    };
    match first(condition).unwrap_or_default().as_str() {
        "false" | "feature" => false,
        "all" => inner.iter().all(may_hold),
        "any" => inner.iter().any(may_hold),
        "not" => inner
            .iter()
            .all(|part| !matches!(first(part).as_deref(), Some("test" | "true"))),
        "target_os" => {
            last.is_some_and(|name| SYSTEMS.contains(&name.to_string().trim_matches('"')))
        }
        _ => true,
    }
}
