//! [PROOF-COVERAGE-USELESS] Breaks that make a definition useless: it always gives one answer, or hands a parameter back. A theorem
//! that only limits the answer is true of those: `0` is inside every buffer, and `n` is no less than `n`.

use super::records;
use std::collections::BTreeSet;

/// An answer that a useless definition always gives, and what it is called.
pub(super) type Constant = (&'static str, &'static str);

/// How the break is called of a function that answers nothing, and now does nothing either.
pub(crate) const NOTHING: &str = "does-nothing";

/// How a break is called that always gives one answer.
pub(crate) fn always(value: &str) -> String {
    format!("always-{value}")
}

/// How a break is called that hands `parameter` back.
pub(crate) fn same_as(parameter: &str) -> String {
    format!("same-as-{parameter}")
}

/// How a break is called that reads `value` wherever the definition reads `parameter`.
pub(crate) fn ignores(parameter: &str, value: &str) -> String {
    format!("ignores-{parameter}-{value}")
}

/// Whether the break called `name` makes a definition useless, or has it ignore something that it is given.
pub(crate) fn is_useless(name: &str) -> bool {
    ["always-", "same-as-", "ignores-", NOTHING]
        .iter()
        .any(|one| name.starts_with(one))
}

/// Two ways to make several definitions useless at once, each in the first of these ways that it has: one in which nothing ever
/// happens, and one in which everything is allowed.
const AT_ONCE: [(&str, &[&str]); 2] = [
    (
        "idle",
        &[
            "always-false",
            "same-as-",
            "always-0",
            "always-empty",
            "always-none",
            NOTHING,
        ],
    ),
    (
        "busy",
        &[
            "always-true",
            "same-as-",
            "always-2147483647",
            "always-0",
            "always-empty",
            "always-none",
            NOTHING,
        ],
    ),
];

/// How often every definition hands back another one of its parameters than its neighbours do.
const TURNS: usize = 4;

/// [PROOF-COVERAGE-TOGETHER] The breaks of several definitions at once. `leave (enter n) = n` is false when one of the two hands
/// its argument back, and true when both do. `ways` has the names of the breaks of each definition; the answer has, for each break
/// of them all, its name and which break of which definition it takes. The others stay as they ship.
pub(crate) fn together(ways: &[Vec<&str>]) -> Vec<(String, Vec<(usize, usize)>)> {
    let picked = |matches: &dyn Fn(&str) -> bool| -> Vec<(usize, usize)> {
        let of_one =
            |(at, names): (usize, &Vec<&str>)| Some((at, names.iter().position(|n| matches(n))?));
        ways.iter().enumerate().filter_map(of_one).collect()
    };
    let constants: BTreeSet<&str> = ways
        .iter()
        .flatten()
        .copied()
        .filter(|n| n.starts_with("always-"))
        .collect();
    let alike = constants
        .into_iter()
        .map(|name| (name.to_owned(), picked(&|n| n == name)));
    let mixed = AT_ONCE.iter().map(|(name, wanted)| {
        let mut its: Vec<(usize, usize)> = Vec::new();
        for one in *wanted {
            let more = picked(&|n| n.starts_with(one));
            its.extend(
                more.into_iter()
                    .filter(|(at, _)| !ways_taken(&its, *at))
                    .collect::<Vec<_>>(),
            );
        }
        its.sort_unstable();
        ((*name).to_owned(), its)
    });
    let handed = |shift: usize| -> Vec<(usize, usize)> {
        let of_one = |(at, names): (usize, &Vec<&str>)| {
            let same = names
                .iter()
                .enumerate()
                .filter(|(_, n)| n.starts_with("same-as-"));
            let same: Vec<usize> = same.map(|(way, _)| way).collect();
            let turn = at.saturating_add(shift).checked_rem(same.len())?;
            Some((at, *same.get(turn)?))
        };
        ways.iter().enumerate().filter_map(of_one).collect()
    };
    let handed = (0..TURNS).map(|shift| (format!("handed-{shift}"), handed(shift)));
    let mut seen = BTreeSet::new();
    let all = alike.chain(mixed).chain(handed);
    all.filter(|(_, its)| its.len() > 1 && seen.insert(its.clone()))
        .collect()
}

fn ways_taken(its: &[(usize, usize)], at: usize) -> bool {
    its.iter().any(|(one, _)| *one == at)
}

/// `body` with one of the numbers and flags of `parameters` always the same, whatever the caller gives, for each one that it
/// reads. The `;` ends the number: a body may start with a minus sign. A definition that calls itself gets none, because Lean could no longer show that it ends.
pub(super) fn ignoring(name: &str, parameters: &str, body: &str) -> Vec<(String, String)> {
    if reads(body, name) {
        return Vec::new();
    }
    let given = parameter_names(parameters);
    let read = given.iter().filter(|(one, _)| reads(body, one));
    read.flat_map(|(one, kind)| {
        constants(kind).iter().map(move |(called, value)| {
            let text = format!("let {one} : {kind} := {value};\n  {}", body.trim());
            (ignores(one, called), text)
        })
    })
    .collect()
}

/// A number that is inside most limits and hardly ever right: the end of a 32-bit integer.
const MOST: Constant = ("2147483647", "2147483647");

/// The answers of type `kind` that a useless definition always gives.
fn constants(kind: &str) -> &'static [Constant] {
    match kind {
        "Bool" => &[("true", "true"), ("false", "false")],
        "Float" => &[("0", "0.0")],
        "String" => &[("empty", "\"\"")],
        "UInt32" => &[("0", "0")],
        _ if super::is_number(kind) => &[("0", "0"), MOST],
        _ if kind.starts_with("List ") => &[("empty", "[]")],
        _ if kind.starts_with("Option ") => &[("none", "none")],
        _ => &[],
    }
}

/// What a definition without parameters is as nothing: zero, no, or empty. Nothing where that is what ships.
pub(super) fn nothing(answer: &str, body: &str) -> Option<(String, String)> {
    let (called, value) = constants(answer)
        .iter()
        .find(|(name, _)| ["0", "false", "empty", "none"].contains(name))?;
    (body.trim() != *value).then(|| (always(called), (*value).to_owned()))
}

/// The useless answers of a definition with these parameters, and what each break is called. An answer of several parts is
/// broken in one part at a time.
pub(super) fn answers(
    parameters: &str,
    answer: &str,
    body: &str,
    records: &[records::Record],
) -> Vec<(String, String)> {
    let given = parameter_names(parameters);
    let handed_back = given
        .iter()
        .filter(|(name, kind)| *kind == answer && answer != super::CELLS && body.trim() != *name);
    let handed_back = handed_back.map(|(name, _)| (same_as(name), (*name).to_owned()));
    if let Some(record) = records.iter().find(|record| record.name == answer) {
        let fixed = record.useless(&given, body, constants);
        return fixed.into_iter().chain(handed_back).collect();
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
    of_part
        .chain(always_at_fault(&types))
        .chain(handed_back)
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

/// Whether `body` answers the same for whatever its `parameters` are.
pub(super) fn is_constant(parameters: &str, body: &str) -> bool {
    !reads_any(body, &parameter_names(parameters))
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
