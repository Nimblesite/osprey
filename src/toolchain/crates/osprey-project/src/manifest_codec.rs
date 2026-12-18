//! Lexing one `osprey.toml` value: comments, list separators and strings,
//! basic (`"…"`) or literal (`'…'`).

// Implements [MODULES-PROJECT].
//!
//! One quote-aware scan answers every question a value asks — where a comment
//! starts, where a comma separates items, and whether a string was left open —
//! so the three callers cannot drift apart.

const BASIC: char = '"';
const LITERAL: char = '\'';

/// Every character of `text` outside a string with its byte offset, the quotes
/// left out, and whether the scan ended inside one (an unterminated string or a
/// trailing escape). Only a basic string has escapes; a literal one ends at the
/// next `'`.
fn unquoted(text: &str) -> (Vec<(usize, char)>, bool) {
    let mut found = Vec::new();
    let mut quote = None;
    let mut escaped = false;
    for (index, character) in text.char_indices() {
        if escaped {
            escaped = false;
        } else if character == '\\' && quote == Some(BASIC) {
            escaped = true;
        } else if quote == Some(character) {
            quote = None;
        } else if quote.is_none() && matches!(character, BASIC | LITERAL) {
            quote = Some(character);
        } else if quote.is_none() {
            found.push((index, character));
        }
    }
    (found, quote.is_some())
}

/// Byte offset of the first `separator` outside a string.
fn first_separator(text: &str, separator: char) -> Option<usize> {
    let (characters, _) = unquoted(text);
    characters
        .into_iter()
        .find_map(|(index, character)| (character == separator).then_some(index))
}

/// Byte offsets of the commas that separate `inner`'s own items: those outside
/// every string, nested array and nested inline table.
fn item_commas(inner: &str) -> Result<Vec<usize>, String> {
    let (characters, open) = unquoted(inner);
    if open {
        return Err(UNTERMINATED.to_string());
    }
    let mut commas = Vec::new();
    let mut nesting = Vec::new();
    for (index, character) in characters {
        match character {
            '[' | '{' => nesting.push(character),
            ']' | '}' => close_bracket(nesting.pop(), character)?,
            ',' if nesting.is_empty() => commas.push(index),
            _ => {}
        }
    }
    nesting
        .pop()
        .map_or(Ok(commas), |left| Err(format!("`{left}` is never closed")))
}

/// Whether `closer` ends the bracket `opener` it was paired with.
fn close_bracket(opener: Option<char>, closer: char) -> Result<(), String> {
    match (opener, closer) {
        (Some('['), ']') | (Some('{'), '}') => Ok(()),
        (Some(other), _) => Err(format!("`{closer}` does not close `{other}`")),
        (None, _) => Err(format!("`{closer}` closes nothing")),
    }
}

/// Whether an assignment's `[` is still open at the end of `content`.
fn array_open(content: &str) -> bool {
    let (characters, _) = unquoted(content);
    let depth = characters
        .iter()
        .fold(0_i64, |depth, (_, character)| match character {
            '[' => depth + 1,
            ']' => depth - 1,
            _ => depth,
        });
    depth > 0 && split_assignment(content).is_some()
}

/// The manifest's logical lines, comments stripped, each with the number of
/// its first physical line. TOML lets an array span lines (#598), so an
/// assignment whose `[` is open takes the lines that follow until it closes;
/// one never closed runs to the end and is reported at its first line.
pub(super) fn logical_lines(text: &str) -> Vec<(usize, String)> {
    let mut lines: Vec<(usize, String)> = Vec::new();
    let mut open = false;
    for (index, raw) in text.lines().enumerate() {
        let content = strip_comment(raw).trim();
        match lines.last_mut() {
            Some((_, joined)) if open => {
                joined.push(' ');
                joined.push_str(content);
            }
            _ => lines.push((index + 1, content.to_string())),
        }
        open = lines.last().is_some_and(|(_, joined)| array_open(joined));
    }
    lines
}

/// `raw` up to the first `#` outside a string.
pub(super) fn strip_comment(raw: &str) -> &str {
    first_separator(raw, '#').map_or(raw, |start| raw.get(..start).unwrap_or_default())
}

/// The failure a value scan reports: it ended inside a string.
const UNTERMINATED: &str = "a string in the value is unterminated";

