//! The runtime every Clojure program is bundled with, written in Osprey: the
//! kinds of value a Clojure `any` holds, and what Clojure does with each.
//! Implements [FLAVOR-CLOJURE-VALUES], [FLAVOR-CLOJURE-RUNTIME].
mod calls;
mod collections;
mod numbers;
mod text;
mod values;

/// Runtime functions that answer a `bool`, which is not an `any` yet.
pub(super) const ANSWERS_BOOL: &[&str] = &[
    "truthy",
    "equal",
    "less",
    "atMost",
    "same",
    "isThrown",
    "isNil",
    "isString",
    "isInt",
    "isDouble",
    "isBoolean",
    "isKeyword",
    "isSymbol",
    "isChar",
    "isVector",
    "isList",
    "isSeq",
    "isMap",
    "isSet",
    "isFn",
    "isReduced",
    "hasEntry",
];

/// The marker of a runtime function's name in the sources below.
const MARKER: &str = "clj_";

/// The runtime's source. Each `clj_name` becomes the linkage name of
/// `clojure_core::name`, so no name of a program can meet it.
pub(super) fn source() -> String {
    let written = format!(
        "effect CljRaise {{\n    control abort raise: fn(any) -> never\n}}\n{}{}{}{}{}",
        values::SOURCE,
        text::SOURCE,
        numbers::SOURCE,
        collections::SOURCE,
        calls::SOURCE,
    );
    let tests = super::special::caught_classes().map(|class| {
        format!("fn clj_is{class}(value: any) -> bool = clj_isThrown(value, \"{class}\")\n")
    });
    let written: String = std::iter::once(written).chain(tests).collect();
    let mut parts = written.split(MARKER);
    let start = parts.next().unwrap_or_default().to_owned();
    parts.fold(start, |mut out, part| {
        let end = part
            .find(|letter: char| !letter.is_ascii_alphanumeric())
            .unwrap_or(part.len());
        let (name, rest) = part.split_at(end);
        out.push_str(&super::emit::bundled(name));
        out.push_str(rest);
        out
    })
}
