//! [PROOF-COVERAGE-C] Function definitions in C source. Comments, string and
//! character literals and preprocessor lines are blanked first (newlines kept,
//! so line numbers hold); then every `{` at file scope whose head ends in a
//! parameter list and holds no `=` opens a function body.

use crate::report::code_lines;

/// One C function definition.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Definition {
    /// The function's name.
    pub name: String,
    /// Code lines from its signature to its closing brace.
    pub lines: u64,
    /// Its parameters as they are declared (`int64_t a`); none for `(void)`.
    pub params: Vec<String>,
}

/// The parameters of a macro or of a function that returns a function pointer:
/// no input covers them, so no theorem settles either.
const UNKNOWN: &str = "*";

#[derive(Clone, Copy, PartialEq, Eq)]
enum Lexeme {
    Code,
    LineComment,
    BlockComment,
    Quoted(char),
    Directive,
}

/// Every name that C source calls, or passes to a macro as a call: an identifier
/// with an opening parenthesis after it, outside comments and literals.
#[must_use]
pub fn calls(source: &str) -> Vec<String> {
    let sites = call_sites(&sanitize(source)).into_iter();
    sites.map(|(_, name)| name).collect()
}

/// Every call in sanitized source: where its parenthesis opens, and the name before it.
#[must_use]
pub(crate) fn call_sites(clean: &str) -> Vec<(usize, String)> {
    let opened = clean.match_indices('(');
    opened
        .filter_map(|(open, _)| Some((open, identifier_before(clean, open)?)))
        .collect()
}

/// The source with comments, literals and preprocessor lines blanked.
#[must_use]
pub fn sanitize(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let mut state = Lexeme::Code;
    let mut chars = source.chars().peekable();
    let mut line_start = true;
    while let Some(c) = chars.next() {
        let next = chars.peek().copied();
        let (kept, after) = step(state, c, next, line_start);
        out.push(kept);
        if pairs(state, c, next) && chars.next().is_some() {
            out.push(blank(next));
        }
        line_start = c == '\n' || (line_start && c.is_whitespace());
        state = after;
    }
    out
}

fn blank(c: Option<char>) -> char {
    if c == Some('\n') {
        '\n'
    } else {
        ' '
    }
}

/// Whether `c` and `next` form one two-character token: a literal's escape,
/// a comment delimiter or a directive's line continuation.
fn pairs(state: Lexeme, c: char, next: Option<char>) -> bool {
    match state {
        Lexeme::Quoted(_) | Lexeme::Directive => c == '\\' && next.is_some(),
        Lexeme::BlockComment => c == '*' && next == Some('/'),
        Lexeme::Code => c == '/' && matches!(next, Some('/' | '*')),
        Lexeme::LineComment => false,
    }
}

/// The character to keep for `c` and the state after it.
fn step(state: Lexeme, c: char, next: Option<char>, line_start: bool) -> (char, Lexeme) {
    let blanked = blank(Some(c));
    let ends_line = |kept: Lexeme| if c == '\n' { Lexeme::Code } else { kept };
    match state {
        Lexeme::Code => match (c, next) {
            ('/', Some('/')) => (' ', Lexeme::LineComment),
            ('/', Some('*')) => (' ', Lexeme::BlockComment),
            ('"' | '\'', _) => (' ', Lexeme::Quoted(c)),
            ('#', _) if line_start => (' ', Lexeme::Directive),
            _ => (c, Lexeme::Code),
        },
        Lexeme::BlockComment if c == '*' && next == Some('/') => (' ', Lexeme::Code),
        Lexeme::Quoted(quote) if c == quote => (' ', Lexeme::Code),
        Lexeme::BlockComment => (blanked, state),
        Lexeme::LineComment | Lexeme::Quoted(_) | Lexeme::Directive => (blanked, ends_line(state)),
    }
}

/// Every function defined in `source`, in order, then every macro whose
/// definition holds a braced body (code that expands into functions or
/// statements), named `#define NAME`.
#[must_use]
pub fn definitions(source: &str) -> Vec<Definition> {
    let mut found = functions(source);
    found.extend(code_macros(source));
    found
}

/// Each `#define` whose body, over its continuation lines, holds a `{`.
fn code_macros(source: &str) -> Vec<Definition> {
    let mut found = Vec::new();
    let mut lines = source.lines();
    while let Some(line) = lines.next() {
        let Some(name) = macro_name(line) else {
            continue;
        };
        let mut body = vec![line];
        while body.last().is_some_and(|l| l.trim_end().ends_with('\\')) {
            let Some(next) = lines.next() else { break };
            body.push(next);
        }
        if body.iter().any(|l| l.contains('{')) {
            let text = sanitize(
                &body
                    .iter()
                    .map(|l| l.trim_end_matches('\\').replacen('#', " ", 1))
                    .collect::<Vec<_>>()
                    .join("\n"),
            );
            found.push(Definition {
                name: format!("#define {name}"),
                lines: code_lines(text.lines()),
                params: vec![UNKNOWN.to_owned()],
            });
        }
    }
    found
}

