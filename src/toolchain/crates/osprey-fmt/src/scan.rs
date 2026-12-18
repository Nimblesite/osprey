//! The shared, flavor-neutral line scanner.
//!
//! Both formatters reindent a file line-by-line. To do that safely they must
//! understand *where the code is*: string literals (including `${…}`
//! interpolation, which may itself contain nested strings and braces) and `//`
//! line comments are copied verbatim, while runs of interior whitespace between
//! real tokens collapse to a single space. The scanner never inserts or deletes
//! a token — it only normalises whitespace and measures bracket nesting — so the
//! reparse guard in [`crate::format_source`] can prove the result is equivalent.

/// One physical source line, scanned into the facts a reindenter needs.
#[derive(Debug, Clone)]
pub(crate) struct Line {
    /// The line's content with the leading indent removed, interior whitespace
    /// collapsed to single spaces, and trailing whitespace trimmed.
    pub content: String,
    /// Net change in `{}`/`()`/`[]` nesting over the line (opens minus closes),
    /// counting only brackets outside strings and comments.
    pub open_delta: i32,
    /// How many closing brackets the content opens with (a line that *starts* by
    /// closing a block dedents itself by this many levels).
    pub leading_closers: i32,
    /// Whether the line ends inside an unterminated string literal, so the
    /// following physical line is part of that literal's *value*.
    pub open_string: bool,
}

impl Line {
    /// Whether the line carries no code (empty after normalisation).
    pub(crate) fn is_blank(&self) -> bool {
        self.content.is_empty()
    }
}

/// Scan one raw line (a trailing `\r` is treated as part of the line ending).
#[cfg(test)]
pub(crate) fn scan_line(raw: &str) -> Line {
    scan_in(raw, &mut Comments::none())
}

/// Whether the flavor has nesting `(* … *)` block comments, and how deeply the
/// scan currently sits inside them. Their text is not code: a `"` or `//` in
/// one opens no string and no line comment.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Comments {
    nesting: bool,
    depth: u32,
}

impl Comments {
    /// A flavor with no block comments (Default).
    pub(crate) const fn none() -> Self {
        Self {
            nesting: false,
            depth: 0,
        }
    }

    /// The ML flavor's nesting `(* … *)` comments, starting outside any.
    pub(crate) const fn ml() -> Self {
        Self {
            nesting: true,
            depth: 0,
        }
    }

    // The depth change at `chars[i]`: an opener or closer of a block comment.
    fn step(&mut self, chars: &[char], i: usize) {
        let pair = (chars.get(i).copied(), chars.get(i + 1).copied());
        if !self.nesting {
            return;
        }
        match pair {
            (Some('('), Some('*')) => self.depth = self.depth.saturating_add(1),
            (Some('*'), Some(')')) if self.depth > 0 => self.depth -= 1,
            _ => {}
        }
    }
}

// One raw line scanned with `comments` carried in from the lines before it.
fn scan_in(raw: &str, comments: &mut Comments) -> Line {
    let chars: Vec<char> = raw.trim_end_matches('\r').chars().collect();
    let leading_ws = chars
        .iter()
        .take_while(|c| **c == ' ' || **c == '\t')
        .count();
    let (content, open_delta, open_string) =
        normalize(chars.get(leading_ws..).unwrap_or_default(), comments);
    let leading_closers = content
        .chars()
        .take_while(|c| matches!(c, '}' | ')' | ']'))
        .count();
    Line {
        content,
        open_delta,
        leading_closers: i32::try_from(leading_closers).unwrap_or(0),
        open_string,
    }
}

/// Scan a whole source into logical lines, **merging** the physical lines a
/// string literal spans into one.
///
/// A newline written inside `"…"` is part of a value, not of the layout, so it
/// must survive reformatting byte for byte. Scanning line by line cannot see
/// that: the continuation lines look like code and get reindented and
/// whitespace-collapsed, silently rewriting what the program prints. Merging
/// makes the reindenter blind to the literal — the whole thing moves as one
/// unit and only the line that opens it is indented.
pub(crate) fn scan_source(src: &str, comments: Comments) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut open: Option<String> = None;
    let mut before = comments;
    for raw in src.split('\n') {
        let merged = match open.take() {
            Some(previous) => previous + "\n" + raw,
            None => raw.to_owned(),
        };
        // A merged literal is rescanned whole, from the comment depth it began at.
        let mut after = before;
        let line = scan_in(&merged, &mut after);
        if line.open_string {
            open = Some(merged);
        } else {
            lines.push(line);
            before = after;
        }
    }
    // Unterminated at end of input: the source does not parse, so the guard in
    // `format_source` has already rejected it. Emit it rather than drop it.
    lines.extend(open.as_deref().map(|text| scan_in(text, &mut before)));
    lines
}

