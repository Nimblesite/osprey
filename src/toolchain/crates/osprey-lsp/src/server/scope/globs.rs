//! The globs of `osprey.diagnostics.exclude` [LSP-DIAGNOSTICS-EXCLUDE]: `**`
//! spans folders, `*` and `?` stay within one.

use std::path::Path;

pub(super) fn segments(path: &Path) -> Vec<String> {
    path.components()
        .filter_map(|part| match part {
            std::path::Component::Normal(name) => name.to_str().map(String::from),
            _ => None,
        })
        .collect()
}

pub(super) fn glob_match(glob: &[&str], path: &[String]) -> bool {
    match glob.split_first() {
        None => path.is_empty(),
        Some((&"**", rest)) => (0..=path.len())
            .filter_map(|skip| path.get(skip..))
            .any(|tail| glob_match(rest, tail)),
        Some((part, rest)) => path.split_first().is_some_and(|(name, tail)| {
            wildcard(part.as_bytes(), name.as_bytes()) && glob_match(rest, tail)
        }),
    }
}

fn wildcard(pattern: &[u8], name: &[u8]) -> bool {
    match (pattern.split_first(), name.split_first()) {
        (None, _) => name.is_empty(),
        (Some((b'*', rest)), _) => (0..=name.len())
            .filter_map(|skip| name.get(skip..))
            .any(|tail| wildcard(rest, tail)),
        (Some((b'?', rest)), Some((_, tail))) => wildcard(rest, tail),
        (Some((expected, rest)), Some((actual, tail))) => {
            expected == actual && wildcard(rest, tail)
        }
        (Some(_), None) => false,
    }
}
