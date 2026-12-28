//! Comment trivia of a source in any flavor ([VERIFY-EMBEDDING-AST]): every
//! comment with the position it starts at, so a reader of the canonical AST
//! can attach a comment to the node that follows it without scanning text.
//! String literals are skipped, `${…}` holes included, so a comment marker
//! inside a literal is never reported.

use crate::Flavor;
use osprey_ast::Position;

/// One comment as written, markers included.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    /// Where the comment starts: 1-based line, 0-based byte column.
    pub position: Position,
    /// The comment's text, from its opening marker to its end.
    pub text: String,
}

/// The lexical shape of one flavor's comments and strings.
struct Syntax {
    /// Marker that opens a comment running to the end of the line.
    line: &'static [u8],
    /// Opening and closing markers of a block comment, and whether it nests.
    block: Option<(&'static [u8], &'static [u8], bool)>,
    /// Bytes that open and close a string literal.
    quotes: &'static [u8],
    /// Quotes whose literal also has a tripled, multi-line form.
    tripled: &'static [u8],
    /// Quotes whose literal holds `${…}` code holes.
    holed: &'static [u8],
    /// Quotes whose literal ends with its line.
    one_line: &'static [u8],
    /// Whether `/…/` after an operator is a regular-expression literal.
    regex: bool,
    /// Whether an `r` before a quote makes the literal raw: no escapes, no holes.
    raw: bool,
    /// Whether a `\` outside a string escapes the byte after it, as in the
    /// Clojure character `\"`.
    escaped: bool,
}

/// Markers of a `/* … */` comment, which does not nest.
const C_BLOCK: Option<(&[u8], &[u8], bool)> = Some((b"/*", b"*/", false));

/// Markers of Dart's `/* … */` comment, which nests.
const DART_BLOCK: Option<(&[u8], &[u8], bool)> = Some((b"/*", b"*/", true));

/// Words after which a `/` opens a regular expression, not a division.
const BEFORE_REGEX: [&str; 12] = [
    "return", "typeof", "case", "in", "of", "void", "delete", "throw", "new", "yield", "await",
    "else",
];

/// Markers of a `(* … *)` comment, which nests.
const ML_BLOCK: Option<(&[u8], &[u8], bool)> = Some((b"(*", b"*)", true));

const fn shape(
    line: &'static [u8],
    block: Option<(&'static [u8], &'static [u8], bool)>,
    quotes: &'static [u8],
) -> Syntax {
    Syntax {
        line,
        block,
        quotes,
        tripled: b"",
        holed: b"",
        one_line: b"",
        regex: false,
        raw: false,
        escaped: false,
    }
}

const fn syntax(flavor: Flavor) -> Syntax {
    match flavor {
        Flavor::Default => Syntax {
            holed: b"\"",
            ..shape(b"//", None, b"\"")
        },
        Flavor::Ml => Syntax {
            holed: b"\"",
            ..shape(b"//", ML_BLOCK, b"\"")
        },
        Flavor::Python => Syntax {
            tripled: b"\"'",
            one_line: b"\"'",
            ..shape(b"#", None, b"\"'")
        },
        Flavor::TypeScript => Syntax {
            holed: b"`",
            one_line: b"\"'",
            regex: true,
            ..shape(b"//", C_BLOCK, b"\"'`")
        },
        Flavor::Dart => Syntax {
            tripled: b"\"'",
            holed: b"\"'",
            one_line: b"\"'",
            raw: true,
            ..shape(b"//", DART_BLOCK, b"\"'")
        },
        Flavor::Clojure => Syntax {
            escaped: true,
            ..shape(b";", None, b"\"")
        },
    }
}

/// Every comment of `source`, in source order.
#[must_use]
pub fn comments(source: &str, flavor: Flavor) -> Vec<Comment> {
    let scanner = scanned(source, flavor);
    let starts = line_starts(source.as_bytes());
    let located = |(from, to): (usize, usize)| {
        let text = source.get(from..to)?.trim_end_matches('\r').to_owned();
        Some(Comment {
            position: position(&starts, from)?,
            text,
        })
    };
    scanner.spans.into_iter().filter_map(located).collect()
}