/// Normalise the post-indent part of a line: collapse interior whitespace,
/// trim the end, copy strings/comments verbatim, and tally bracket nesting.
fn normalize(chars: &[char], comments: &mut Comments) -> (String, i32, bool) {
    let mut out = String::with_capacity(chars.len());
    let mut delta = 0i32;
    let mut i = 0;
    let mut open_string = false;
    while let Some(&c) = chars.get(i) {
        let commented = comments.depth > 0;
        comments.step(chars, i);
        if !commented && c == '/' && chars.get(i + 1) == Some(&'/') {
            out.extend(chars.get(i..).unwrap_or_default());
            break;
        }
        if c == '"' && !commented {
            let (next, terminated) = copy_string(chars, i, &mut out);
            i = next;
            open_string = !terminated;
        } else if c == ' ' || c == '\t' {
            out.push(' ');
            i += chars
                .iter()
                .skip(i)
                .take_while(|x| **x == ' ' || **x == '\t')
                .count();
        } else if !commented && is_arrow(chars, i) {
            i = spaced_arrow(chars, i, &mut out);
        } else {
            delta += bracket_delta(c);
            out.push(c);
            i += 1;
        }
    }
    // A line that ends inside a literal keeps its trailing spaces: they are
    // part of the value, not layout.
    let content = if open_string {
        out
    } else {
        out.trim_end().to_string()
    };
    (content, delta, open_string)
}

/// Characters that, before `=>`, make it part of a longer operator.
const OPERATOR_CHARS: &str = "=<>!:-+*/%&|^~";

/// Whether a match arm's or lambda's `=>` starts at `i`; the empty map `[=>]` is not one.
fn is_arrow(chars: &[char], i: usize) -> bool {
    let empty_map = i
        .checked_sub(1)
        .and_then(|before| chars.get(before))
        .is_some_and(|c| *c == '[')
        && chars.get(i + 2) == Some(&']');
    !empty_map
        && chars.get(i) == Some(&'=')
        && chars.get(i + 1) == Some(&'>')
        && !i
            .checked_sub(1)
            .and_then(|before| chars.get(before))
            .is_some_and(|c| OPERATOR_CHARS.contains(*c))
        && !chars
            .get(i + 2)
            .is_some_and(|c| OPERATOR_CHARS.contains(*c))
}

/// Copy the `=>` at `i` with one space on each side (#607); answers the index after it.
fn spaced_arrow(chars: &[char], i: usize, out: &mut String) -> usize {
    if !out.is_empty() && !out.ends_with(' ') {
        out.push(' ');
    }
    out.push_str("=>");
    if chars.get(i + 2).is_some_and(|c| *c != ' ' && *c != '\t') {
        out.push(' ');
    }
    i + 2
}

/// The nesting contribution of a single character: `+1` to open a block-forming
/// bracket, `-1` to close one, `0` otherwise. Angle brackets are deliberately
/// excluded — `<`/`>` are comparison operators far more often than generics.
fn bracket_delta(c: char) -> i32 {
    match c {
        '{' | '(' | '[' => 1,
        '}' | ')' | ']' => -1,
        _ => 0,
    }
}

/// Copy a string literal verbatim starting at the opening quote `chars[start]`,
/// returning the index just past the closing quote and whether that quote was
/// found. Escapes are preserved and `${…}` interpolation is delegated.
///
/// An unterminated literal is not an error here: the input may simply be one
/// physical line of a literal that spans several ([`scan_source`]).
fn copy_string(chars: &[char], start: usize, out: &mut String) -> (usize, bool) {
    out.push('"');
    let mut i = start + 1;
    while let Some(&c) = chars.get(i) {
        match c {
            '\\' => {
                out.push('\\');
                if let Some(&next) = chars.get(i + 1) {
                    out.push(next);
                }
                i += 2;
            }
            '"' => {
                out.push('"');
                return (i + 1, true);
            }
            '$' if chars.get(i + 1) == Some(&'{') => {
                let (next, closed) = copy_interpolation(chars, i, out);
                i = next;
                if !closed {
                    return (i, false);
                }
            }
            other => {
                out.push(other);
                i += 1;
            }
        }
    }
    (i, false)
}

