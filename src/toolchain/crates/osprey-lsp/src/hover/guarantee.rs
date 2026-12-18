//! The hover of a guarantee line (`@bound`, `@requires`, `@ensures`): what it
//! promises in plain words and what checks it, never more than is enforced
//! ([LSP-HOVER-GUARANTEE], #604).

use crate::features::nth_line;

/// The line comment markers a guarantee line opens with.
const MARKERS: [&str; 2] = ["//", "#"];
/// The discipline that checks them.
const BOUNDED: &str = "bounded";
const UNCHECKED: &str = "This file does not select the `bounded` discipline (`// osprey: types=bounded`), so nothing checks this guarantee.";

/// The three guarantees the `bounded` discipline reads.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Contract {
    /// A function parameter's interval.
    Bound,
    /// An effect operation parameter's interval.
    Requires,
    /// An effect operation result's interval.
    Ensures,
}

impl Contract {
    const ALL: [Self; 3] = [Self::Bound, Self::Requires, Self::Ensures];

    const fn tag(self) -> &'static str {
        match self {
            Self::Bound => "@bound",
            Self::Requires => "@requires",
            Self::Ensures => "@ensures",
        }
    }

    /// What checks it in a file that selects the discipline.
    const fn checks(self) -> &'static str {
        match self {
            Self::Bound => "The `bounded` discipline checks every call to this function inside its module. Calls from other modules are not checked yet.",
            Self::Requires => "The `bounded` discipline checks every `perform` of this operation inside its module, and a handler arm may rely on it.",
            Self::Ensures => "The `bounded` discipline checks that every handler arm keeps it, so a `perform` may rely on it.",
        }
    }

    /// What a readable line promises in plain words.
    fn promise(self, (name, lo, hi): (&str, i64, i64)) -> String {
        match self {
            Self::Ensures => format!("The result must be {}.", range(lo, hi)),
            Self::Bound | Self::Requires => format!("`{name}` must be {}.", range(lo, hi)),
        }
    }

    fn unreadable(self) -> String {
        let name = if self == Self::Ensures {
            "result"
        } else {
            "<parameter>"
        };
        format!("This guarantee cannot be read. Write `{} {name} in <lo>..<hi>`, for example `// {} {} in 0..100`.", self.tag(), self.tag(), if self == Self::Ensures { "result" } else { "p" })
    }
}

/// A `@bound` line's parameter and inclusive interval, or that it cannot be read.
type Bound<'a> = Result<(&'a str, i64, i64), Unreadable>;

/// A `@bound` line whose form is not `<parameter> in <lo>..<hi>`.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Unreadable;

/// The hover of `line` when it is a guarantee line.
pub(super) fn guarantee_hover(text: &str, line: u32) -> Option<String> {
    let (contract, bound) = contract_line(nth_line(text, line)?)?;
    Some(format!(
        "**Guarantee**\n\n{}\n\n{}",
        promise(contract, bound),
        enforcement(text, contract)
    ))
}

/// The guarantees written directly above the declaration on 1-based `line`,
/// for that function's own hover, at its declaration and its calls.
pub(super) fn declared(text: &str, line: u32) -> Option<String> {
    let listed: Vec<String> = above(text, line)
        .into_iter()
        .map(|b| format!("- {}", promise(Contract::Bound, b)))
        .collect();
    (!listed.is_empty()).then(|| {
        format!(
            "**Guarantees**\n\n{}\n\n{}",
            listed.join("\n"),
            enforcement(text, Contract::Bound)
        )
    })
}

/// `answer` with the range a `@bound` line gives `word`, when `word` is a
/// parameter of the function enclosing 0-based `line`; the range alone when
/// nothing else answers.
pub(super) fn with_parameter_range(
    answer: Option<String>,
    text: &str,
    symbols: &[crate::analysis::SymbolInfo],
    word: &str,
    line: u32,
    flavor: osprey_syntax::Flavor,
) -> Option<String> {
    let range = crate::features::scope::enclosing_function(symbols, line)
        .filter(|owner| owner.parameters.iter().any(|(name, _)| name == word))
        .and_then(|owner| owner.position)
        .and_then(|at| {
            above(text, at.line)
                .into_iter()
                .find(|b| matches!(b, Ok((name, _, _)) if *name == word))
                .map(|b| promise(Contract::Bound, b))
        });
    match (answer, range) {
        (Some(answer), Some(range)) => Some(format!("{answer}\n\n{range}")),
        (None, Some(range)) => Some(format!(
            "{}\n\n{range}",
            crate::mlrender::fenced(flavor, word)
        )),
        (answer, None) => answer,
    }
}