/// Byte ranges of every comment and every string's literal text in `source`
/// (#604): the prose of a flavor without a syntax-tree prose reader.
pub(crate) fn prose_spans(source: &str, flavor: Flavor) -> Vec<std::ops::Range<usize>> {
    let scanner = scanned(source, flavor);
    scanner
        .spans
        .into_iter()
        .chain(scanner.texts)
        .map(|(from, to)| from..to)
        .collect()
}

fn scanned(source: &str, flavor: Flavor) -> Scanner<'_> {
    let mut scanner = Scanner {
        source,
        bytes: source.as_bytes(),
        at: 0,
        syntax: syntax(flavor),
        spans: Vec::new(),
        texts: Vec::new(),
    };
    scanner.code(false);
    scanner
}

fn line_starts(bytes: &[u8]) -> Vec<usize> {
    let breaks = bytes.iter().enumerate().filter(|(_, byte)| **byte == b'\n');
    std::iter::once(0)
        .chain(breaks.map(|(index, _)| index.saturating_add(1)))
        .collect()
}

fn position(starts: &[usize], offset: usize) -> Option<Position> {
    let line = starts.partition_point(|start| *start <= offset);
    let start = starts.get(line.checked_sub(1)?)?;
    Some(Position {
        line: u32::try_from(line).ok()?,
        column: u32::try_from(offset.checked_sub(*start)?).ok()?,
    })
}

struct Scanner<'a> {
    source: &'a str,
    bytes: &'a [u8],
    at: usize,
    syntax: Syntax,
    /// Byte range of each comment found.
    spans: Vec<(usize, usize)>,
    /// Byte range of each string's literal text, outside its `${…}` holes.
    texts: Vec<(usize, usize)>,
}

