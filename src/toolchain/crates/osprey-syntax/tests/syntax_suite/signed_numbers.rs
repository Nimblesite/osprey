//! [ARITH-NEG-LITERAL] [PATTERN-LITERAL-SIGN] [FLAVOR-IR-EQUIV] A sign and its digits are one number in every
//! flavor, as an expression and as a pattern. What each number is comes from 128-bit integers, never from the parser.
use osprey_syntax::{parse_program_with_flavor, Flavor, Parsed};

/// How each flavor writes `NUMBER` as a value and, where it has number patterns, as an arm.
/// Dart keeps the sign as a negation around the digits, so its tree says nothing here: `signed_patterns.rs` runs it.
/// The arms answer truth values, so the only numbers in the tree are the ones under test.
const FORMS: [(&str, Flavor, &str); 7] = [
    ("Default value", Flavor::Default, "let x = NUMBER\n"),
    ("ML value", Flavor::Ml, "x = NUMBER\n"),
    ("Python value", Flavor::Python, "x = NUMBER\n"),
    ("TypeScript value", Flavor::TypeScript, "const x = NUMBER;\n"),
    ("Default pattern", Flavor::Default, "fn f(n) = match n { NUMBER => true _ => false }\n"),
    ("ML pattern", Flavor::Ml, "f n = match n\n    NUMBER => true\n    _ => false\n"),
    ("Python pattern", Flavor::Python, "def f(n):\n    match n:\n        case NUMBER:\n            return True\n        case _:\n            return False\n"),
];

/// Every integer in the lowered program, in order.
fn integers(program: &osprey_ast::Program) -> Vec<i128> {
    let tree = osprey_ast::canonical::without_positions(program);
    tree.split("Integer(")
        .skip(1)
        .filter_map(|rest| rest.split([',', ')']).next()?.trim().parse().ok())
        .collect()
}

/// The magnitudes where 64 bits change their mind, with a neighbour on each side, and ordinary ones.
fn magnitudes() -> Vec<i128> {
    let edges = [31, 32, 53, 62, 63, 64, 65].map(|bits| 1_i128 << bits);
    let near = edges.into_iter().flat_map(|edge| edge - 2..=edge + 2);
    near.chain([0, 1, 2, 7, 10, 100, 12_345, 987_654_321_012])
        .collect()
}

fn messages(parsed: &Parsed) -> Vec<&str> {
    parsed.errors.iter().map(|e| e.message.as_str()).collect()
}

fn refused_at_its_digits(parsed: &Parsed, form: &str, source: &str, magnitude: i128) {
    let refusal = format!("The integer literal `{magnitude}` does not fit in a 64-bit `int`. Use a value in its range.");
    assert_eq!(messages(parsed), [refusal.as_str()], "{form}");
    let at = parsed.errors.first().map(|e| e.position);
    let at = at.map(|p| (u64::from(p.line), u64::from(p.column)));
    let digits = (1_u64..).zip(source.lines()).find_map(|(line, text)| {
        let column = text.find(&magnitude.to_string())?;
        Some((line, u64::try_from(column).ok()?))
    });
    assert!(digits.is_some(), "{form}");
    assert_eq!(at, digits, "{form}");
}

/// The number that `source` writes is `number`, or refused if 64 bits can't hold it.
fn exact_or_refused(form: &str, flavor: Flavor, source: &str, number: i128) {
    let parsed = parse_program_with_flavor(source, flavor);
    let form = format!("{form}: {source}");
    if i64::try_from(number).is_ok() {
        assert_eq!(messages(&parsed), [""; 0], "{form}");
        assert_eq!(integers(&parsed.program), [number], "{form}");
    } else {
        refused_at_its_digits(&parsed, &form, source, number.abs());
    }
}

#[test]
fn every_signed_number_is_exact_or_refused_at_its_digits() {
    let mut checked = 0;
    for magnitude in magnitudes() {
        for (sign, number) in [("", magnitude), ("-", -magnitude)] {
            for (form, flavor, source) in FORMS {
                let source = source.replace("NUMBER", &format!("{sign}{magnitude}"));
                exact_or_refused(form, flavor, &source, number);
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 43 * 2 * FORMS.len());
}

/// Every form an arm's body can end in, where a `-` could go on with it. None holds the integer 1.
const BODIES: [&str; 53] = [
    "5",
    "2.5",
    "true",
    "\"a\"",
    "\"a${b}\"",
    "y",
    "-5",
    "!y",
    "(y)",
    "p.x",
    "xs[0]",
    "[2, 3]",
    "[]",
    "f(2)",
    "mk<int>()",
    "None",
    "Some(2)",
    "P { x: 2 }",
    "{ let a = 2\n a }",
    "a + b",
    "a - b * 2",
    "a == b",
    "a ?: b",
    "a ? 2 : 3",
    "a |> g",
    "|x| => x",
    "fn(x) => x",
    "if a { 2 } else { 3 }",
    "match a { 2 => 3 _ => y }",
    "try a + b",
    "perform E.g()",
    "yield 2",
    "spawn 2",
    "await(2)",
    "recv(c)",
    "send(c, 2)",
    "resume(2)",
    "try { 2 } finally { 3 }",
    "r { a } ? a : 2",
    "a < b",
    "a<b",
    "a || b",
    "a && b",
    "a / 2",
    "a % 2",
    "{ a: 2 }",
    "r { a: 2 }",
    "m::v",
    "f (2)",
    "5 - -2",
    "5 + -2",
    "5 - +2",
    "select { _ => 2 }",
];

/// The tree without its blanks, so that a number is one piece of text.
fn default_tree(source: &str) -> String {
    let parsed = parse_program_with_flavor(source, Flavor::Default);
    assert_eq!(messages(&parsed), [""; 0], "{source}");
    let tree = osprey_ast::canonical::without_positions(&parsed.program);
    tree.split_whitespace().collect()
}

fn a_sign_changes_the_number_alone(body: &str, gap: &str, more: &str) {
    let arm = |one: &str| {
        default_tree(&format!(
            "fn f(n) = match n {{ 0 => {body}{gap}{one}{more} => 7 _ => 9 }}\n"
        ))
    };
    let unsigned = arm("1");
    let negative = unsigned.replace("Integer(1,", "Integer(-1,");
    assert_ne!(negative, unsigned, "{body}");
    for (one, expected) in [("+1", &unsigned), ("-1", &negative), ("- 1", &negative)] {
        assert_eq!(&arm(one), expected, "{body}{gap:?}{one}{more}");
    }
}

/// The same match with an unsigned 1 is what the signed one has to mean: no `+` is lost to the body above it, and
/// a `-` changes that one number.
#[test]
fn a_signed_arm_follows_every_kind_of_body_in_default() {
    for body in BODIES {
        for gap in [" ", "\n    ", " // why\n", "\r\n\r\n\t"] {
            for more in ["", " | 4", " | -4"] {
                a_sign_changes_the_number_alone(body, gap, more);
            }
        }
    }
}

/// `yield 1` yields that number, so a bare `yield` has no unsigned twin to compare with.
#[test]
fn a_signed_arm_follows_a_bare_yield() {
    for sign in ["-", "- "] {
        let tree = default_tree(&format!(
            "fn f(n) = match n {{ 0 => yield {sign}1 => 7 _ => 9 }}\n"
        ));
        assert!(tree.contains("Integer(-1,"), "{tree}");
        assert_eq!(tree.matches("pattern:").count(), 3, "{tree}");
    }
}