/// Copy a `${…}` interpolation verbatim starting at the `$` (`chars[start]`),
/// honouring nested braces and nested strings so the matching `}` is found even
/// inside an embedded string. Returns the index just past that `}` and whether
/// it was found — an interpolation left open at end of input means the
/// enclosing literal is still open too.
fn copy_interpolation(chars: &[char], start: usize, out: &mut String) -> (usize, bool) {
    out.push('$');
    out.push('{');
    let mut i = start + 2;
    let mut depth = 1i32;
    while depth > 0 {
        match chars.get(i) {
            None => return (i, false),
            Some('"') => {
                let (next, terminated) = copy_string(chars, i, out);
                i = next;
                if !terminated {
                    return (i, false);
                }
            }
            Some(&c) => {
                depth += bracket_delta_brace(c);
                out.push(c);
                i += 1;
            }
        }
    }
    (i, true)
}

/// Like [`bracket_delta`] but only braces matter when tracking interpolation
/// depth — parentheses and indexing inside `${…}` never close the interpolation.
fn bracket_delta_brace(c: char) -> i32 {
    match c {
        '{' => 1,
        '}' => -1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapses_interior_whitespace_and_trims_ends() {
        let line = scan_line("    let   x =    1   ");
        assert_eq!(line.content, "let x = 1");
        assert_eq!(line.open_delta, 0);
    }

    #[test]
    fn counts_block_brackets_outside_strings() {
        let open = scan_line("fn main() = {");
        assert_eq!(open.open_delta, 1);
        assert_eq!(open.leading_closers, 0);
        let close = scan_line("}");
        assert_eq!(close.open_delta, -1);
        assert_eq!(close.leading_closers, 1);
    }

    #[test]
    fn strings_and_comments_are_copied_verbatim() {
        // The `{`/`}` and `//` inside the string must not move brackets, and the
        // double spaces inside the literal must survive.
        let line = scan_line(r#"print("a  {b}  // not a comment")"#);
        assert_eq!(line.content, r#"print("a  {b}  // not a comment")"#);
        assert_eq!(line.open_delta, 0);
    }

    #[test]
    fn interpolation_with_nested_string_and_braces_is_balanced() {
        let line = scan_line(r#"print("v=${ f("}") } end")"#);
        // The `}` inside the nested string does not close the interpolation, and
        // the whole literal is preserved untouched.
        assert_eq!(line.content, r#"print("v=${ f("}") } end")"#);
        assert_eq!(line.open_delta, 0);
    }

    #[test]
    fn trailing_comment_keeps_its_spacing() {
        let line = scan_line("x = 1   // note   with   spaces");
        assert_eq!(line.content, "x = 1 // note   with   spaces");
    }

    #[test]
    fn a_string_that_spans_lines_becomes_one_logical_line() {
        // Two physical lines, one literal: the newline and the interior double
        // spaces belong to the value, so they survive scanning untouched, and
        // the code after the closing quote is normalised as usual.
        let lines = scan_source("print(\"a  b\nc  d\")   \nx = 1\n", Comments::none());
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(
            lines.first().map(|l| l.content.as_str()),
            Some("print(\"a  b\nc  d\")")
        );
        assert_eq!(lines.first().map(|l| l.open_delta), Some(0));
        assert_eq!(lines.get(1).map(|l| l.content.as_str()), Some("x = 1"));
    }

    #[test]
    fn an_interpolation_left_open_at_the_line_end_keeps_the_literal_open() {
        // `"${` with no closing brace means the literal continues: the next
        // physical line is still inside it.
        let lines = scan_source("print(\"v=${ f(\nx) } end\")\n", Comments::none());
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(
            lines.first().map(|l| l.content.as_str()),
            Some("print(\"v=${ f(\nx) } end\")")
        );
    }

    #[test]
    fn a_single_line_string_does_not_open_one() {
        assert!(!scan_line(r#"print("a")"#).open_string);
        assert!(scan_line(r#"print("a"#).open_string);
    }

    #[test]
    fn a_quote_inside_an_ml_block_comment_opens_no_string() {
        // The unmatched `"` and the `//` are comment text, so
        // every physical line stays its own logical line, and nesting is honoured.
        let src = "(** adds that \"open\n    and // more (* nested *) text *)\nx = 1\n";
        let lines = scan_source(src, Comments::ml());
        assert_eq!(lines.len(), 4, "{lines:?}");
        assert!(lines.iter().all(|l| !l.open_string), "{lines:?}");
        assert_eq!(
            lines.get(1).map(|l| l.content.as_str()),
            Some("and // more (* nested *) text *)")
        );
        assert_eq!(lines.get(2).map(|l| l.content.as_str()), Some("x = 1"));
        // Default has no block comments: the same quote opens a literal there.
        assert_eq!(scan_source(src, Comments::none()).len(), 1);
    }

    #[test]
    fn blank_and_comment_classification() {
        assert!(scan_line("    ").is_blank());
        assert_eq!(scan_line("   // hi").content, "// hi");
        assert_eq!(scan_line("x // hi").content, "x // hi");
    }
}