impl Scanner<'_> {
    fn starts(&self, marker: &[u8]) -> bool {
        !marker.is_empty()
            && self
                .bytes
                .get(self.at..)
                .is_some_and(|rest| rest.starts_with(marker))
    }

    fn step(&mut self, bytes: usize) {
        self.at = self.at.saturating_add(bytes).min(self.bytes.len());
    }

    /// Scan code to the end of the source, or — inside a string's `${…}`
    /// hole — to the `}` that closes it.
    fn code(&mut self, hole: bool) {
        let mut depth = 0_usize;
        while let Some(&byte) = self.bytes.get(self.at) {
            if self.starts(self.syntax.line) {
                self.line_comment();
            } else if self
                .syntax
                .block
                .is_some_and(|(open, _, _)| self.starts(open))
            {
                self.block_comment();
            } else if self.syntax.quotes.contains(&byte) {
                self.string(byte);
            } else if byte == b'/' && self.syntax.regex && self.after_operator() {
                self.regex();
            } else if hole && byte == b'}' && depth == 0 {
                return;
            } else if byte == b'\\' && self.syntax.escaped {
                self.step(1);
                self.step(self.char_width());
            } else {
                depth = nesting(depth, byte);
                self.step(1);
            }
        }
    }

    fn line_comment(&mut self) {
        let from = self.at;
        let rest = self.bytes.get(from..).unwrap_or_default();
        let length = rest
            .iter()
            .position(|byte| *byte == b'\n')
            .unwrap_or(rest.len());
        self.step(length);
        self.spans.push((from, self.at));
    }

    fn block_comment(&mut self) {
        let Some((open, close, nests)) = self.syntax.block else {
            return;
        };
        let from = self.at;
        let mut depth = 0_usize;
        while self.at < self.bytes.len() {
            if self.starts(close) {
                self.step(close.len());
                depth = depth.saturating_sub(1);
            } else if self.starts(open) && (nests || depth == 0) {
                self.step(open.len());
                depth = depth.saturating_add(1);
            } else {
                self.step(self.char_width());
            }
            if depth == 0 {
                break;
            }
        }
        self.spans.push((from, self.at));
    }

    /// Whether the code before the cursor ends in an operator, an opening
    /// bracket or a keyword: there a `/` opens a regular expression, where
    /// after a value it divides.
    fn after_operator(&self) -> bool {
        let before = self.code_before();
        let word = before
            .rsplit(|c: char| !(c.is_alphanumeric() || c == '_' || c == '$'))
            .next()
            .unwrap_or_default();
        if word.is_empty() {
            return !before.ends_with([')', ']', '}', '"', '\'', '`'])
                && !before.ends_with("++")
                && !before.ends_with("--");
        }
        BEFORE_REGEX.contains(&word)
    }

    /// The source before the cursor, without the comments and blanks it ends in.
    fn code_before(&self) -> &str {
        let mut before = self.source.get(..self.at).unwrap_or_default().trim_end();
        for (from, to) in self.spans.iter().rev() {
            if *to != before.len() {
                break;
            }
            before = before.get(..*from).unwrap_or_default().trim_end();
        }
        before
    }

    /// Whether the quote at the cursor follows an `r` that is a prefix, not
    /// the end of a name.
    fn raw(&self) -> bool {
        let before = self.bytes.get(..self.at).unwrap_or_default();
        let named = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_' || *byte == b'$';
        self.syntax.raw
            && before.last() == Some(&b'r')
            && !before.iter().rev().nth(1).is_some_and(named)
    }

    /// Step over a regular-expression literal: it ends at the first `/`
    /// outside a character class, or with its line.
    fn regex(&mut self) {
        self.step(1);
        let mut class = false;
        while let Some(&byte) = self.bytes.get(self.at) {
            match byte {
                b'\n' => return,
                b'/' if !class => return self.step(1),
                b'\\' => {
                    self.step(1);
                    if self.bytes.get(self.at) == Some(&b'\n') {
                        return;
                    }
                }
                b'[' => class = true,
                b']' => class = false,
                _ => {}
            }
            self.step(self.char_width());
        }
    }

    /// Bytes of the character at the cursor, so a step never splits one.
    fn char_width(&self) -> usize {
        self.source
            .get(self.at..)
            .and_then(|rest| rest.chars().next())
            .map_or(1, char::len_utf8)
    }

    fn string(&mut self, quote: u8) {
        let fence = [quote; 3];
        let raw = self.raw();
        let tripled = self.syntax.tripled.contains(&quote) && self.starts(&fence);
        let close: &[u8] = if tripled {
            &fence
        } else {
            fence.get(..1).unwrap_or_default()
        };
        self.step(close.len());
        let mut text = self.at;
        while let Some(&byte) = self.bytes.get(self.at) {
            if self.starts(close) {
                self.texts.push((text, self.at));
                return self.step(close.len());
            } else if byte == b'\n' && !tripled && self.syntax.one_line.contains(&quote) {
                break;
            } else if !raw && self.syntax.holed.contains(&quote) && self.starts(b"${") {
                self.texts.push((text, self.at));
                self.step(2);
                self.code(true);
                self.step(1);
                text = self.at;
            } else {
                self.step(if byte == b'\\' && !raw { 2 } else { 1 });
            }
        }
        // An unclosed string's text is prose up to where the scan stopped.
        self.texts.push((text, self.at));
    }
}

const fn nesting(depth: usize, byte: u8) -> usize {
    match byte {
        b'{' => depth.saturating_add(1),
        b'}' => depth.saturating_sub(1),
        _ => depth,
    }
}

#[cfg(test)]
mod tests {
    use super::{comments, Flavor};

    fn found(source: &str, flavor: Flavor) -> Vec<(u32, u32, String)> {
        comments(source, flavor)
            .into_iter()
            .map(|comment| (comment.position.line, comment.position.column, comment.text))
            .collect()
    }

    fn at(line: u32, column: u32, text: &str) -> (u32, u32, String) {
        (line, column, text.to_owned())
    }

    #[test]
    fn default_line_comments_carry_positions_and_skip_strings_and_holes() {
        let source = "// @requires n > 0\r\nfn f(n) = \"// no ${g(\"// nor }\")} // still\" // yes\n  /// doc é\nlet s = \"a\\\" // b\"\n";
        assert_eq!(
            found(source, Flavor::Default),
            vec![
                at(1, 0, "// @requires n > 0"),
                at(2, 44, "// yes"),
                at(3, 2, "/// doc é")
            ]
        );
        assert_eq!(found("", Flavor::Default), vec![]);
        assert_eq!(found("let x = 1", Flavor::Default), vec![]);
        assert_eq!(found("//", Flavor::Default), vec![at(1, 0, "//")]);
        assert_eq!(found("\"open // never closed", Flavor::Default), vec![]);
    }

