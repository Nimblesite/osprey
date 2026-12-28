//! [MATH-CODE-EMIT] A name the generator writes means Osprey's builtin, never
//! something the Lean source declared (#948). Each builtin a generated body
//! can call is tried against a definition, a parameter and a `let` of its name.
#![expect(
    clippy::expect_used,
    reason = "a source that generates where it must be refused is the test failure"
)]

use osprey_math::{generate, Code, Refusal};

/// A builtin and a definition whose generated body calls it. Each takes `a`.
const USES: &[(&str, &str)] = &[
    ("wrapAdd", "def f (a b : Int64) : Int64 := a + b"),
    ("wrapSub", "def f (a b : Int64) : Int64 := a - b"),
    ("wrapSub", "def f (a : Int64) : Int64 := 0 - a"),
    ("wrapSub", "def f (a b : Int64) : Int64 := a / b"),
    ("wrapMul", "def f (a b : Int64) : Int64 := a * b"),
    ("intDiv", "def f (a b : Int64) : Int64 := a / b"),
    ("satSub", "def f (a : Float) : Int64 := Float.toInt64 a"),
    (
        "satSub",
        "def f (a : Int64) : Int64 := min a (-9223372036854775808)",
    ),
    ("floatToInt", "def f (a : Float) : Int64 := Float.toInt64 a"),
    ("bitOr", "def f (a b : Int64) : Int64 := a ||| b"),
    ("bitXor", "def f (a b : Int64) : Int64 := a ^^^ b"),
    ("bitAnd", "def f (a b : Int64) : Int64 := a &&& b"),
    ("bitAnd", "def f (a b : Int64) : Int64 := a <<< b"),
    ("bitAnd", "def f (a b : Int64) : Int64 := a >>> b"),
    ("shiftLeft", "def f (a b : Int64) : Int64 := a <<< b"),
    ("shiftRight", "def f (a b : Int64) : Int64 := a >>> b"),
    ("pow", "def f (a b : Float) : Float := a ^ b"),
    ("floor", "def f (a : Float) : Float := Float.round a"),
    ("ceil", "def f (a : Float) : Float := Float.round a"),
    ("toFloat", "def f (a : Int64) : Float := Int64.toFloat a"),
    ("sqrt", "def f (a : Float) : Float := Float.sqrt a"),
    ("ln", "def f (a : Float) : Float := Float.log a"),
    ("abs", "def f (a : Float) : Float := Float.abs a"),
    ("atan2", "def f (a b : Float) : Float := Float.atan2 a b"),
    ("min", "def f (a b : Int64) : Int64 := min a b"),
    ("max", "def f (a b : Int64) : Int64 := max a b"),
];

/// Builtins Lean spells the same way, so a definition above the call is what Lean calls too.
const LEAN_NAMES: &[&str] = &["min", "max"];

/// Names no source may declare at all: the generator's own helpers.
const HELPERS: &[&str] = &[
    "floatDiv",
    "leanMin",
    "leanMax",
    "leanRound",
    "leanFloatToInt64",
    "leanInt64Div",
    "leanShiftLeft",
    "leanShiftRight",
];

/// Words of the generated text that are syntax, not calls.
const SYNTAX: &[&str] = &[
    "Generated",
    "from",
    "Case",
    "lean",
    "by",
    "osprey",
    "math",
    "MATH",
    "CODE",
    "EMIT",
    "Do",
    "not",
    "edit",
    "change",
    "the",
    "Lean",
    "source",
    "Mathematics",
    "generated",
    "module",
    "export",
    "match",
    "true",
    "false",
    "try",
    "Success",
    "Error",
    "int",
    "float",
    "bool",
    "f",
    "a",
    "b",
    "c",
    "x",
    "n",
];

fn refused(source: &str, name: &str) -> Refusal {
    let refusal = generate("Case.lean", source).expect_err(source);
    assert_eq!(refusal.code, Code::ReservedName, "{source}\n{refusal}");
    assert!(
        refusal.message.contains(&format!("`{name}`")),
        "{source}: the refusal names `{name}`: {refusal}"
    );
    refusal
}

