//! The hover of a `@bound` guarantee line: what it promises in plain words and
//! what checks it, never more than is enforced ([LSP-HOVER-GUARANTEE], #604).

use crate::features::nth_line;

/// The line comment markers a guarantee line opens with.
const MARKERS: [&str; 2] = ["//", "#"];
/// The annotation the `bounded` discipline reads.
const BOUND: &str = "@bound";
/// The discipline that checks it.
const BOUNDED: &str = "bounded";
const UNREADABLE: &str = "This guarantee cannot be read. Write `@bound <parameter> in <lo>..<hi>`, for example `// @bound p in 0..100`.";

/// A `@bound` line's parameter and inclusive interval, or that it cannot be read.
type Bound<'a> = Result<(&'a str, i64, i64), Unreadable>;

/// A `@bound` line whose form is not `<parameter> in <lo>..<hi>`.
#[derive(Clone, Copy)]
struct Unreadable;

/// The hover of `line` when it is a `@bound` guarantee line.
pub(super) fn guarantee_hover(text: &str, line: u32) -> Option<String> {
    let promise = promise(bound_line(nth_line(text, line)?)?);
    Some(format!(
        "**Guarantee**\n\n{promise}\n\n{}",
        enforcement(text)
    ))
}

/// The guarantees written directly above the declaration on 1-based `line`,
/// for that function's own hover, at its declaration and its calls.
pub(super) fn declared(text: &str, line: u32) -> Option<String> {
    let listed: Vec<String> = above(text, line)
        .into_iter()
        .map(|b| format!("- {}", promise(b)))
        .collect();
    (!listed.is_empty()).then(|| {
        format!(
            "**Guarantees**\n\n{}\n\n{}",
            listed.join("\n"),
            enforcement(text)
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
                .map(promise)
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

/// The `@bound` lines directly above 1-based `line`, top first.
fn above(text: &str, line: u32) -> Vec<Bound<'_>> {
    let take = usize::try_from(line).unwrap_or(0).saturating_sub(1);
    let lines: Vec<&str> = text.lines().take(take).collect();
    let mut found: Vec<_> = lines
        .iter()
        .rev()
        .map_while(|src| bound_line(src))
        .collect();
    found.reverse();
    found
}

/// A `@bound` line's bound; `None` for any other line.
fn bound_line(src: &str) -> Option<Bound<'_>> {
    let src = src.trim_start();
    let body = MARKERS
        .iter()
        .find_map(|marker| src.strip_prefix(marker))?
        .trim_start();
    let rest = body
        .get(..BOUND.len())
        .filter(|head| head.eq_ignore_ascii_case(BOUND))
        .and_then(|_| body.get(BOUND.len()..))?;
    Some(bound(rest).ok_or(Unreadable))
}

/// What a bound promises in plain words, or that it cannot be read.
fn promise(bound: Bound<'_>) -> String {
    bound.map_or_else(
        |Unreadable| UNREADABLE.to_owned(),
        |(name, lo, hi)| format!("`{name}` must be {}.", range(lo, hi)),
    )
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
fn enforcement(text: &str) -> &'static str {
    if osprey_syntax::discipline_marker(text) == Some(BOUNDED) {
        "The `bounded` discipline checks every call to this function inside its module. Calls from other modules are not checked yet."
    } else {
        "This file does not select the `bounded` discipline (`// osprey: types=bounded`), so nothing checks this guarantee."
    }
}
