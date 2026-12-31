//! Shared string decoding, interpolation splitting, and exact source mapping.
//! Implements [STRING-INTERPOLATION] and [TYPE-WARNINGS-UNUSED].

use crate::Flavor;
use osprey_ast::{Expr, InterpolatedPart, Position};
use std::ops::Range;

#[path = "strings_positions.rs"]
mod positions;

/// The synthetic binding used by each flavor's interpolation parser.
pub(crate) const fn fragment_binding(flavor: Flavor) -> &'static str {
    match flavor {
        Flavor::Default => "let __frag__ = ",
        Flavor::Ml | Flavor::Python => "__frag__ = ",
        Flavor::TypeScript => "const __frag__ = ",
        Flavor::Dart => "final __frag__ = ",
        // Clojure strings hold no code.
        Flavor::Clojure => "",
    }
}

struct Decoded {
    text: String,
    /// Each decoded byte boundary maps to a byte boundary in the raw literal.
    offsets: Vec<usize>,
    /// The code between each outermost `${` and its `}`, found while decoding:
    /// only there is a brace in a nested string told from one in the code.
    code: Vec<Range<usize>>,
}

/// One decoded expression and its exact spelling inside the enclosing token.
pub(crate) struct FragmentMap<'a> {
    pub(crate) text: String,
    raw: &'a str,
    offsets: Vec<usize>,
    base: Position,
}

impl FragmentMap<'_> {
    /// Map a span in the synthetic prefixed program to raw-token byte offsets.
    pub(crate) fn map_range(&self, range: Range<usize>, prefix: usize) -> Option<Range<usize>> {
        let start = range.start.checked_sub(prefix)?;
        let end = range.end.checked_sub(prefix)?;
        Some(*self.offsets.get(start)?..*self.offsets.get(end)?)
    }

    /// Map frontend coordinates, including their flavor's column convention.
    pub(crate) fn map_position(
        &self,
        inner: Position,
        prefix: usize,
        flavor: Flavor,
    ) -> Option<Position> {
        let column = usize::try_from(inner.column)
            .ok()?
            .checked_sub(if inner.line == 1 { prefix } else { 0 })?;
        let line = usize::try_from(inner.line.checked_sub(1)?).ok()?;
        let start = line_start(&self.text, line)?;
        let text = self.text.get(start..)?.split('\n').next()?;
        let offset = start + column_byte(text, column, flavor)?;
        let raw = self.raw.get(..*self.offsets.get(offset)?)?;
        Some(advance_position(self.base, raw, flavor))
    }
}

fn line_start(text: &str, line: usize) -> Option<usize> {
    if line == 0 {
        return Some(0);
    }
    text.match_indices('\n')
        .nth(line - 1)
        .map(|(offset, _)| offset + 1)
}

/// Convert a zero-based frontend column to a byte offset within one line.
/// ML counts Unicode characters. Other flavors count bytes at character boundaries.
#[must_use]
pub fn column_byte(text: &str, column: usize, flavor: Flavor) -> Option<usize> {
    match flavor {
        Flavor::Default | Flavor::Python | Flavor::TypeScript | Flavor::Dart | Flavor::Clojure => {
            text.is_char_boundary(column).then_some(column)
        }
        Flavor::Ml => text
            .char_indices()
            .map(|(offset, _)| offset)
            .chain(std::iter::once(text.len()))
            .nth(column),
    }
}

/// The column units `flavor` counts for `text`: bytes everywhere except the
/// ML flavor, which counts characters.
fn column_width(flavor: Flavor, text: &str) -> usize {
    match flavor {
        Flavor::Default | Flavor::Python | Flavor::TypeScript | Flavor::Dart | Flavor::Clojure => {
            text.len()
        }
        Flavor::Ml => text.chars().count(),
    }
}

fn advance_position(base: Position, text: &str, flavor: Flavor) -> Position {
    let lines = text.bytes().filter(|byte| *byte == b'\n').count();
    let tail = text.rsplit('\n').next().unwrap_or_default();
    let width = column_width(flavor, tail);
    Position {
        line: base
            .line
            .saturating_add(u32::try_from(lines).unwrap_or(u32::MAX)),
        column: if lines == 0 { base.column } else { 0 }
            .saturating_add(u32::try_from(width).unwrap_or(u32::MAX)),
    }
}

/// Actual interpolation fragments, with one shared decoded/raw mapping used
/// by compiler positions, warning highlights, and source edits.
pub(crate) fn fragments(raw: &str, base: Position, flavor: Flavor) -> Vec<FragmentMap<'_>> {
    let decoded = decode(raw, flavor);
    decoded
        .code
        .iter()
        .cloned()
        .filter_map(|range| fragment_map(raw, &decoded, range, base))
        .collect()
}

