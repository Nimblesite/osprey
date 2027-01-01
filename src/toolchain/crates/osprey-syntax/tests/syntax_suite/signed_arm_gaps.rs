//! [PATTERN-LITERAL-SIGN] What may stand inside a signed arm, and what the sign of one may not take from the body above.

use osprey_syntax::{parse_program_with_flavor, Flavor};

fn tree(source: &str) -> String {
    let parsed = parse_program_with_flavor(source, Flavor::Default);
    assert!(parsed.errors.is_empty(), "{source:?}: {:?}", parsed.errors);
    osprey_ast::canonical::without_positions(&parsed.program)
}

/// `program` holds `ARM` where a signed second arm goes. Each blank at each gap leaves the tree of the plain arm.
fn blanks_change_nothing(program: &str, blanks: &[&str]) {
    for (number, end) in [("1", "=>"), ("1.5", "=>"), ("1", "| 4 =>")] {
        let with = |arm: &str| tree(&program.replace("ARM", arm));
        let plain = with(&format!(" -{number} {end}"));
        for (before, inside) in pairs(blanks) {
            for after in blanks {
                let arm = format!("{before}-{inside}{number}{after}{end}");
                assert_eq!(with(&arm), plain, "{arm:?}");
            }
        }
    }
}

fn pairs<'a>(blanks: &'a [&'a str]) -> impl Iterator<Item = (&'a str, &'a str)> {
    blanks
        .iter()
        .flat_map(|one| blanks.iter().map(|two| (*one, *two)))
}

#[test]
fn any_blank_may_stand_inside_a_signed_arm() {
    let blanks = [
        "", " ", "\t", "\r\n", "\u{b}", "\u{c}", " // c\n", "//\n//\n",
    ];
    blanks_change_nothing("fn f(n) = match n { 0 => 5ARM 7 _ => 9 }\n", &blanks);
}

/// An interpolation spells its line breaks and tabs `\n`, `\r` and `\t`.
#[test]
fn an_interpolation_may_spell_the_blanks_of_a_signed_arm() {
    let program = "fn f(n) = \"${match n { 0 => 5ARM 7 _ => 9 }}\"\n";
    blanks_change_nothing(program, &["", " ", "\\t", "\\n", "\\r\\n", " \\n "]);
}

/// Bodies across lines, and the same ones on one line. The signs in them start no arm.
const BODIES: [(&str, &str); 10] = [
    ("5\n-1\n-2", "5 - 1 - 2"),
    ("5\n- 4 / 2", "5 - 4 / 2"),
    ("5\n- 1 // one\n// two\n|> f", "5 - 1 |> f"),
    ("a\n- 1\n|| b", "a - 1 || b"),
    ("5\n- 1\n== 4", "5 - 1 == 4"),
    ("5\n- 1\n<= 4", "5 - 1 <= 4"),
    ("5\n- 1 // m\n+ 2", "5 - 1 + 2"),
    ("a ? 5\n- 1 : 6", "a ? 5 - 1 : 6"),
    ("{ a }\n- 1", "{ a } - 1"),
    (
        "match b { 1 => 2\n-1 => 3 }\n- 1",
        "match b { 1 => 2 -1 => 3 } - 1",
    ),
];

#[test]
fn arithmetic_before_a_signed_arm_stays_arithmetic() {
    for (body, inline) in BODIES {
        let with = |body: &str| {
            tree(&format!(
                "fn f(n) = match n {{ 0 => {body}\n-3 => 7 _ => 9 }}\n"
            ))
        };
        assert_eq!(with(body), with(inline), "{body}");
    }
}

/// `numbers` as the arms of a match, each after `gap`.
fn arms(numbers: &[&str], gap: &str) -> String {
    let numbered = numbers.iter().zip(5..);
    let arms: Vec<_> = numbered
        .map(|(n, body)| format!("{gap}{n} => {body}"))
        .collect();
    arms.concat()
}

/// ML ends an arm at its line, so its scanner must read a line that starts with a sign as a new line, never as Default's
/// signed arm. [FLAVOR-IR-EQUIV]
#[test]
fn a_line_that_starts_with_a_sign_starts_an_ml_arm() {
    for numbers in [
        ["-1", "0", "2"],
        ["0", "-1", "2"],
        ["0", "2", "-1"],
        ["-1", "-2", "-3"],
        ["-1.5", "2.5", "-3.5"],
        ["-1 | -2", "3 | -4", "-5"],
    ] {
        let ml = format!("f n = match n{}\n    _ => 9\n", arms(&numbers, "\n    "));
        let default = format!("fn f(n) = match n {{{} _ => 9 }}\n", arms(&numbers, "\n"));
        let parsed = parse_program_with_flavor(&ml, Flavor::Ml);
        assert!(parsed.errors.is_empty(), "{ml}: {:?}", parsed.errors);
        let read = osprey_ast::canonical::without_positions(&parsed.program);
        assert_eq!(read, tree(&default), "{ml}");
    }
}
