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
