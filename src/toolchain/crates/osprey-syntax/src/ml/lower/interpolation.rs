//! ML string interpolation lowering and located fragment diagnostics (#496).
use super::{lower_error, lower_expr, unquote, Expr, MlItem, Position};
use crate::strings::{column_byte, fragment_binding, lower_interpolation_mapped, FragmentMap};
use crate::{Flavor, SyntaxError};
use std::cell::Cell;

const DROPPED_MATCH_ARMS: &str =
    "The arms of this `match` inside `${…}` were not read. Move the `match` into a named function.";

thread_local! {
    static ARMLESS_MATCH: Cell<Option<Position>> = const { Cell::new(None) };
}

/// Record the first armless `match` lowered inside the current fragment so
/// [`parse_fragment`] can diagnose arms dropped by ML layout without duplicating
/// a second CST walker.
pub(in crate::ml) fn record_armless_match(pos: Position) {
    ARMLESS_MATCH.with(|slot| {
        if slot.get().is_none() {
            slot.set(Some(pos));
        }
    });
}

/// Lower a raw string token to a plain or interpolated string expression,
/// reusing the shared escape/`${…}` handling with an ML fragment parser
/// ([FLAVOR-FRONTEND]).
pub(in crate::ml) fn lower_string(raw: &str, pos: Option<Position>) -> Expr {
    crate::ml::binding_ranges::literal(pos);
    if raw.contains("${") {
        Expr::InterpolatedStr(lower_interpolation_mapped(
            &format!("\"{raw}\""),
            pos,
            Flavor::Ml,
            |fragment| parse_fragment(fragment, pos),
        ))
    } else {
        Expr::Str(unquote(raw))
    }
}

/// The one expression between `${` and `}`. Anything else there is an error at its
/// own place in the file, never code that runs without its unread part ([COMPILER-RED-FAILS]).
fn parse_fragment(fragment: &FragmentMap<'_>, base: Option<Position>) -> Expr {
    let prefix = fragment_binding(Flavor::Ml);
    let (items, errors) = crate::ml::parser::parse(&format!("{prefix}{}\n", fragment.text));
    let refuse = |error: SyntaxError| {
        refuse_fragment(fragment, prefix, base, error);
        Expr::Str(String::new())
    };
    let whole = matches!(items.as_slice(), [MlItem::Binding { .. }]);
    let unread = errors
        .into_iter()
        .next()
        .or_else(|| (!whole).then(|| unreadable(fragment, prefix)));
    let Some(MlItem::Binding { body, .. }) = items.into_iter().next() else {
        return unread.map_or(Expr::Str(String::new()), refuse);
    };
    let prev = ARMLESS_MATCH.with(|slot| slot.replace(None));
    let lowered = crate::ml::binding_ranges::isolated(|| lower_expr(body));
    let armless = ARMLESS_MATCH.with(|slot| slot.replace(prev));
    if unread.is_some()
        && let Some(position) = armless
        && has_arms_after(&fragment.text, position, prefix.len())
    {
        return refuse(SyntaxError {
            message: DROPPED_MATCH_ARMS.to_owned(),
            position,
        });
    }
    unread.map_or(lowered, refuse)
}

/// Report `error` where the file has the mistake. One the parser met past the
/// fragment's own text belongs to the fragment as a whole.
fn refuse_fragment(
    fragment: &FragmentMap<'_>,
    prefix: &str,
    base: Option<Position>,
    error: SyntaxError,
) {
    let place = |inner| fragment.map_position(inner, prefix.len(), Flavor::Ml);
    let whole = unreadable(fragment, prefix);
    match base {
        None => lower_error(error.message, error.position),
        Some(text) => match place(error.position) {
            Some(position) => lower_error(error.message, position),
            None => lower_error(whole.message, place(whole.position).unwrap_or(text)),
        },
    }
}

/// The error for a fragment the parser reads as no expression, or as more than one item.
fn unreadable(fragment: &FragmentMap<'_>, prefix: &str) -> SyntaxError {
    SyntaxError {
        message: crate::unreadable_near(&format!("${{{}}}", fragment.text)),
        position: Position {
            line: 1,
            column: u32::try_from(prefix.len()).unwrap_or_default(),
        },
    }
}

fn has_arms_after(text: &str, match_pos: Position, prefix: usize) -> bool {
    let Ok(line) = usize::try_from(match_pos.line.saturating_sub(1)) else {
        return false;
    };
    let Some(line_start) = (if line == 0 {
        Some(0)
    } else {
        text.match_indices('\n').nth(line - 1).map(|(i, _)| i + 1)
    }) else {
        return false;
    };
    let Some(offset) = usize::try_from(match_pos.column)
        .ok()
        .and_then(|col| col.checked_sub(if match_pos.line == 1 { prefix } else { 0 }))
        .and_then(|col| {
            let rest = text.get(line_start..)?.split('\n').next()?;
            Some(line_start + column_byte(rest, col, Flavor::Ml)?)
        })
    else {
        return false;
    };
    text.get(offset..).is_some_and(|tail| tail.contains("=>"))
}
