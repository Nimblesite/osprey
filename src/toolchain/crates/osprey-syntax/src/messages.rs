//! Shared syntax diagnostic messages and literal helpers across all flavors.

/// The decimal magnitude of `i64::MIN`. One larger than `i64::MAX`, so it is a
/// valid literal ONLY under a unary minus — every flavor accepts exactly that
/// spelling and rejects every other use, so a twin pair agrees on the full int
/// domain ([ARITH-NEG-LITERAL], [FLAVOR-IR-EQUIV]).
pub(crate) const I64_MIN_MAGNITUDE: &str = "9223372036854775808";

/// A required `token` absent at `place` (" in this match arm", or ""), and
/// the fix, in every flavor.
pub(crate) fn missing(token: &str, place: &str) -> String {
    let article = if token.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "An"
    } else {
        "A"
    };
    format!("{article} `{token}` is missing{place}. Add it, or check the code just before it.")
}

/// A grammar node tree-sitter found absent: a rule name (`identifier`) reads
/// as words, a literal token as [`missing`].
pub(crate) fn missing_node(kind: &str) -> String {
    if !kind.chars().all(|c| c.is_ascii_alphabetic() || c == '_') {
        return missing(kind, " here");
    }
    let named = kind.replace("identifier", "name").replace('_', " ");
    let article = if named.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "An"
    } else {
        "A"
    };
    format!("{article} {named} is missing here. Add it, or check the code just before it.")
}

/// A `construct` the `flavor` frontend has no Osprey form for, in every flavor.
pub(crate) fn unsupported(flavor: &str, construct: &str) -> String {
    format!("Osprey's {flavor} flavor does not support {construct}. Rewrite this code without it.")
}

/// Code no flavor's parser can read, near `snippet`, in every flavor.
pub(crate) fn unreadable_near(snippet: &str) -> String {
    format!("Osprey cannot read the code near `{snippet}`. Check for a missing or extra bracket, comma, operator or keyword.")
}

/// An integer literal no 64-bit `int` can hold, in every flavor.
pub(crate) fn int_out_of_range(literal: &str) -> String {
    format!(
        "The integer literal `{literal}` does not fit in a 64-bit `int`. Use a value in its range."
    )
}

/// A float literal no 64-bit float can hold, in every flavor.
pub(crate) fn float_out_of_range(literal: &str) -> String {
    format!("The float literal `{literal}` is too large for a 64-bit float. Use a smaller value.")
}

/// What either flavor reports for `1.0e30`: exponent notation is not a literal
/// ([LEX-NUMBER-EXPONENT]).
pub(crate) fn exponent_not_accepted(literal: &str) -> String {
    format!("Osprey does not accept exponent notation such as `{literal}`. Write the number out in full.")
}

/// What ML reports for a `match` whose arms sit on their own lines inside
/// brackets, where layout is off ([FLAVOR-ML-MATCH-IN-BRACKETS]).
pub(crate) const MATCH_IN_BRACKETS: &str = "This `match` is inside brackets, which turn off indentation, so its arms cannot go on their own lines. Move the `match` into a named function, or out of the brackets.";

fn digits_at(text: &[u8], from: usize) -> usize {
    text.get(from..).map_or(0, |rest| {
        rest.iter().take_while(|b| b.is_ascii_digit()).count()
    })
}

/// The byte length of the exponent-notation literal (`1.0e30`, `1e-9`,
/// `2.5E+3`) at the start of `text`, if one is there ([LEX-NUMBER-EXPONENT]).
pub(crate) fn exponent_literal_len(text: &[u8]) -> Option<usize> {
    let mut end = digits_at(text, 0);
    if end > 0 && text.get(end) == Some(&b'.') && digits_at(text, end + 1) > 0 {
        end += 1 + digits_at(text, end + 1);
    }
    if end == 0 || !matches!(text.get(end), Some(b'e' | b'E')) {
        return None;
    }
    end += 1;
    if matches!(text.get(end), Some(b'+' | b'-')) {
        end += 1;
    }
    let exponent = digits_at(text, end);
    (exponent > 0).then_some(end + exponent)
}

/// What a `handle` outside any block reports, in either flavor: it governs the
/// rest of its containing block, so it needs one. Implements [EFFECTS-HANDLE-REST].
pub(crate) const HANDLE_NEEDS_A_BLOCK: &str =
    "This `handle` is not inside a block, so there is no code for it to handle. Put it in a block before the code it handles, or use `handler` to build a handler value.";

/// What a `handle` with no body and nothing after it reports, in either flavor.
pub(crate) const NOTHING_TO_HANDLE: &str =
    "This `handle` has no code after it to handle. Put the statements it handles after it.";

/// A `use` with no enclosing block, in either flavor. Implements [BLOCK-USE-REJECT].
pub(crate) const USE_NEEDS_A_BLOCK: &str =
    "This `use` is not inside a block, so there is no rest of the block to pass to its call. Put it in a block before the steps it runs.";

/// A `use` on the last line of its block, in either flavor.
pub(crate) const USE_NEEDS_A_REST: &str = "This `use` has no code after it, but its callback is the rest of the block. Put the steps it runs after it.";

/// A `use` whose right-hand side is not a call, in either flavor.
pub(crate) const USE_NEEDS_A_CALL: &str = "This `use` has no call after `<-`. Write one, such as `use x <- andThen(step())`; the rest of the block becomes its last argument.";
