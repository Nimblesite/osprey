//! Tokens of one line of the lowered IR.

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Token {
    /// `%name`.
    Local(String),
    /// `@name`.
    Global(String),
    /// A keyword, type name or label.
    Word(String),
    /// A number, kept as written.
    Number(String),
    /// The bytes of a `c"..."` constant.
    Bytes(Vec<u8>),
    /// One punctuation character.
    Punct(char),
    /// `...`.
    Ellipsis,
}

fn is_name(c: char) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '$' | '-')
}

/// The name after a `%` or `@` sigil, quoted or bare, and the rest of the line.
fn name(rest: &str) -> (String, &str) {
    if let Some(quoted) = rest.strip_prefix('"') {
        let end = quoted.find('"').unwrap_or(quoted.len());
        let after = quoted.get(end + 1..).unwrap_or("");
        return (quoted.get(..end).unwrap_or("").to_string(), after);
    }
    let end = rest.find(|c| !is_name(c)).unwrap_or(rest.len());
    (
        rest.get(..end).unwrap_or("").to_string(),
        rest.get(end..).unwrap_or(""),
    )
}

/// The bytes of a `c"..."` body, where `\\XX` is a hex byte, and the rest;
/// a malformed escape or a missing closing quote is an error naming it.
fn bytes(body: &str) -> Result<(Vec<u8>, &str), String> {
    let raw = body.as_bytes();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(&byte) = raw.get(at) {
        if byte == b'"' {
            return Ok((out, body.get(at + 1..).unwrap_or("")));
        }
        if byte != b'\\' {
            out.push(byte);
            at += 1;
            continue;
        }
        let digits = body.get(at + 1..at + 3).unwrap_or("");
        let hex = u8::from_str_radix(digits, 16)
            .map_err(|e| format!("the string escape `\\{digits}` is not two hex digits: {e}"))?;
        out.push(hex);
        at += 3;
    }
    Err(format!("the string `c\"{body}` has no closing quote"))
}

fn word(rest: &str) -> (&str, &str) {
    let end = rest
        .find(|c: char| !(is_name(c) || c == '+'))
        .unwrap_or(rest.len());
    (rest.get(..end).unwrap_or(""), rest.get(end..).unwrap_or(""))
}

fn starts_number(rest: &str) -> bool {
    let mut chars = rest.chars();
    match chars.next() {
        Some(first) if first.is_ascii_digit() => true,
        Some('-') => chars.next().is_some_and(|c| c.is_ascii_digit()),
        _ => false,
    }
}

/// One token and the rest of the line, or `None` at the end or at a comment.
fn next(rest: &str) -> Result<Option<(Token, &str)>, String> {
    let rest = rest.trim_start();
    let Some(first) = rest.chars().next().filter(|c| *c != ';') else {
        return Ok(None);
    };
    let tail = rest.get(first.len_utf8()..).unwrap_or("");
    if let Some(after) = rest.strip_prefix("...") {
        return Ok(Some((Token::Ellipsis, after)));
    }
    if let Some(body) = rest.strip_prefix("c\"") {
        let (value, after) = bytes(body)?;
        return Ok(Some((Token::Bytes(value), after)));
    }
    Ok(Some(match first {
        '%' | '@' => {
            let (text, after) = name(tail);
            let token = if first == '%' {
                Token::Local(text)
            } else {
                Token::Global(text)
            };
            (token, after)
        }
        _ if starts_number(rest) => {
            let (text, after) = word(rest);
            (Token::Number(text.to_string()), after)
        }
        _ if is_name(first) || first == '!' || first == '#' || first == '"' => {
            let (text, after) = word(tail);
            (Token::Word(format!("{first}{text}")), after)
        }
        _ => (Token::Punct(first), tail),
    }))
}

/// Every token of `line` up to a comment.
pub(crate) fn tokens(line: &str) -> Result<Vec<Token>, String> {
    let mut out = Vec::new();
    let mut rest = line;
    while let Some((token, after)) = next(rest)? {
        out.push(token);
        rest = after;
    }
    Ok(out)
}
