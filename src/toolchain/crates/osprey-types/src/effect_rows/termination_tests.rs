//! [ERR-DEADLINE] Patterns the parsers refuse today, checked on the AST: only a
//! name bound strictly inside every alternative counts as a part.
use super::strict_parts;
use osprey_ast::Pattern;

fn rest_only(rest: &str) -> Pattern {
    Pattern::List {
        elements: Vec::new(),
        rest: Some(rest.to_owned()),
    }
}

fn with_prefix(rest: &str) -> Pattern {
    Pattern::List {
        elements: vec![Pattern::Wildcard],
        rest: Some(rest.to_owned()),
    }
}

#[test]
fn only_names_strict_in_every_alternative_are_parts() {
    assert!(
        strict_parts(&rest_only("tail")).is_empty(),
        "`[...tail]` is the whole list"
    );
    assert!(
        strict_parts(&with_prefix("tail")).contains("tail"),
        "`[_, ...tail]` is a part"
    );
    let mixed = Pattern::Or(vec![with_prefix("tail"), rest_only("tail")]);
    assert!(
        strict_parts(&mixed).is_empty(),
        "`[_, ...t] | [...t]` must not descend"
    );
    let both = Pattern::Or(vec![with_prefix("tail"), with_prefix("tail")]);
    assert!(
        strict_parts(&both).contains("tail"),
        "both alternatives take `tail` apart"
    );
    assert!(strict_parts(&Pattern::Binding("whole".to_owned())).is_empty());
}
