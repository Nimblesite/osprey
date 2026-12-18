//! Dart doc comments ([FLAVOR-DART-DOCS]). A doc block is a run of `///`
//! lines, or one `/** … */` comment, on consecutive lines: a blank line or an
//! ordinary comment ends it. A declaration owns the block just above it; a
//! module file's leading block that no declaration owns documents the module.

use super::token::{Comment, Token, TokenKind};
use osprey_ast::{DocComment, DocScope};

/// The doc block just above the declaration starting at byte `start`.
pub(super) fn doc_before(comments: &[Comment], start: usize) -> Option<DocComment> {
    joined(block_before(comments, start), DocScope::Outer)
}

/// The first doc block above the declaration starting at byte `first`
/// that is not that declaration's own: the module's documentation.
pub(super) fn leading_doc(comments: &[Comment], first: usize) -> Option<DocComment> {
    let own = block_before(comments, first);
    let limit = own.first().map_or(first, |comment| comment.start);
    let head = comments
        .iter()
        .position(|comment| comment.is_doc && comment.start < limit)?;
    let rest = comments.get(head..).unwrap_or_default();
    let mut block: Vec<&Comment> = Vec::new();
    for comment in rest {
        let joins = block.last().is_none_or(|last| continues(last, comment));
        if comment.start >= limit || !joins {
            break;
        }
        block.push(comment);
    }
    joined(block, DocScope::Inner)
}

/// The doc block whose last line is the one just above `line`.
pub(super) fn doc_above_line(comments: &[Comment], line: u32) -> Option<DocComment> {
    let block = block_ending(comments, comments.partition_point(|c| c.pos.line < line));
    let ends_above = block
        .last()
        .is_some_and(|last| last_line(last).saturating_add(1) == line);
    if ends_above {
        joined(block, DocScope::Outer)
    } else {
        None
    }
}

/// The doc block that documents the declaration starting at byte `start`:
/// only annotations lie between them. `usize::MAX` takes the file's last.
fn block_before(comments: &[Comment], start: usize) -> &[Comment] {
    let block = block_ending(comments, comments.partition_point(|c| c.start < start));
    let documents = block.last().is_some_and(|last| last.documents == start);
    if documents || start == usize::MAX {
        block
    } else {
        &[]
    }
}

/// The doc block made of the comments just before index `end`.
fn block_ending(comments: &[Comment], end: usize) -> &[Comment] {
    let before = comments.get(..end).unwrap_or_default();
    let mut head = before.len();
    let mut next: Option<&Comment> = None;
    for comment in before.iter().rev() {
        if !comment.is_doc || next.is_some_and(|next| !continues(comment, next)) {
            break;
        }
        head -= 1;
        next = Some(comment);
    }
    before.get(head..).unwrap_or_default()
}

/// Records on each comment where the code after it starts, past any
/// annotations and `late`/`external`: the declaration it can document.
pub(super) fn link(comments: &mut [Comment], tokens: &[Token]) {
    for comment in comments {
        let next = tokens.partition_point(|token| token.start < comment.start);
        let code = past_annotations(tokens, next);
        comment.documents = tokens.get(code).map_or(usize::MAX, |token| token.start);
    }
}

/// The index of the first token from `at` that is not part of an
/// annotation (`@name`, `@a.b`, `@name(args)`) or a `late`/`external` word.
fn past_annotations(tokens: &[Token], mut at: usize) -> usize {
    loop {
        match tokens.get(at).map(|token| &token.kind) {
            Some(TokenKind::At) => at = past_arguments(tokens, past_dotted(tokens, at + 2)),
            Some(TokenKind::Late) => at += 1,
            Some(TokenKind::Ident(word)) if word == "external" => at += 1,
            _ => return at,
        }
    }
}

fn past_dotted(tokens: &[Token], mut at: usize) -> usize {
    while tokens
        .get(at)
        .is_some_and(|token| token.kind == TokenKind::Dot)
    {
        at += 2;
    }
    at
}

fn past_arguments(tokens: &[Token], at: usize) -> usize {
    if tokens
        .get(at)
        .is_none_or(|token| token.kind != TokenKind::LParen)
    {
        return at;
    }
    let mut depth = 0_usize;
    for (index, token) in tokens.iter().enumerate().skip(at) {
        match token.kind {
            TokenKind::LParen => depth += 1,
            TokenKind::RParen if depth <= 1 => return index + 1,
            TokenKind::RParen => depth -= 1,
            _ => {}
        }
    }
    tokens.len()
}

/// Whether `next` is a doc comment on the line right after `previous` ends.
fn continues(previous: &Comment, next: &Comment) -> bool {
    next.is_doc && next.pos.line == last_line(previous).saturating_add(1)
}

fn last_line(comment: &Comment) -> u32 {
    let breaks = u32::try_from(comment.text.matches('\n').count()).unwrap_or(u32::MAX);
    comment.pos.line.saturating_add(breaks)
}

fn joined<'c>(block: impl IntoIterator<Item = &'c Comment>, scope: DocScope) -> Option<DocComment> {
    let lines: Vec<String> = block
        .into_iter()
        .map(|comment| body(&comment.text))
        .collect();
    (!lines.is_empty()).then(|| crate::docparse::parse_doc(&lines.join("\n"), scope))
}

fn body(text: &str) -> String {
    if text.trim_start().starts_with("///") {
        crate::docparse::strip_slash_doc_line(text).to_owned()
    } else {
        crate::docparse::clean_block_doc(text)
    }
}
