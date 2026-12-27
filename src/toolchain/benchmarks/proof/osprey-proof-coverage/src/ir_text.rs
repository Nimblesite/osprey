//! What two LLVM IR modules have to share for a theorem about one to be a
//! theorem about the other: the text of a function and of everything it
//! reaches, with the numbers of attribute groups and metadata spelled out.

use std::collections::{BTreeMap, BTreeSet};

/// How deep metadata is spelled out; loop metadata refers to itself.
const METADATA_DEPTH: u32 = 6;

/// One textual LLVM IR module.
#[derive(Debug, Clone)]
pub struct Module {
    /// `source_filename`.
    pub source: String,
    /// `target triple`.
    pub triple: String,
    /// The compiler, from `llvm.ident`.
    pub compiler: String,
    /// Every function defined and every global, by its symbol.
    symbols: BTreeMap<String, String>,
}

impl Module {
    /// Reads what clang or `llvm-extract` prints.
    #[must_use]
    pub fn parse(text: &str) -> Self {
        let numbered: BTreeMap<&str, &str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("attributes ").unwrap_or(l).split_once(" = "))
            .filter(|(name, _)| name.starts_with(['#', '!']))
            .collect();
        let ident = numbered
            .get("!llvm.ident")
            .map(|list| spelled(list, &numbered, METADATA_DEPTH));
        Self {
            source: quoted(text, "source_filename = "),
            triple: quoted(text, "target triple = "),
            compiler: ident
                .and_then(|i| i.split('"').nth(1).map(str::to_owned))
                .unwrap_or_default(),
            symbols: symbols(text)
                .into_iter()
                .map(|(name, body)| (name, spelled(&body, &numbered, METADATA_DEPTH)))
                .collect(),
        }
    }

    /// The function `name` and every definition it reaches, or nothing when the
    /// module defines no such function.
    #[must_use]
    pub fn reached_from(&self, name: &str) -> Option<BTreeMap<&str, &str>> {
        let _defined = self
            .symbols
            .get(name)
            .filter(|t| t.starts_with("define "))?;
        let mut reached = BTreeMap::new();
        let mut open = vec![name.to_owned()];
        while let Some(next) = open.pop() {
            if let Some((symbol, text)) = self.symbols.get_key_value(&next)
                && reached.insert(symbol.as_str(), text.as_str()).is_none()
            {
                open.extend(references(text));
            }
        }
        Some(reached)
    }

    /// Every symbol that `name` and what it reaches use and this module does not
    /// define, or nothing when it defines no such function. LLVM's own
    /// intrinsics are part of the language the code is written in.
    #[must_use]
    pub fn only_declared(&self, name: &str) -> Option<BTreeSet<String>> {
        let reached = self.reached_from(name)?;
        let outside = |s: &String| {
            !s.starts_with("llvm.")
                && self
                    .symbols
                    .get(s)
                    .is_none_or(|text| text.contains(" external "))
        };
        Some(
            reached
                .values()
                .flat_map(|text| references(text))
                .filter(outside)
                .collect(),
        )
    }
}

fn quoted(text: &str, key: &str) -> String {
    text.lines()
        .find_map(|l| l.strip_prefix(key))
        .map_or_else(String::new, |v| v.trim_matches('"').to_owned())
}

/// Every `define` with its body, and every global with its line.
pub(crate) fn symbols(text: &str) -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if inside {
            if let Some((_, body)) = found.last_mut() {
                body.push_str(line);
                body.push('\n');
            }
            inside = line != "}";
        } else if line.starts_with("define ") || line.starts_with('@') {
            inside = line.starts_with("define ");
            if let Some(name) = references(line).into_iter().next() {
                found.push((name, format!("{line}\n")));
            }
        }
    }
    found
}

/// The symbols `text` names, in order.
fn references(text: &str) -> Vec<String> {
    text.split('@')
        .skip(1)
        .map(|rest| {
            rest.strip_prefix('"').map_or_else(
                || word(rest).to_owned(),
                |q| q.split('"').next().unwrap_or_default().to_owned(),
            )
        })
        .collect()
}

fn word(text: &str) -> &str {
    let end =
        text.find(|c: char| !(c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '$' | '-')));
    end.and_then(|at| text.get(..at)).unwrap_or(text)
}

/// `text` with each `#7` and `!7` replaced by what it stands for. `noinline` is
/// left out: it says how the optimizer may treat a caller and nothing about what
/// the function does, and a caller that was treated differently differs itself.
fn spelled(text: &str, numbered: &BTreeMap<&str, &str>, depth: u32) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(['#', '!']) {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let digits = from
            .get(1..)
            .map_or(0, |t| t.bytes().take_while(u8::is_ascii_digit).count());
        let (name, after) = from.split_at(digits.saturating_add(1));
        match numbered.get(name).filter(|_| digits > 0) {
            Some(_) if depth == 0 => out.push_str("..."),
            Some(value) if name.starts_with('#') => out.push_str(&attributes(value)),
            Some(value) => out.push_str(&spelled(value, numbered, depth.saturating_sub(1))),
            None => out.push_str(name),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

fn attributes(group: &str) -> String {
    let words: BTreeSet<&str> = group
        .split_whitespace()
        .filter(|w| *w != "noinline")
        .collect();
    words.into_iter().collect::<Vec<_>>().join(" ")
}