fn fragment_map<'a>(
    raw: &'a str,
    decoded: &Decoded,
    range: Range<usize>,
    base: Position,
) -> Option<FragmentMap<'a>> {
    Some(FragmentMap {
        text: decoded.text.get(range.clone())?.to_owned(),
        raw,
        offsets: decoded.offsets.get(range.start..=range.end)?.to_vec(),
        base,
    })
}

/// Split text and expressions without losing source bytes to escape decoding.
/// Both frontends pass the complete literal, including its surrounding quotes.
pub(crate) fn lower_interpolation(
    raw: &str,
    base: Option<Position>,
    flavor: Flavor,
    parse_frag: impl Fn(&str) -> Expr,
) -> Vec<InterpolatedPart> {
    lower_interpolation_mapped(raw, base, flavor, |fragment| parse_frag(&fragment.text))
}

/// Like [`lower_interpolation`], passing each fragment's source coordinate map
/// so frontends can rebase fragment diagnostics onto the enclosing file (#496).
pub(crate) fn lower_interpolation_mapped(
    raw: &str,
    base: Option<Position>,
    flavor: Flavor,
    parse_frag: impl Fn(&FragmentMap<'_>) -> Expr,
) -> Vec<InterpolatedPart> {
    let decoded = decode(raw, flavor);
    let mut parts = Vec::new();
    let mut start = 0;
    for range in decoded.code.iter().cloned() {
        text_part(
            &decoded.text,
            start..range.start.saturating_sub(2),
            &mut parts,
        );
        if let Some(fragment) = fragment_map(raw, &decoded, range.clone(), base.unwrap_or_default())
        {
            let mut expression = parse_frag(&fragment);
            if base.is_some() {
                positions::rebase_expr(&mut expression, &fragment, flavor);
            }
            parts.push(InterpolatedPart::Expr(expression));
        }
        start = range.end.saturating_add(1);
    }
    text_part(&decoded.text, start..decoded.text.len(), &mut parts);
    parts
}

fn text_part(text: &str, range: Range<usize>, parts: &mut Vec<InterpolatedPart>) {
    if let Some(text) = text.get(range).filter(|text| !text.is_empty()) {
        parts.push(InterpolatedPart::Text(text.to_owned()));
    }
}

impl Decoded {
    /// Follow `scope` past the character just decoded, a `{` that opened code or the `}` that closed it.
    fn note_code(&mut self, scope: &Scope, opened: &mut Option<usize>) {
        match (scope.in_outer_text(), *opened) {
            (false, None) => *opened = Some(self.text.len()),
            (true, Some(from)) => {
                self.code.push(from..self.text.len().saturating_sub(1));
                *opened = None;
            }
            _ => {}
        }
    }
}

/// Whether a decode position is literal text or `${…}` code, tracked through
/// nested strings.
#[derive(Default)]
pub(crate) struct Scope {
    open: Vec<Frame>,
    previous: char,
}

enum Frame {
    Code {
        /// Unclosed `{` depth; 16 bits keeps the frame as small as `Text`.
        braces: u16,
    },
    /// A string inside `${}`. `escaped` says an escaped quote opened it, the
    /// old spelling `"${f(\"x\")}"`, which only an escaped quote can end.
    Text { escaped: bool },
}

impl Scope {
    /// Outside every `${…}`, where a quote ends the literal itself.
    pub(crate) fn in_outer_text(&self) -> bool {
        self.open.is_empty()
    }

    /// End the string inside `${…}` that a line break cuts short. Says whether there was one.
    pub(crate) fn cut_string(&mut self) -> bool {
        matches!(self.open.last(), Some(Frame::Text { .. })) && self.open.pop().is_some()
    }

    /// In code and not glued to a word: `1\\n x => y` is a newline, not a lambda.
    fn opens_word(&self) -> bool {
        matches!(self.open.last(), Some(Frame::Code { .. }))
            && !self.previous.is_alphanumeric()
            && self.previous != '_'
    }

    /// In a string whose escapes are its own: the fragment keeps them, and the
    /// parser decodes them once, when it reads that string.
    fn in_own_string(&self) -> bool {
        matches!(self.open.last(), Some(Frame::Text { escaped: false }))
    }

    pub(crate) fn observe_escaped(&mut self, character: char) {
        match (self.open.last(), character) {
            (Some(Frame::Text { escaped: false }), _) => self.previous = character,
            (Some(Frame::Code { .. }), '"') => {
                self.open.push(Frame::Text { escaped: true });
                self.previous = character;
            }
            (Some(Frame::Text { escaped: true }), '"') => {
                let _ = self.open.pop();
                self.previous = character;
            }
            _ => self.observe(character),
        }
    }

    pub(crate) fn observe(&mut self, character: char) {
        match (self.open.last_mut(), character) {
            (Some(Frame::Code { braces }), '{') => *braces = braces.saturating_add(1),
            (Some(Frame::Code { braces }), '}') => {
                *braces -= 1;
                if *braces == 0 {
                    let _ = self.open.pop();
                }
            }
            (Some(Frame::Code { .. }), '"') => self.open.push(Frame::Text { escaped: false }),
            (Some(Frame::Text { .. }), '"') => {
                let _ = self.open.pop();
            }
            (Some(Frame::Text { .. }) | None, '{') if self.previous == '$' => {
                self.open.push(Frame::Code { braces: 1 });
            }
            _ => {}
        }
        self.previous = character;
    }
}

/// In ML a backslash in code opens a lambda when parameters and `=>` follow it.
/// No other flavor has that lambda: there `1 \n => 7` is a match arm.
fn opens_lambda(after_backslash: &str) -> bool {
    after_backslash
        .trim_start_matches(|c: char| c.is_alphanumeric() || c.is_whitespace() || "_,:".contains(c))
        .starts_with("=>")
}

/// Strip a matched quote pair and resolve escapes once. Unrecognized escapes
/// remain verbatim, as does a lambda's backslash; every output boundary retains
/// its original byte offset.
fn decode(raw: &str, flavor: Flavor) -> Decoded {
    let (text, start) = raw
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .map_or((raw, 0), |text| (text, 1));
    let decoded = Decoded {
        text: String::new(),
        offsets: vec![start],
        code: Vec::new(),
    };
    Decoder {
        text,
        start,
        flavor,
        scope: Scope::default(),
        opened: None,
        decoded,
    }
    .run()
}

struct Decoder<'a> {
    /// The literal without its quotes, which starts at byte `start` of the token.
    text: &'a str,
    start: usize,
    flavor: Flavor,
    scope: Scope,
    /// Where the code being read starts in the decoded text.
    opened: Option<usize>,
    decoded: Decoded,
}

