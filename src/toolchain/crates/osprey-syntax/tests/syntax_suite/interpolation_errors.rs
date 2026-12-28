//! [STRING-INTERPOLATION-ERRORS] Code inside a text is held to the rules of code outside it:
//! one expression, read whole, or an error at the place of the mistake.

use osprey_syntax::{parse_program_with_flavor, Flavor, SyntaxError};

/// Each flavor with the code before and after an interpolated expression.
const TEXTS: [(Flavor, &str, &str); 5] = [
    (Flavor::Default, "let t = \"é ${", "}\"\n"),
    (Flavor::Ml, "t = \"é ${", "}\"\n"),
    (Flavor::Python, "t = f\"é {", "}\"\n"),
    (Flavor::TypeScript, "const t = `é ${", "}`;\n"),
    (Flavor::Dart, "final t = 'é ${", "}';\n"),
];

const TOO_BIG: &str = "9223372036854775808";
const SMALLEST: &str = "-9223372036854775808";

fn errors(flavor: Flavor, before: &str, code: &str, after: &str) -> Vec<SyntaxError> {
    parse_program_with_flavor(&format!("{before}{code}{after}"), flavor).errors
}

/// The column a flavor gives the end of `text`: ML counts characters, the others bytes.
fn column(flavor: Flavor, text: &str) -> usize {
    match flavor {
        Flavor::Ml => text.chars().count(),
        _ => text.len(),
    }
}

#[test]
fn every_flavor_refuses_a_text_with_unread_code_in_it() {
    for (flavor, before, after) in TEXTS {
        let start = column(flavor, before);
        for code in ["", "1 +", "(1", "x = = 6", "1, , 2", "1 )"] {
            let found = errors(flavor, before, code, after);
            let first = found
                .first()
                .unwrap_or_else(|| panic!("{flavor} ran `{code}`"));
            assert!(!first.message.is_empty(), "{flavor} `{code}`");
            assert_eq!(first.position.line, 1, "{flavor} `{code}`: {first:?}");
            if flavor == Flavor::Ml || flavor == Flavor::Dart {
                let at = usize::try_from(first.position.column).expect("a column");
                let place = start..=start + code.len();
                assert!(place.contains(&at), "{flavor} `{code}`: {first:?}");
            }
        }
    }
}

#[test]
fn ml_and_dart_read_the_whole_text_expression() {
    // Each of these once ran as the part in front of the mistake.
    for (flavor, code, offset) in [
        (Flavor::Ml, "1e5", 0),
        (Flavor::Ml, "x = 6", 2),
        (Flavor::Dart, "1 2", 2),
        (Flavor::Dart, "x y", 2),
        (Flavor::Dart, "x; y", 1),
    ] {
        let (_, before, after) = TEXTS
            .into_iter()
            .find(|(known, ..)| *known == flavor)
            .expect("a text of the flavor");
        let found = errors(flavor, before, code, after);
        assert_eq!(found.len(), 1, "{flavor} `{code}`: {found:?}");
        assert_eq!(
            usize::try_from(found.first().expect("one error").position.column).expect("a column"),
            column(flavor, before) + offset,
            "{flavor} `{code}`: {found:?}"
        );
    }
}

