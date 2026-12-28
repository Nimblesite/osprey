//! `any` is a type name like every other. The AST has no node, field, flag,
//! method or special case for it ([TYPE-ANY-NOT-IN-AST],
//! docs/specs/language/0004-TypeSystem.md): these tests read the AST's
//! definition and every source file of its crate, and fail on one.

use std::path::{Path, PathBuf};

/// The words of `identifier`: `MentionsAny`, `mentions_any` and `ANY_TYPE`
/// each hold the word `any`; `many` and `company` do not.
fn words(identifier: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word = String::new();
    let mut lower = false;
    for c in identifier.chars() {
        if c == '_' || (c.is_uppercase() && lower) {
            words.push(std::mem::take(&mut word));
        }
        lower = c.is_lowercase() || c.is_ascii_digit();
        if c != '_' {
            word.extend(c.to_lowercase());
        }
    }
    words.push(word);
    words
}

/// Whether `identifier` names the type. In a function's name `any` is English
/// when a noun follows it: `any_perform` asks whether there is any `perform`.
/// `any_type` and `any_value` are the type all the same.
fn names_the_type(identifier: &str) -> bool {
    let words = words(identifier);
    let function = !identifier.chars().any(char::is_uppercase);
    words.iter().enumerate().any(|(at, word)| {
        let next = words.get(at + 1).map(String::as_str);
        let english = function && next.is_some_and(|noun| !["type", "value"].contains(&noun));
        word == "any" && !english
    })
}

/// The identifiers in `code` that name the type `any`. Rust's own iterator
/// method, `.any(`, says nothing about it.
fn named(code: &str) -> Vec<String> {
    let joined = |c: char| c.is_alphanumeric() || c == '_';
    let mut found = Vec::new();
    let mut rest = code;
    let mut before = ' ';
    while let Some((gap, tail)) = rest.find(joined).and_then(|at| rest.split_at_checked(at)) {
        before = gap.chars().next_back().unwrap_or(before);
        let end = tail.find(|c| !joined(c)).unwrap_or(tail.len());
        let (identifier, after) = tail.split_at_checked(end).unwrap_or((tail, ""));
        let iterator = identifier == "any" && before == '.' && after.starts_with('(');
        if !iterator && names_the_type(identifier) {
            found.push(identifier.to_owned());
        }
        rest = after;
    }
    found
}

/// `line` without its comment. A comment is prose, where "any" is English.
fn code<'a>(line: &'a str, comment: &str) -> &'a str {
    line.split_once(comment).map_or(line, |(code, _)| code)
}

fn offences(path: &Path, comment: &str) -> std::io::Result<Vec<String>> {
    let text = std::fs::read_to_string(path)?;
    Ok(text
        .lines()
        .enumerate()
        .flat_map(|(index, line)| {
            named(code(line, comment))
                .into_iter()
                .map(move |name| (index + 1, name))
        })
        .map(|(line, name)| format!("{}:{line}: `{name}`", path.display()))
        .collect())
}

fn rust_sources(folder: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            rust_sources(&path, out)?;
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            out.push(path);
        }
    }
    Ok(())
}

#[test]
fn the_ast_definition_has_nothing_for_any() -> std::io::Result<()> {
    let schema = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../schemas/ast.td");
    assert!(std::fs::read_to_string(&schema)?.contains("TypeExpr"));
    assert_eq!(offences(&schema, "#")?, Vec::<String>::new());
    Ok(())
}

#[test]
fn no_source_of_the_ast_crate_treats_any_as_special() -> std::io::Result<()> {
    let mut sources = Vec::new();
    rust_sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut sources,
    )?;
    assert!(sources.len() > 20, "only {} sources found", sources.len());
    for path in &sources {
        assert_eq!(offences(path, "//")?, Vec::<String>::new());
    }
    Ok(())
}

/// The check itself bites: each of these is a way `any` could get in.
#[test]
fn every_way_in_is_caught_and_ordinary_words_are_not() {
    for (planted, expected) in [
        ("    AnyCast { value: Box<Expr> }", vec!["AnyCast"]),
        ("    ErasedAny(Box<Expr>),", vec!["ErasedAny"]),
        ("    any: Bool", vec!["any"]),
        ("    is_any: Bool", vec!["is_any"]),
        ("    holdsAny: Bool", vec!["holdsAny"]),
        ("pub fn mentions_any(&self) -> bool {", vec!["mentions_any"]),
        ("const ANY: &str = \"any\";", vec!["ANY", "any"]),
        ("fn any_type() -> TypeExpr", vec!["any_type"]),
        ("fn holds_any_value(ty: &TypeExpr)", vec!["holds_any_value"]),
        ("if self.name == \"any\" {", vec!["any"]),
        ("match name { \"List<any>\" => 1 }", vec!["any"]),
        ("fields.iter().any(|field| field.any)", vec!["any"]),
    ] {
        assert_eq!(named(planted), expected, "{planted}");
    }
    for ordinary in [
        "many: List<Expr>",
        "company: String",
        "anyone: String",
        "arms.iter().any(|arm| arm.is_empty())",
        "Germany, Botany",
        "fn any_perform(program: &Program) -> bool",
        "",
    ] {
        assert_eq!(named(ordinary), Vec::<String>::new(), "{ordinary}");
    }
    assert_eq!(code("Wildcard # matches any value", "#"), "Wildcard ");
    assert_eq!(code("let x = 1; // any value", "//"), "let x = 1; ");
}