/// The `@requires`/`@ensures` guarantees written directly above the effect
/// operation declared on 1-based `line`, for the operation's own hover.
pub(crate) fn operation_contracts(text: &str, line: u32) -> Option<String> {
    let found: Vec<_> = contracts_above(text, line)
        .into_iter()
        .filter(|(contract, _)| *contract != Contract::Bound)
        .collect();
    let listed: Vec<String> = found
        .iter()
        .map(|(c, b)| format!("- {}", promise(*c, *b)))
        .collect();
    let mut checks: Vec<&str> = found.iter().map(|(c, _)| enforcement(text, *c)).collect();
    checks.dedup();
    (!listed.is_empty()).then(|| {
        format!(
            "**Guarantees**\n\n{}\n\n{}",
            listed.join("\n"),
            checks.join(" ")
        )
    })
}

/// The `@bound` lines directly above 1-based `line`, top first.
fn above(text: &str, line: u32) -> Vec<Bound<'_>> {
    contracts_above(text, line)
        .into_iter()
        .filter(|(contract, _)| *contract == Contract::Bound)
        .map(|(_, bound)| bound)
        .collect()
}

/// The guarantee lines directly above 1-based `line`, top first.
fn contracts_above(text: &str, line: u32) -> Vec<(Contract, Bound<'_>)> {
    let take = usize::try_from(line).unwrap_or(0).saturating_sub(1);
    let lines: Vec<&str> = text.lines().take(take).collect();
    let mut found: Vec<_> = lines
        .iter()
        .rev()
        .map_while(|src| contract_line(src))
        .collect();
    found.reverse();
    found
}

/// A guarantee line's contract and bound; `None` for any other line.
fn contract_line(src: &str) -> Option<(Contract, Bound<'_>)> {
    let src = src.trim_start();
    let body = MARKERS
        .iter()
        .find_map(|marker| src.strip_prefix(marker))?
        .trim_start();
    Contract::ALL.into_iter().find_map(|contract| {
        let tag = contract.tag();
        let rest = body
            .get(..tag.len())
            .filter(|head| head.eq_ignore_ascii_case(tag))
            .and_then(|_| body.get(tag.len()..))
            .filter(|rest| rest.starts_with(char::is_whitespace))?;
        let parsed =
            bound(rest).filter(|(name, _, _)| contract != Contract::Ensures || *name == "result");
        Some((contract, parsed.ok_or(Unreadable)))
    })
}

/// What a guarantee promises in plain words, or that it cannot be read.
fn promise(contract: Contract, bound: Bound<'_>) -> String {
    bound.map_or_else(|Unreadable| contract.unreadable(), |b| contract.promise(b))
}

/// `<parameter> in <lo>..<hi>`, with `lo <= hi`.
fn bound(rest: &str) -> Option<(&str, i64, i64)> {
    let (name, range) = rest.trim().split_once(" in ")?;
    let name = name.trim();
    let (lo, hi) = range.trim().split_once("..")?;
    let (lo, hi) = (
        lo.trim().parse::<i64>().ok()?,
        hi.trim().parse::<i64>().ok()?,
    );
    let named = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
    (named && lo <= hi).then_some((name, lo, hi))
}

/// The interval in words: an open end is "or more" or "or less", not a 19-digit number.
fn range(lo: i64, hi: i64) -> String {
    match (lo, hi) {
        (i64::MIN, i64::MAX) => "any `int`".to_owned(),
        (lo, i64::MAX) => format!("{lo} or more"),
        (i64::MIN, hi) => format!("{hi} or less"),
        (lo, hi) => format!("from {lo} to {hi}"),
    }
}

/// What checks the guarantee in this file, as far as it goes today.
fn enforcement(text: &str, contract: Contract) -> &'static str {
    if osprey_syntax::discipline_marker(text) == Some(BOUNDED) {
        contract.checks()
    } else {
        UNCHECKED
    }
}