#[test]
fn every_flavor_refuses_an_integer_no_int_can_hold_inside_and_outside_a_text() {
    for (flavor, before, after) in TEXTS {
        let (bare, end) = before
            .split_once(['"', '`', '\''])
            .map(|(bare, _)| {
                (
                    bare.trim_end_matches('f'),
                    after.trim_start_matches(['}', '"', '`', '\'']),
                )
            })
            .expect("a text opens");
        for (before, after) in [(before, after), (bare, end)] {
            for digits in [TOO_BIG, "99999999999999999999"] {
                let found = errors(flavor, before, digits, after);
                assert_eq!(found.len(), 1, "{flavor} {before}{digits}: {found:?}");
                assert_eq!(
                    found.first().expect("one error").message,
                    format!("The integer literal `{digits}` does not fit in a 64-bit `int`. Use a value in its range.")
                );
                assert_eq!(
                    usize::try_from(found.first().expect("one error").position.column)
                        .expect("a column"),
                    column(flavor, before),
                    "{flavor} {before}{digits}"
                );
            }
            for held in [SMALLEST, "9223372036854775807", "-9223372036854775807", "0"] {
                let found = errors(flavor, before, held, after);
                assert!(found.is_empty(), "{flavor} {before}{held}: {found:?}");
                let tree = parse_program_with_flavor(&format!("{before}{held}{after}"), flavor);
                let shown = format!("{:?}", tree.program);
                let magnitude = held.trim_start_matches('-');
                assert!(
                    shown.contains(&format!("Integer({held})"))
                        || shown.contains(&format!("Integer({magnitude})")),
                    "{flavor} {before}{held}: {shown}"
                );
            }
        }
    }
}

#[test]
fn dart_takes_the_smallest_integer_only_behind_its_minus_sign() {
    for refused in [
        "9223372036854775808",
        "-(9223372036854775808)",
        "-9223372036854775808.abs()",
        "1e",
    ] {
        let found = errors(Flavor::Dart, "final n = ", refused, ";\n");
        assert_eq!(found.len(), 1, "{refused}: {found:?}");
    }
    let tree = parse_program_with_flavor("final n = 1 - -9223372036854775808;\n", Flavor::Dart);
    assert!(tree.errors.is_empty(), "{:?}", tree.errors);
    assert!(format!("{:?}", tree.program).contains(&format!("Integer({SMALLEST})")));
}

#[test]
fn a_brace_in_a_string_inside_a_text_is_no_end_of_its_code() {
    // The scan once counted the brace of `"{oops"` and took the text's own end for code.
    for (flavor, before, after) in TEXTS {
        let quote = if flavor == Flavor::Python { '\'' } else { '"' };
        for held in ["{oops", "oops}", "}{", "{}", "{{"] {
            let code = format!("f({quote}{held}{quote})");
            let source = format!("{before}{code}{after}");
            let tree = parse_program_with_flavor(&source, flavor);
            assert!(tree.errors.is_empty(), "{source}: {:?}", tree.errors);
            let shown = format!("{:?}", tree.program);
            assert!(
                shown.contains(&format!("Str({held:?})")),
                "{source}: {shown}"
            );
            assert!(!shown.contains("Text(\"}"), "{source}: {shown}");
        }
    }
}

#[test]
fn a_brace_two_texts_deep_is_no_end_of_the_code_around_it() {
    for (flavor, start) in [(Flavor::Default, "let s = "), (Flavor::Ml, "s = ")] {
        for (text, held) in [
            (r#""${"a${"}"}"}""#, "}"),
            (r#""${"${"}"}"}""#, "}"),
            (r#""${"a${"}"}b"}""#, "}"),
            (r#""${"a${"{"}b"}""#, "{"),
            (r#""${"a${"${"}é"}"}b"}""#, "}é"),
        ] {
            let source = format!("{start}{text}\n");
            let tree = parse_program_with_flavor(&source, flavor);
            assert!(
                tree.errors.is_empty(),
                "{flavor} {source}: {:?}",
                tree.errors
            );
            let shown = format!("{:?}", tree.program);
            assert!(
                shown.contains(&format!("Str({held:?})")),
                "{flavor} {source}: {shown}"
            );
            assert!(!shown.contains("Text(\"}"), "{flavor} {source}: {shown}");
        }
        for broken in [r#""${"a${"}"}""#, r#""${"a${"}"}}""#] {
            let tree = parse_program_with_flavor(&format!("{start}{broken}\n"), flavor);
            assert!(!tree.errors.is_empty(), "{flavor} {broken}");
        }
    }
}