impl Decoder<'_> {
    fn run(mut self) -> Decoded {
        let mut chars = self.text.char_indices();
        while let Some((index, character)) = chars.next() {
            if character == '\\'
                && let Some((next, escaped)) = chars.next()
            {
                self.escape(index..next, escaped);
            } else if !(character == '\r' && self.after(index + 1).starts_with('\n')) {
                // A line break in a literal is `\n` however the file was checked out.
                self.plain(index, character);
            }
        }
        if let Some(from) = self.opened {
            self.decoded.code.push(from..self.decoded.text.len());
        }
        self.decoded
    }

    fn after(&self, index: usize) -> &str {
        self.text.get(index..).unwrap_or_default()
    }

    fn escape(&mut self, backslash: Range<usize>, escaped: char) {
        let lambda = self.flavor == Flavor::Ml
            && self.scope.opens_word()
            && opens_lambda(self.after(backslash.end));
        let verbatim = lambda || self.scope.in_own_string();
        let meaning = escape_meaning(escaped).filter(|_| !verbatim);
        append_escape(
            &mut self.decoded,
            self.text,
            self.start,
            backslash,
            escaped,
            meaning,
        );
        self.scope.observe_escaped(escaped);
        self.decoded.note_code(&self.scope, &mut self.opened);
    }

    fn plain(&mut self, index: usize, character: char) {
        self.scope.observe(character);
        self.decoded.text.push(character);
        self.decoded.note_code(&self.scope, &mut self.opened);
        let first = self.start + index;
        self.decoded
            .offsets
            .extend((1..=character.len_utf8()).map(|byte| first + byte));
    }
}

fn escape_meaning(escaped: char) -> Option<char> {
    match escaped {
        'n' => Some('\n'),
        'r' => Some('\r'),
        't' => Some('\t'),
        'e' => Some('\u{1b}'),
        '0' => Some('\0'),
        '"' => Some('"'),
        '\\' => Some('\\'),
        _ => None,
    }
}

fn append_escape(
    decoded: &mut Decoded,
    text: &str,
    start: usize,
    span: Range<usize>,
    escaped: char,
    meaning: Option<char>,
) {
    let end = span.end + escaped.len_utf8();
    if let Some(character) = meaning {
        decoded.text.push(character);
        decoded.offsets.push(start + end);
    } else if let Some(raw) = text.get(span.start..end) {
        decoded.text.push_str(raw);
        decoded
            .offsets
            .extend((span.start + 1..=end).map(|byte| start + byte));
    }
}

/// Decode plain strings, which hold no code, with the same semantics as interpolation.
pub(crate) fn unquote(raw: &str) -> String {
    decode(raw, Flavor::Ml).text
}

#[cfg(test)]
mod tests;