fn macro_name(line: &str) -> Option<&str> {
    let rest = line
        .trim_start()
        .strip_prefix('#')?
        .trim_start()
        .strip_prefix("define")?;
    let name = rest
        .trim_start()
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .next()?;
    (!name.is_empty() && rest.starts_with(char::is_whitespace)).then_some(name)
}

/// Every function defined in `source`, in order.
fn functions(source: &str) -> Vec<Definition> {
    let clean = sanitize(source);
    let mut found = Vec::new();
    let mut head = String::new();
    let mut head_start = 0;
    let mut depth = 0_usize;
    let mut open: Option<(Head, usize)> = None;
    for (offset, c) in clean.char_indices() {
        if depth == 0 && head.trim().is_empty() && !c.is_whitespace() {
            head_start = offset;
        }
        match c {
            '{' if depth == 0 => {
                open = declared(&head).map(|function| (function, head_start));
                depth = 1;
            }
            '{' => depth = depth.saturating_add(1),
            '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    head.clear();
                    found.extend(
                        open.take()
                            .map(|(function, start)| close(&clean, function, start, offset)),
                    );
                }
            }
            ';' if depth == 0 => head.clear(),
            _ if depth == 0 => head.push(c),
            _ => {}
        }
    }
    found
}

/// A function's name and its parameters.
type Head = (String, Vec<String>);

fn close(clean: &str, (name, params): Head, start: usize, end: usize) -> Definition {
    let body = clean
        .get(line_start(clean, start)..=end)
        .unwrap_or_default();
    Definition {
        name,
        lines: code_lines(body.lines()),
        params,
    }
}

fn line_start(text: &str, offset: usize) -> usize {
    text.get(..offset)
        .and_then(|before| before.rfind('\n'))
        .map_or(0, |n| n.saturating_add(1))
}

/// The function a file-scope head declares: the identifier before its last
/// parenthesised group that is not an attribute, when the head ends in that
/// group (or in attribute macros after it) and assigns nothing.
fn declared(head: &str) -> Option<Head> {
    if head.contains('=') {
        return None;
    }
    let groups = paren_groups(head)?;
    let trailing_ok = groups.last().is_some_and(|&(_, close)| {
        head.get(close..).is_some_and(|rest| {
            rest.chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c.is_whitespace())
        })
    });
    if !trailing_ok {
        return None;
    }
    groups.iter().rev().find_map(|&(open, close)| {
        let group = head.get(open..close)?;
        let (name, params) = match pointer_declarator(group) {
            Some(name) => (name, vec![UNKNOWN.to_owned()]),
            None => (identifier_before(head, open)?, parameters(group)),
        };
        (!matches!(name.as_str(), "__attribute__" | "__declspec" | "__asm__"))
            .then_some((name, params))
    })
}

/// The parameters in `(int64_t a, bool b)`; none in `()` and `(void)`. A
/// parameter that holds a comma of its own is split, and neither part of a
/// function pointer reads as an integer.
fn parameters(group: &str) -> Vec<String> {
    let inner = group.trim_start_matches('(').trim_end_matches(')').trim();
    if inner.is_empty() || inner == "void" {
        return Vec::new();
    }
    inner.split(',').map(|p| p.trim().to_owned()).collect()
}

/// The name inside a declarator group such as `(*pick(void))`, the shape of a
/// function that returns a function pointer.
fn pointer_declarator(group: &str) -> Option<String> {
    let inner = group
        .strip_prefix('(')?
        .trim_start()
        .strip_prefix('*')?
        .trim_start_matches(|c: char| c == '*' || c.is_whitespace());
    let end = inner.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))?;
    let name = inner.get(..end)?;
    (!name.is_empty() && inner.get(end..)?.trim_start().starts_with('(')).then(|| name.to_owned())
}

/// The byte ranges `(open, one past close)` of each depth-0 `( ... )` group,
/// or `None` when the parentheses do not balance.
fn paren_groups(head: &str) -> Option<Vec<(usize, usize)>> {
    let mut groups = Vec::new();
    let mut depth = 0_usize;
    let mut start = 0;
    for (offset, c) in head.char_indices() {
        if c == '(' {
            if depth == 0 {
                start = offset;
            }
            depth = depth.saturating_add(1);
        } else if c == ')' {
            depth = depth.checked_sub(1)?;
            if depth == 0 {
                groups.push((start, offset.saturating_add(1)));
            }
        }
    }
    (depth == 0).then_some(groups)
}

fn identifier_before(head: &str, open: usize) -> Option<String> {
    let before = head.get(..open)?.trim_end();
    let start = before
        .rfind(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
        .map_or(0, |n| n.saturating_add(1));
    let name = before.get(start..)?;
    let is_identifier = name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_');
    is_identifier.then(|| name.to_owned())
}
