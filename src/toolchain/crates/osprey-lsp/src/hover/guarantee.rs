//! The hover of a guarantee line (`@bound`, `@requires`, `@ensures`): what it
//! promises in plain words and what checks it, never more than is enforced
//! ([LSP-HOVER-GUARANTEE], #604).

use crate::features::nth_line;

/// The line comment markers a guarantee line opens with.
const MARKERS: [&str; 2] = ["//", "#"];
/// The guarantees a type discipline reads ([TYPES-DISCIPLINE-REGISTRY]: the
/// language server names no discipline; the file's own marker does).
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

    /// What a readable line promises in plain words.
    fn promise(self, (name, lo, hi): (&str, i64, i64)) -> String {
        match self {
            Self::Ensures => format!("The result must be {}.", range(lo, hi)),
            Self::Bound | Self::Requires => format!("`{name}` must be {}.", range(lo, hi)),
        }
    }

    fn unreadable(self, comment: &str) -> String {
        let (name, example) = if self == Self::Ensures {
            ("result", "result")
        } else {
            ("<parameter>", "p")
        };
        format!(
            "This guarantee cannot be read. Write `{} {name} in <lo>..<hi>`, for example `{comment} {} {example} in 0..100`.",
            self.tag(),
            self.tag()
        )
    }
}

/// A `@bound` line's parameter and inclusive interval, or that it cannot be read.
type Bound<'a> = Result<(&'a str, i64, i64), Unreadable>;

/// A `@bound` line whose form is not `<parameter> in <lo>..<hi>`.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Unreadable;

/// The hover of `line` when it is a guarantee line.
pub(super) fn guarantee_hover(text: &str, line: u32) -> Option<String> {
    let raw = nth_line(text, line)?;
    let (contract, bound) = contract_line(raw)?;
    let comment = comment_marker(text, Some(raw));
    Some(format!(
        "**Guarantee**\n\n{}\n\n{}",
        promise(contract, bound, comment),
        enforcement(text, comment)
    ))
}

/// The guarantees written directly above the declaration on 1-based `line`,
/// for that function's own hover, at its declaration and its calls.
pub(crate) fn declared(text: &str, line: u32) -> Option<String> {
    let comment = comment_marker(text, None);
    let promises = above(text, line)
        .into_iter()
        .map(|b| promise(Contract::Bound, b, comment));
    listing(text, comment, &promises.collect::<Vec<_>>())
}

/// Promises listed under **Guarantees**, with what checks them; `None` for none.
fn listing(text: &str, comment: &str, promises: &[String]) -> Option<String> {
    let listed: Vec<String> = promises
        .iter()
        .map(|promise| format!("- {promise}"))
        .collect();
    (!listed.is_empty()).then(|| {
        format!(
            "**Guarantees**\n\n{}\n\n{}",
            listed.join("\n"),
            enforcement(text, comment)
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
                .map(|b| promise(Contract::Bound, b, comment_marker(text, None)))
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
    let comment = comment_marker(text, None);
    let promises = contracts_above(text, line)
        .into_iter()
        .filter(|(contract, _)| *contract != Contract::Bound)
        .map(|(contract, bound)| promise(contract, bound, comment));
    listing(text, comment, &promises.collect::<Vec<_>>())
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
fn promise(contract: Contract, bound: Bound<'_>, comment: &str) -> String {
    bound.map_or_else(
        |Unreadable| contract.unreadable(comment),
        |b| contract.promise(b),
    )
}

/// Comment prefix for examples in hover copy: `#` for Python-style lines/files, else `//`.
fn comment_marker(text: &str, line: Option<&str>) -> &'static str {
    let hash_line = line.is_some_and(|src| src.trim_start().starts_with('#'));
    let hash_file = text
        .trim_start_matches('\u{feff}')
        .lines()
        .any(|src| src.trim_start().starts_with('#'));
    if hash_line || hash_file {
        "#"
    } else {
        "//"
    }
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
        (lo, hi) if lo == hi => format!("exactly {lo}"),
        (i64::MIN, i64::MAX) => "any `int`".to_owned(),
        (lo, i64::MAX) => format!("{lo} or more"),
        (i64::MIN, hi) => format!("{hi} or less"),
        (lo, hi) => format!("from {lo} to {hi}"),
    }
}

/// What checks the guarantee in this file: only the type discipline its
/// marker selects, by that discipline's own rules; plain type checking never.
fn enforcement(text: &str, comment: &str) -> String {
    match osprey_syntax::discipline_marker(text).filter(|name| !name.is_empty() && *name != osprey_syntax::HM_DISCIPLINE)
    {
        Some(name) => format!(
            "**Type discipline** · `{name}`\n\nOnly this discipline’s rules apply to guarantees. Plain type checking skips them."
        ),
        None => format!(
            "**Unchecked** · Plain type checking skips guarantees. Select a type discipline with `{comment} osprey: types=<name>`."
        ),
    }
}
