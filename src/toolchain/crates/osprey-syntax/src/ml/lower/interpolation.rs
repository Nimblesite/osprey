//! ML string interpolation lowering and located fragment diagnostics (#496).
use super::{lower_error, lower_expr, unquote, Expr, MlItem, Position};
use crate::strings::{column_byte, fragment_binding, lower_interpolation_mapped, FragmentMap};
use crate::Flavor;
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

fn parse_fragment(fragment: &FragmentMap<'_>, base: Option<Position>) -> Expr {
    let prefix = fragment_binding(Flavor::Ml);
    let (items, errors) = crate::ml::parser::parse(&format!("{prefix}{}\n", fragment.text));
    let Some(MlItem::Binding { body, .. }) = items.into_iter().next() else {
        return Expr::Identifier(fragment.text.trim().to_owned());
    };
    let prev = ARMLESS_MATCH.with(|slot| slot.replace(None));
    let lowered = crate::ml::binding_ranges::isolated(|| lower_expr(body));
    let armless = ARMLESS_MATCH.with(|slot| slot.replace(prev));
    if !errors.is_empty()
        && let Some(match_pos) = armless
        && has_arms_after(&fragment.text, match_pos, prefix.len())
    {
        let located = base
            .and_then(|_| fragment.map_position(match_pos, prefix.len(), Flavor::Ml))
            .or(base)
            .unwrap_or(match_pos);
        lower_error(DROPPED_MATCH_ARMS.to_owned(), located);
        return Expr::Str(String::new());
    }
    lowered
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