/// The same definition with its parameter `a` renamed to `name`.
fn with_parameter(source: &str, name: &str) -> String {
    let (head, body) = source.split_once(":=").expect(source);
    let rename = |text: &str| {
        text.split(' ')
            .map(|word| match word {
                "a" => name.to_owned(),
                "(a" => format!("({name}"),
                "a)" => format!("{name})"),
                other => other.to_owned(),
            })
            .collect::<Vec<_>>()
            .join(" ")
    };
    format!("{}:={}\n", rename(head), rename(body))
}

#[test]
fn a_definition_never_captures_a_builtin_the_generator_writes() {
    for (name, source) in USES {
        let own = format!("def {name} (p q : Int64) : Int64 := p");
        if LEAN_NAMES.contains(name) {
            // Lean reads the name as the definition above it, and so does the generated call.
            let text = generate("Case.lean", &format!("{own}\n{source}\n")).expect(source);
            assert!(
                text.contains(&format!("export {name} (p: int, q: int) = p\n")),
                "{text}"
            );
            assert!(text.contains(&format!("= {name} (a, b)\n")), "{text}");
        } else {
            let before = refused(&format!("{own}\n{source}\n"), name);
            assert_eq!(before.line, 2, "{name}: refused where the builtin is used");
        }
        let after = refused(&format!("{source}\n{own}\n"), name);
        assert_eq!(
            (after.line, after.column),
            (2, 4),
            "{name}: refused at the definition"
        );
        let namespaced = format!("namespace Tools\n{source}\n{own}\nend Tools\n");
        assert_eq!(
            refused(&namespaced, name).line,
            3,
            "{name}: inside a namespace"
        );
        assert!(
            generate("Case.lean", &format!("{source}\n")).is_ok(),
            "{source}"
        );
    }
}

#[test]
fn a_parameter_or_a_let_never_takes_a_builtins_name() {
    let names = USES
        .iter()
        .map(|(name, _)| *name)
        .chain(HELPERS.iter().copied());
    for name in names {
        let unused = format!("def f ({name} : Int64) : Int64 := 1\n");
        assert_eq!(
            refused(&unused, name).column,
            7,
            "{name}: an unused parameter"
        );
        let bound = format!("def f (c : Int64) : Int64 :=\n  let {name} := c\n  {name}\n");
        let refusal = refused(&bound, name);
        assert_eq!((refusal.line, refusal.column), (2, 6), "{name}: a let");
        let inline = format!("def f (c : Int64) : Int64 := let {name} := c; {name}\n");
        assert_eq!(refused(&inline, name).line, 1, "{name}: a let on one line");
    }
    for (name, source) in USES {
        drop(refused(&with_parameter(source, name), name));
    }
}

#[test]
fn a_helpers_name_is_never_a_definition() {
    for name in HELPERS {
        let source = format!("def {name} (p : Float) : Float := p\n");
        let refusal = refused(&source, name);
        assert_eq!((refusal.line, refusal.column), (1, 4), "{name}");
    }
}

/// Every word of every generated body is syntax, a helper or a builtin in
/// `USES`, so a builtin the generator starts to write fails here until it is
/// tried above.
#[test]
fn every_call_the_generator_writes_is_one_of_the_builtins_tried() {
    let mut seen = std::collections::BTreeSet::new();
    for (_, source) in USES {
        let text = generate("Case.lean", &format!("{source}\n")).expect(source);
        for word in text.split(|c: char| !c.is_ascii_alphanumeric()) {
            let number = word.chars().next().is_none_or(|c| c.is_ascii_digit());
            if number || SYNTAX.contains(&word) || HELPERS.contains(&word) {
                continue;
            }
            assert!(
                USES.iter().any(|(name, _)| *name == word),
                "`{word}` is written for `{source}` and never tried against a definition"
            );
            let _ = seen.insert(word.to_owned());
        }
    }
    let tried: std::collections::BTreeSet<String> =
        USES.iter().map(|(name, _)| (*name).to_owned()).collect();
    assert_eq!(seen, tried, "each builtin in USES is written by its source");
}

#[test]
fn the_least_int_is_written_once_and_means_the_builtin() {
    let text = generate(
        "Case.lean",
        "def least : Int64 := -9223372036854775808\ndef f (a : Int64) : Int64 := min a least\n",
    )
    .expect("no definition is named satSub");
    assert_eq!(
        text.matches("satSub (-9223372036854775807, 1)").count(),
        1,
        "{text}"
    );
    assert!(!text.contains("9223372036854775808"), "{text}");
}
