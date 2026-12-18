//! [FLAVOR-ML-MATCH-IN-BRACKETS] Brackets switch off ML layout, so a `match`
//! whose arms sit on their own lines inside `(`, `[` or `{` cannot be read.
//! It is refused once, at the `match`, and parsing carries on after the
//! closing bracket.

use crate::{parse_program_with_flavor, Flavor};

const LAMBDA: &str = "pick (flag, x) = mapList ([1, 2], \\n => match flag
    true => n + x
    false => n - x)
";

#[test]
fn a_bracketed_multi_line_match_is_refused_once_at_the_match() {
    let sources = [
        (LAMBDA.to_owned(), 1, 40),
        ("y = (match k\n    1 => 2\n    _ => 3)\n".to_owned(), 1, 5),
        ("y = [match k\n    1 => 2\n    _ => 3]\n".to_owned(), 1, 5),
        (
            "y = show (match k\n  Some v => v\n  None => 0)\n".to_owned(),
            1,
            10,
        ),
    ];
    for (source, line, column) in sources {
        let parsed = parse_program_with_flavor(&source, Flavor::Ml);
        assert_eq!(parsed.errors.len(), 1, "{source:?}: {:?}", parsed.errors);
        let error = parsed.errors.first().expect("one diagnostic");
        assert_eq!(error.message, crate::MATCH_IN_BRACKETS, "{source:?}");
        assert_eq!(
            (error.position.line, error.position.column),
            (line, column),
            "{source:?}"
        );
    }
}

#[test]
fn parsing_resumes_after_the_closing_bracket() {
    let source = format!("{LAMBDA}z = 1 +\n");
    let parsed = parse_program_with_flavor(&source, Flavor::Ml);
    assert_eq!(parsed.errors.len(), 2, "{:?}", parsed.errors);
    assert_eq!(
        parsed.errors.first().map(|e| e.message.as_str()),
        Some(crate::MATCH_IN_BRACKETS)
    );
}

#[test]
fn a_match_outside_brackets_still_parses() {
    let source = "pick flag =\n    match flag\n        true => 1\n        false => 2\n";
    let parsed = parse_program_with_flavor(source, Flavor::Ml);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
}

#[test]
fn the_message_says_what_to_do() {
    assert_eq!(
        crate::MATCH_IN_BRACKETS,
        "This `match` is inside brackets, which turn off indentation, so its arms cannot go on their own lines. Move the `match` into a named function, or out of the brackets."
    );
}