/// The comma-separated items of a list or inline table, ignoring separators
/// inside strings, nested arrays and nested inline tables.
pub(super) fn split_items(inner: &str) -> Result<Vec<&str>, String> {
    let commas = item_commas(inner)?;
    let mut items = Vec::with_capacity(commas.len() + 1);
    let mut start = 0;
    for comma in commas {
        items.push(inner.get(start..comma).ok_or(UNTERMINATED)?.trim());
        start = comma + 1;
    }
    let last = inner.get(start..).ok_or(UNTERMINATED)?.trim();
    if !last.is_empty() {
        items.push(last);
    }
    Ok(items)
}

/// `field` split at its first `=` outside a string, so a quoted key may
/// hold `=` itself (`"metadata=tag" = "ignored"`).
pub(super) fn split_assignment(field: &str) -> Option<(&str, &str)> {
    let index = first_separator(field, '=')?;
    Some((field.get(..index)?, field.get(index + 1..)?))
}

/// A table key as written: bare, or a quoted string with its escapes
/// decoded, so `path`, `"path"` and `"\u0070ath"` name one supported field.
pub(super) fn key_name(key: &str) -> Result<String, String> {
    let key = key.trim();
    if key.starts_with([BASIC, LITERAL]) {
        return parse_string(key);
    }
    if key.is_empty() {
        return Err("an inline table field has no key name".to_string());
    }
    Ok(key.to_string())
}

/// One quoted string: a basic one with its escapes decoded, or a literal one as written.
pub(super) fn parse_string(value: &str) -> Result<String, String> {
    let enclosed = |quote: char| value.strip_prefix(quote)?.strip_suffix(quote);
    if let Some(inner) = enclosed(LITERAL) {
        return literal(inner);
    }
    decode_basic(enclosed(BASIC).ok_or("expected a quoted string")?)
}

/// A literal string's content: no escapes, so every character stands for itself.
fn literal(inner: &str) -> Result<String, String> {
    if inner.contains(LITERAL) {
        return Err("a `'` inside a `'…'` string".to_string());
    }
    let mut decoded = String::with_capacity(inner.len());
    inner
        .chars()
        .try_for_each(|character| push_plain(&mut decoded, character))?;
    Ok(decoded)
}

/// A quoted string list.
pub(super) fn parse_list(value: &str) -> Result<Vec<String>, String> {
    let inner = value
        .strip_prefix('[')
        .and_then(|items| items.strip_suffix(']'))
        .ok_or_else(|| "expected a string list".to_string())?;
    if inner.trim().is_empty() {
        return Ok(Vec::new());
    }
    split_items(inner)?.into_iter().map(parse_string).collect()
}

fn decode_basic(inner: &str) -> Result<String, String> {
    let mut decoded = String::with_capacity(inner.len());
    let mut characters = inner.chars();
    while let Some(character) = characters.next() {
        match character {
            '"' => return Err("an unescaped `\"` inside a string".to_string()),
            '\\' => push_escape(&mut decoded, &mut characters)?,
            plain => push_plain(&mut decoded, plain)?,
        }
    }
    Ok(decoded)
}

/// A raw character: TOML forbids C0 controls and DEL, but allows TAB and C1.
fn push_plain(decoded: &mut String, character: char) -> Result<(), String> {
    if matches!(character, '\u{0}'..='\u{8}' | '\u{a}'..='\u{1f}' | '\u{7f}') {
        let code = u32::from(character);
        return Err(format!("a raw control character U+{code:04X} in a string"));
    }
    decoded.push(character);
    Ok(())
}

fn push_escape(decoded: &mut String, characters: &mut std::str::Chars<'_>) -> Result<(), String> {
    let escape = characters
        .next()
        .ok_or_else(|| "a string ends in an unfinished escape".to_string())?;
    match escape {
        'u' => decoded.push(hex_escape(characters, 4)?),
        'U' => decoded.push(hex_escape(characters, 8)?),
        simple => decoded.push(simple_escape(simple)?),
    }
    Ok(())
}

fn simple_escape(escape: char) -> Result<char, String> {
    match escape {
        '"' => Ok('"'),
        '\\' => Ok('\\'),
        'b' => Ok('\u{8}'),
        'f' => Ok('\u{c}'),
        'n' => Ok('\n'),
        'r' => Ok('\r'),
        't' => Ok('\t'),
        other => Err(format!("unsupported escape `\\{other}` in a string")),
    }
}

