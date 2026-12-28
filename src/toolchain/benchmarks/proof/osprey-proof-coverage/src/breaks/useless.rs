//! [PROOF-COVERAGE-USELESS] Breaks that make a definition useless: it always gives one answer, or hands a parameter back. A theorem
//! that only limits the answer is true of those: `0` is inside every buffer, and `n` is no less than `n`.

use super::records;

/// An answer that a useless definition always gives, and what it is called.
pub(super) type Constant = (&'static str, &'static str);

/// How a break is called that always gives one answer.
pub(crate) fn always(value: &str) -> String {
    format!("always-{value}")
}

/// How a break is called that hands `parameter` back.
pub(crate) fn same_as(parameter: &str) -> String {
    format!("same-as-{parameter}")
}

/// The answers of type `kind` that a useless definition always gives.
fn constants(kind: &str) -> &'static [Constant] {
    match kind {
        "Bool" => &[("true", "true"), ("false", "false")],
        "Float" => &[("0", "0.0")],
        "String" => &[("empty", "\"\"")],
        "UInt32" => &[("0", "0")],
        _ if super::is_number(kind) => &[("0", "0")],
        _ if kind.starts_with("List ") => &[("empty", "[]")],
        _ if kind.starts_with("Option ") => &[("none", "none")],
        _ => &[],
    }
}

/// The useless answers of a definition with these parameters, and what each break is called. A definition that reads none of its
/// parameters is a constant, so another constant says no more than another answer everywhere. An answer of several parts is
/// broken in one part at a time.
pub(super) fn answers(
    parameters: &str,
    answer: &str,
    body: &str,
    records: &[records::Record],
) -> Vec<(String, String)> {
    let given = parameter_names(parameters);
    if !reads_any(body, &given) {
        return Vec::new();
    }
    if let Some(record) = records.iter().find(|record| record.name == answer) {
        return record.useless(&given, body, constants);
    }
    let types: Vec<&str> = answer.split('×').map(str::trim).collect();
    let of_part = types.iter().enumerate().flat_map(|(at, kind)| {
        let place = at.saturating_add(1);
        let label = if at == 0 {
            String::new()
        } else {
            format!("-{place}")
        };
        let types = &types;
        constants(kind).iter().map(move |(name, value)| {
            (
                format!("{}{label}", always(name)),
                with_part(types, at, value),
            )
        })
    });
    let handed_back = given
        .iter()
        .filter(|(name, kind)| super::is_number(answer) && *kind == answer && body.trim() != *name);
    of_part
        .chain(always_at_fault(&types))
        .chain(handed_back.map(|(name, _)| (same_as(name), (*name).to_owned())))
        .collect()
}

/// A number and a flag that says whether it holds: `0` and one and the same flag for every input whose own answer is not `0`. An
/// adder like that calls `23456 + 7` an overflow, and still never gives a wrong number without the flag.
fn always_at_fault(types: &[&str]) -> Vec<(String, String)> {
    let [number, "Bool"] = types else {
        return Vec::new();
    };
    let flags = ["true", "false"].into_iter();
    flags
        .filter(|_| super::is_number(number))
        .map(|flag| {
            let wrong = format!("if whole.1 == 0 then whole else (0, {flag})");
            (always(&format!("0-{flag}")), wrong)
        })
        .collect()
}

/// `whole`, an answer of so many parts, with `value` for the part `broken`.
fn with_part(types: &[&str], broken: usize, value: &str) -> String {
    let last = types.len().saturating_sub(1);
    if last == 0 {
        return value.to_owned();
    }
    let part = |at: usize| match at {
        _ if at == broken => value.to_owned(),
        _ if at == last => format!("whole{}", ".2".repeat(at)),
        _ => format!("whole{}.1", ".2".repeat(at)),
    };
    let parts: Vec<String> = (0..=last).map(part).collect();
    format!("({})", parts.join(", "))
}

/// Each parameter and its type.
fn parameter_names(parameters: &str) -> Vec<(&str, &str)> {
    records::groups(parameters)
        .flat_map(|(names, kind)| {
            names
                .split_whitespace()
                .map(move |name| (name, kind.trim()))
        })
        .collect()
}

/// Whether `body` reads one of the parameters `given`.
pub(super) fn reads_any(body: &str, given: &[(&str, &str)]) -> bool {
    given.iter().any(|(name, _)| reads(body, name))
}

/// Whether `body` has the name `name` in it, as a whole word.
fn reads(body: &str, name: &str) -> bool {
    let is_part = |c: char| c.is_alphanumeric() || c == '_' || c == '\'';
    body.split(|c| !is_part(c)).any(|word| word == name)
}