    #[test]
    fn ml_block_comments_nest_and_hide_line_markers() {
        let source = "(* a (* b *) // c *) x = 1 // d\n(** doc *)\ny = \"(* s *)\"\n(* open";
        assert_eq!(
            found(source, Flavor::Ml),
            vec![
                at(1, 0, "(* a (* b *) // c *)"),
                at(1, 27, "// d"),
                at(2, 0, "(** doc *)"),
                at(4, 0, "(* open")
            ]
        );
    }

    #[test]
    fn python_hash_comments_skip_every_string_form() {
        let source = "# @requires n > 0\nx = '# no' + \"# no\"  # yes\ny = \"\"\"\n# inside\n\"\"\" # after\nz = 'open # lost\n# next\nq = a // b\n";
        assert_eq!(
            found(source, Flavor::Python),
            vec![
                at(1, 0, "# @requires n > 0"),
                at(2, 21, "# yes"),
                at(5, 4, "# after"),
                at(7, 0, "# next")
            ]
        );
    }

    #[test]
    fn typescript_and_dart_block_and_template_comments() {
        let source = "/* a\n b */ const s = `// no ${f(/* in */ '}')} // no`; // yes\nconst t = '/* no */';\n";
        let expected = vec![
            at(1, 0, "/* a\n b */"),
            at(2, 27, "/* in */"),
            at(2, 50, "// yes"),
        ];
        assert_eq!(found(source, Flavor::TypeScript), expected);
        // Dart block comments nest (language specification, "Comments").
        let dart =
            "/* a /* b */ c */ var s = '''\n// no ${x} '''; // yes\nvar t = \"${m['// k']}\"; // z";
        assert_eq!(
            found(dart, Flavor::Dart),
            vec![
                at(1, 0, "/* a /* b */ c */"),
                at(2, 16, "// yes"),
                at(3, 24, "// z")
            ]
        );
        assert_eq!(
            found("/* a /* b */ x; // y", Flavor::TypeScript),
            vec![at(1, 0, "/* a /* b */"), at(1, 16, "// y")],
            "a TypeScript block comment ends at the first `*/`"
        );
    }

    #[test]
    fn a_typescript_regex_literal_is_not_a_comment_and_division_is_not_a_regex() {
        let source = "const a = /\\//; // one\nconst b = x / y; // two\nconst c = /[/]\\// + 1; // three\nfunction f(s) { return /x\\/\\//.test(s) } // four\nconst d = (n) / 2 / /\\//.source.length; // five\nconst e = [/\\//, 1 / 2]; // six\nconst g = /open\n// seven\nconst h = i++ / 2; // eight\nconst j = \"10\" / 2; // nine\nconst k = /\\\n// ten\n";
        assert_eq!(
            found(source, Flavor::TypeScript),
            vec![
                at(1, 16, "// one"),
                at(2, 17, "// two"),
                at(3, 23, "// three"),
                at(4, 41, "// four"),
                at(5, 40, "// five"),
                at(6, 25, "// six"),
                at(8, 0, "// seven"),
                at(9, 19, "// eight"),
                at(10, 20, "// nine"),
                at(12, 0, "// ten"),
            ]
        );
    }

    #[test]
    fn a_comment_before_a_regex_and_a_dart_raw_string_hide_nothing() {
        let source = "const x = // note\n  /\"/; // after\nconst y = /* c */ /a\\/\\//; // z\n";
        assert_eq!(
            found(source, Flavor::TypeScript),
            vec![
                at(1, 10, "// note"),
                at(2, 7, "// after"),
                at(3, 10, "/* c */"),
                at(3, 27, "// z"),
            ]
        );
        // A Dart raw string has no escapes and no holes.
        let dart = "var a = r'\\'; // one\nvar b = r\"\\\"; // two\nvar car = 'x\\'y'; // three\nvar d = r'${'; // four\n";
        assert_eq!(
            found(dart, Flavor::Dart),
            vec![
                at(1, 14, "// one"),
                at(2, 14, "// two"),
                at(3, 18, "// three"),
                at(4, 15, "// four"),
            ]
        );
    }
}
