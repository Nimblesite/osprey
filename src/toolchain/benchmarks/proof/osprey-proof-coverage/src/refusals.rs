//! [PROOF-GUARD-SIGNED] The theorems that an auditor refused. No signature outweighs that.

/// What a line that refuses theorems begins with.
const REFUSED: &str = "# refused:";

/// The theorems that one line `# refused: <namespace>: <theorem>, ...: <why>` refuses.
#[must_use]
pub fn of(line: &str) -> Vec<(String, String)> {
    let Some(rest) = line.trim().strip_prefix(REFUSED) else {
        return Vec::new();
    };
    let mut fields = rest.splitn(3, ": ").map(str::trim);
    match (fields.next(), fields.next(), fields.next()) {
        (Some(inside), Some(names), Some(why)) if !inside.contains(' ') => names
            .split(", ")
            .map(|name| (format!("{inside}.{}", name.trim()), why.to_owned()))
            .collect(),
        _ => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::of;

    #[test]
    fn a_line_refuses_each_theorem_it_names_and_says_why() {
        let line = "# refused: runtime.Rules: first, second_iff: lists the conditions: again";
        let why = "lists the conditions: again".to_owned();
        assert_eq!(
            of(line),
            vec![
                ("runtime.Rules.first".to_owned(), why.clone()),
                ("runtime.Rules.second_iff".to_owned(), why),
            ]
        );
    }

    #[test]
    fn a_line_that_explains_the_rule_refuses_nothing() {
        let none: Vec<(String, String)> = Vec::new();
        assert_eq!(of("# refused: a theorem that says the same: always"), none);
        assert_eq!(of("# a comment"), none);
        assert_eq!(of("proofs.lean#runtime.Rules.first | f | s"), none);
    }
}
