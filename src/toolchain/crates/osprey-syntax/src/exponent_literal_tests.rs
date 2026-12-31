//! [LEX-NUMBER-EXPONENT] Exponent notation is not a literal in the Default or
//! ML flavor; each one is refused with a single diagnostic that names it.

use crate::{parse_program_with_flavor, Flavor};

const LITERALS: [&str; 7] = [
    "1.0e30",
    "1e-9",
    "2.5E+3",
    "7E2",
    "3.25e-12",
    "1e0",
    "10.5E+300",
];

const PREFIXES: [(Flavor, &str); 2] = [(Flavor::Default, "let value = "), (Flavor::Ml, "value = ")];

#[test]
fn both_flavors_name_the_exponent_literal_once_at_its_column() {
    for (flavor, prefix) in PREFIXES {
        for literal in LITERALS {
            for sign in ["", "-"] {
                let source = format!("{prefix}{sign}{literal}\n");
                let parsed = parse_program_with_flavor(&source, flavor);
                assert_eq!(
                    parsed.errors.len(),
                    1,
                    "{flavor:?} {source:?}: {:?}",
                    parsed.errors
                );
                let error = parsed.errors.first().expect("one diagnostic");
                assert_eq!(
                    error.message,
                    crate::exponent_not_accepted(literal),
                    "{flavor:?} {source:?}"
                );
                assert_eq!(error.position.line, 1, "{flavor:?} {source:?}");
                let column = usize::try_from(error.position.column).expect("column");
                assert_eq!(column, prefix.len() + sign.len(), "{flavor:?} {source:?}");
            }
        }
    }
}

/// `0 => 5 -1e5 => 7` was once a subtraction above an arm named `e5` ([PATTERN-LITERAL-SIGN]).
#[test]
fn a_signed_exponent_is_refused_by_name_in_every_default_arm() {
    for before in ["", "0 => 5 ", "0 => y\n", "0 => f(y) // c\n"] {
        for (sign, literal) in ["-", "+", "- "]
            .iter()
            .flat_map(|s| LITERALS.map(|l| (s, l)))
        {
            let source = format!("let r = match x {{ {before}{sign}{literal} => 7 _ => 9 }}\n");
            let parsed = parse_program_with_flavor(&source, Flavor::Default);
            let found: Vec<_> = parsed
                .errors
                .iter()
                .map(|e| (e.message.clone(), e.position.column))
                .collect();
            let column = source
                .lines()
                .find_map(|line| line.find(literal))
                .and_then(|at| u32::try_from(at).ok());
            let expected = (
                crate::exponent_not_accepted(literal),
                column.expect("column"),
            );
            assert_eq!(found, [expected], "{source:?}");
        }
    }
}

#[test]
fn the_message_says_what_to_write_instead() {
    assert_eq!(
        crate::exponent_not_accepted("1.0e30"),
        "Osprey does not accept exponent notation such as `1.0e30`. Write the number out in full."
    );
}

#[test]
fn names_that_start_with_e_after_a_number_are_not_exponents() {
    for (flavor, prefix) in PREFIXES {
        for source in [
            format!("{prefix}1\nlet e = 2\n"),
            format!("{prefix}1.5\nlet eq = 3\n"),
        ] {
            let source = source.replace("let ", if flavor == Flavor::Ml { "" } else { "let " });
            let parsed = parse_program_with_flavor(&source, flavor);
            assert!(
                parsed.errors.is_empty(),
                "{flavor:?} {source:?}: {:?}",
                parsed.errors
            );
        }
    }
}