fn hex_escape(characters: &mut std::str::Chars<'_>, digits: usize) -> Result<char, String> {
    let mut value = 0_u32;
    for _ in 0..digits {
        let digit = characters
            .next()
            .and_then(|character| character.to_digit(16))
            .ok_or_else(|| "an escape ends in unfinished hex digits".to_string())?;
        value = value * 16 + digit;
    }
    char::from_u32(value).ok_or_else(|| format!("`\\u{value:X}` is not a scalar value"))
}

#[cfg(test)]
mod tests {
    use super::super::{Dependency, ProjectConfig};
    use super::{parse_list, parse_string, split_items, strip_comment};
    use std::path::Path;

    #[test]
    fn comments_ignore_hash_inside_strings() {
        assert_eq!(
            strip_comment(r#"name = "keep # this" # note"#),
            r#"name = "keep # this" "#
        );
        assert_eq!(strip_comment("[project] # the section"), "[project] ");
        assert_eq!(
            strip_comment(r#""escaped \" # still"#),
            r#""escaped \" # still"#
        );
    }

    #[test]
    fn separators_ignore_commas_inside_strings() {
        assert_eq!(split_items(r#""a,b", c"#), Ok(vec![r#""a,b""#, "c"]));
        assert!(split_items(r#""unterminated"#).is_err());
    }

    /// The dependencies a manifest declaring `entries` under `[dependencies]` loads.
    fn dependencies(entries: &str) -> Result<Vec<Dependency>, String> {
        let text = format!("[dependencies]\n{entries}\n");
        ProjectConfig::parse(&text, Path::new("/tmp/app/osprey.toml"))
            .map(|config| config.dependencies)
            .map_err(|errors| format!("{errors:?}"))
    }

    #[test]
    fn inline_tables_keep_arrays_and_nested_tables_whole() {
        // #599: a comma inside `[…]` or `{…}` never ends a field of the table around it.
        for value in [
            "[]",
            r#"["io/files"]"#,
            r#"["io/files", "io/terminal"]"#,
            r#"["a", "b", "c", "d",]"#,
            r#"[["a", "b"], ["c"], []]"#,
            r#"["a]", "b[", "{c", "d}", "e,f", "g = h"]"#,
            r#"{ read = ["a", "b"], write = { deep = ["c", "d"] } }"#,
            r#"[{ name = "a", on = ["b", "c"] }, { name = "d" }]"#,
        ] {
            let fields = [
                format!("epoch = 1, capabilities = {value}"),
                format!("capabilities = {value}, path = \"../pkg\""),
                format!("path = \"../pkg\", capabilities = {value}"),
            ];
            for (field, path) in fields.iter().zip([None, Some("../pkg"), Some("../pkg")]) {
                let expected = Ok(vec![Dependency {
                    name: "@o/p".to_string(),
                    path: path.map(Into::into),
                }]);
                let inline = dependencies(&format!("\"@o/p\" = {{ {field} }}"));
                assert_eq!(inline, expected, "{field}");
            }
            let table = dependencies(&format!(
                "[dependencies.\"@o/p\"]\ncapabilities = {value}\npath = \"../pkg\""
            ));
            let paths = table.map(|all| all.into_iter().map(|d| d.path).collect::<Vec<_>>());
            assert_eq!(paths, Ok(vec![Some("../pkg".into())]), "{value}");
        }
    }

    #[test]
    fn literal_strings_hide_every_separator_and_keep_backslashes() {
        // #610: a TOML literal string ends at the next `'`, and nothing inside it is syntax.
        for inner in [
            "a,b", "a]", "[a", "a}", "{a", "a#b", "a=b", "a\"b", r"a\b", r"a\", "é", "",
        ] {
            let text = inner.to_string();
            assert_eq!(parse_string(&format!("'{inner}'")), Ok(text.clone()));
            let list = format!("[ '{inner}', \"it's\", '{inner}' ] # it's a note");
            let expected = Ok(vec![text.clone(), "it's".to_string(), text.clone()]);
            assert_eq!(parse_list(strip_comment(&list).trim()), expected, "{list}");
            let manifest = format!(
                "[project]\nname = '{inner}' # it's\nsource_roots = ['src', '{inner}']\n\
                 [dependencies]\n'@o/p' = {{ x = '{inner}', y = ['{inner}'], 'path' = '{inner}' }}\n"
            );
            let config = ProjectConfig::parse(&manifest, Path::new("/tmp/app/osprey.toml"))
                .unwrap_or_else(|errors| panic!("{manifest}: {errors:?}"));
            assert_eq!(config.name, text);
            assert_eq!(config.source_roots, [Path::new("src"), Path::new(inner)]);
            let dependency = Dependency {
                name: "@o/p".to_string(),
                path: Some(inner.into()),
            };
            assert_eq!(config.dependencies, [dependency], "{manifest}");
        }
    }

    #[test]
    fn malformed_literal_strings_are_refused() {
        for bad in [
            "'",
            "'a",
            "a'",
            "'a\"",
            "\"a'",
            "'a'b'",
            "'a\u{1}'",
            "'a\u{7f}'",
        ] {
            assert!(parse_string(bad).is_err(), "{bad:?} must be refused");
        }
        for open in ["{ x = 'a }", "{ x = 'a, path = '../p' }", "{ x = [ 'a ] }"] {
            let refused = dependencies(&format!("\"@o/p\" = {open}"));
            assert!(refused.is_err(), "{open}: {refused:?}");
        }
    }

    #[test]
    fn unbalanced_brackets_in_an_inline_table_are_refused() {
        for (value, reason) in [
            (r#"["a", "b""#, "`[` is never closed"),
            (r"{ a = 1, b = 2", "`{` is never closed"),
            (r#""a"]"#, "`]` closes nothing"),
            (r#"["a", "b"}"#, "`}` does not close `[`"),
            (r#"["a", "b]"#, "unterminated"),
        ] {
            let entry = format!("\"@o/p\" = {{ capabilities = {value} }}");
            let refused = dependencies(&entry).expect_err("an unbalanced value");
            assert!(refused.contains(reason), "{entry}: {refused}");
        }
        let missing = dependencies(r#""@o/p" = { capabilities = ["a", "b"], min_release }"#);
        let refused = missing.expect_err("a field without `=`");
        assert!(refused.contains("got `min_release`"), "{refused}");
    }

    #[test]
    fn refuses_raw_c0_controls_and_del_but_keeps_tab_and_c1() {
        for raw in ["\u{1}", "\u{7f}"] {
            let quoted = format!("\"{raw}\"");
            assert!(
                parse_string(&quoted).is_err(),
                "raw {raw:?} must be refused"
            );
        }
        for allowed in ["\t", "\u{85}"] {
            let quoted = format!("\"{allowed}\"");
            assert!(
                parse_string(&quoted).is_ok(),
                "raw {allowed:?} must stay legal"
            );
        }
    }

    #[test]
    fn decodes_every_supported_escape_and_rejects_the_rest() {
        let decoded = parse_string(r#""a\\b\"c\td\u0041\U0001F600""#);
        let expected = Ok("a\\b\"c\tdA\u{1F600}".to_string());
        assert_eq!(decoded, expected);
        for bad in [r#""\q""#, r#""\u00""#, r#""\uD800""#, r#""a\""#] {
            assert!(parse_string(bad).is_err(), "{bad} must be refused");
        }
    }

    #[test]
    fn an_empty_list_is_an_empty_vec() {
        assert_eq!(parse_list("[]"), Ok(Vec::new()));
        assert_eq!(parse_list("[   ]"), Ok(Vec::new()));
    }

    #[test]
    fn an_unescaped_interior_quote_is_refused() {
        let refused = parse_string(r#""a"b""#);
        assert_eq!(
            refused,
            Err("an unescaped `\"` inside a string".to_string())
        );
    }

    #[test]
    fn decodes_the_four_letter_escapes() {
        let decoded = parse_string(r#""a\bb\fc\nd\re\tf""#);
        assert_eq!(decoded, Ok("a\u{8}b\u{c}c\nd\re\tf".to_string()));
    }

    #[test]
    fn lists_keep_commas_and_hashes_inside_items() {
        let list = parse_list(r#"["comma,inside", "hash#inside"]"#);
        assert_eq!(
            list,
            Ok(vec!["comma,inside".to_string(), "hash#inside".to_string()])
        );
    }
}
