//! Hand-written Dart lexer with exact 1-based line / 0-based byte column positions.
use super::token::{keyword, Comment, Token, TokenKind};
use crate::SyntaxError;
use osprey_ast::Position;

pub(super) struct LexOutput {
    pub(super) tokens: Vec<Token>,
    pub(super) comments: Vec<Comment>,
    pub(super) errors: Vec<SyntaxError>,
}

const FILE_START: Position = Position { line: 1, column: 0 };

pub(super) fn lex(source: &str) -> LexOutput {
    lex_at(source, FILE_START)
}

/// Lexes `source`, which starts at `start` in its file. Code inside a text is
/// read on its own, and the checker tells two places apart by their position.
pub(super) fn lex_at(source: &str, start: Position) -> LexOutput {
    let mut lexer = Lexer::new(source, start);
    lexer.run();
    super::docs::link(&mut lexer.comments, &lexer.tokens);
    LexOutput {
        tokens: lexer.tokens,
        comments: lexer.comments,
        errors: lexer.errors,
    }
}

pub(super) struct Lexer<'a> {
    pub(super) src: &'a [u8],
    pub(super) text: &'a str,
    pub(super) idx: usize,
    line: u32,
    line_start: usize,
    /// The column in the file where the current line of `src` starts.
    line_column: u32,
    tokens: Vec<Token>,
    comments: Vec<Comment>,
    pub(super) errors: Vec<SyntaxError>,
}

impl<'a> Lexer<'a> {
    fn new(text: &'a str, start: Position) -> Self {
        Self {
            src: text.as_bytes(),
            text,
            idx: 0,
            line: start.line,
            line_start: 0,
            line_column: start.column,
            tokens: Vec::new(),
            comments: Vec::new(),
            errors: Vec::new(),
        }
    }

    pub(super) fn pos(&self) -> Position {
        Position {
            line: self.line,
            column: u32::try_from(self.idx.saturating_sub(self.line_start))
                .unwrap_or(u32::MAX)
                .saturating_add(self.line_column),
        }
    }

    pub(super) fn peek(&self) -> Option<u8> {
        self.src.get(self.idx).copied()
    }

    pub(super) fn peek_at(&self, offset: usize) -> Option<u8> {
        self.src.get(self.idx + offset).copied()
    }

    pub(super) fn advance(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.idx += 1;
        if byte == b'\n' {
            self.line = self.line.saturating_add(1);
            self.line_start = self.idx;
            self.line_column = 0;
        }
        Some(byte)
    }

    /// The source from `start` to the cursor. The lexer steps byte by byte, so
    /// a span may end inside a multi-byte character; it is decoded lossily
    /// instead of panicking [FAILURE-EXPLICIT].
    pub(super) fn span(&self, start: usize) -> std::borrow::Cow<'a, str> {
        let bytes = self
            .text
            .as_bytes()
            .get(start..self.idx)
            .unwrap_or_default();
        String::from_utf8_lossy(bytes)
    }

    pub(super) fn bump(&mut self) {
        let _ = self.advance();
    }

    fn run(&mut self) {
        while let Some(byte) = self.peek() {
            if byte.is_ascii_whitespace() {
                self.bump();
                continue;
            }
            if byte == b'/' && matches!(self.peek_at(1), Some(b'/' | b'*')) {
                self.scan_comment();
                continue;
            }
            self.scan_token(byte);
        }
        let pos = self.pos();
        self.tokens.push(Token {
            kind: TokenKind::Eof,
            pos,
            start: self.idx,
        });
    }

    fn scan_comment(&mut self) {
        let start = self.idx;
        let pos = self.pos();
        if self.peek_at(1) == Some(b'/') {
            self.idx += 2;
            let is_doc = self.peek() == Some(b'/') && self.peek_at(1) != Some(b'/');
            while let Some(b) = self.peek() {
                if b == b'\n' {
                    break;
                }
                self.bump();
            }
            let text = self.span(start).into_owned();
            self.comments.push(Comment {
                text,
                is_doc,
                pos,
                start,
                documents: usize::MAX,
            });
            return;
        }
        self.idx += 2;
        let is_doc = self.peek() == Some(b'*') && self.peek_at(1) != Some(b'/');
        let mut closed = false;
        while let Some(b) = self.advance() {
            if b == b'*' && self.peek() == Some(b'/') {
                self.bump();
                closed = true;
                break;
            }
        }
        if !closed {
            self.errors.push(SyntaxError {
                message: "unterminated block comment".to_owned(),
                position: pos,
            });
        }
        let text = self.span(start).into_owned();
        self.comments.push(Comment {
            text,
            is_doc,
            pos,
            start,
            documents: usize::MAX,
        });
    }

    fn scan_token(&mut self, byte: u8) {
        let start = self.idx;
        let pos = self.pos();
        if byte == b'r' && matches!(self.peek_at(1), Some(b'\'' | b'"')) {
            self.bump();
            let quote = self.peek().unwrap_or(b'\'');
            let kind = self.scan_string(quote, true, pos);
            self.tokens.push(Token { kind, pos, start });
            return;
        }
        if matches!(byte, b'\'' | b'"') {
            let kind = self.scan_string(byte, false, pos);
            self.tokens.push(Token { kind, pos, start });
            return;
        }
        let leading_dot_double =
            byte == b'.' && self.peek_at(1).is_some_and(|b| b.is_ascii_digit());
        if byte.is_ascii_digit() || leading_dot_double {
            let kind = self.scan_number(pos);
            self.tokens.push(Token { kind, pos, start });
            return;
        }
        if is_ident_start(byte) {
            let kind = self.scan_ident();
            self.tokens.push(Token { kind, pos, start });
            return;
        }
        if let Some(kind) = self.scan_punct(byte) {
            self.tokens.push(Token { kind, pos, start });
        } else {
            self.bump();
            self.errors.push(SyntaxError {
                message: format!("unexpected character `{}`", char::from(byte)),
                position: pos,
            });
        }
    }

    fn scan_ident(&mut self) -> TokenKind {
        let start = self.idx;
        while let Some(b) = self.peek() {
            if is_ident_continue(b) {
                self.bump();
            } else {
                break;
            }
        }
        let word = self.span(start);
        keyword(&word).unwrap_or_else(|| TokenKind::Ident(word.into_owned()))
    }

    fn scan_number(&mut self, pos: Position) -> TokenKind {
        let start = self.idx;
        if self.peek() == Some(b'0') && matches!(self.peek_at(1), Some(b'x' | b'X')) {
            self.idx += 2;
            while self
                .peek()
                .is_some_and(|b| b.is_ascii_hexdigit() || b == b'_')
            {
                self.bump();
            }
            let digits = self.span(start + 2).replace('_', "");
            return if let Ok(n) = i64::from_str_radix(&digits, 16) {
                TokenKind::IntLit(n)
            } else {
                self.errors.push(SyntaxError {
                    message: "invalid hexadecimal integer literal".to_owned(),
                    position: pos,
                });
                TokenKind::IntLit(0)
            };
        }
        let mut is_float = false;
        while self.peek().is_some_and(|b| b.is_ascii_digit() || b == b'_') {
            self.bump();
        }
        if self.peek() == Some(b'.') && self.peek_at(1).is_some_and(|b| b.is_ascii_digit()) {
            is_float = true;
            self.bump();
            while self.peek().is_some_and(|b| b.is_ascii_digit() || b == b'_') {
                self.bump();
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.bump();
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.bump();
            }
            while self.peek().is_some_and(|b| b.is_ascii_digit()) {
                self.bump();
            }
        }
        let raw = self.span(start).replace('_', "");
        let read = if is_float {
            raw.parse()
                .map(TokenKind::FloatLit)
                .map_err(|_| crate::unreadable_near(&raw))
        } else if raw == crate::I64_MIN_MAGNITUDE {
            Ok(TokenKind::IntMinMagnitude)
        } else {
            raw.parse()
                .map(TokenKind::IntLit)
                .map_err(|_| crate::int_out_of_range(&raw))
        };
        read.unwrap_or_else(|message| {
            self.errors.push(SyntaxError {
                message,
                position: pos,
            });
            TokenKind::IntLit(0)
        })
    }

    /// Whether the previous byte ends an operand (`x?[i]`), so `?[` is a
    /// null-aware index rather than a conditional `c ? [a] : b`.
    fn follows_operand(&self) -> bool {
        self.idx
            .checked_sub(1)
            .and_then(|i| self.text.as_bytes().get(i))
            .is_some_and(|&b| is_ident_continue(b) || matches!(b, b')' | b']' | b'!'))
    }

    fn scan_punct(&mut self, byte: u8) -> Option<TokenKind> {
        let next = self.peek_at(1);
        if byte == b'#' && next.is_some_and(is_ident_continue) {
            self.bump();
            let start = self.idx;
            while self
                .peek()
                .is_some_and(|b| is_ident_continue(b) || b == b'.')
            {
                self.bump();
            }
            return Some(TokenKind::Symbol(self.span(start).into_owned()));
        }
        if byte == b'?' && next == Some(b'?') && self.peek_at(2) == Some(b'=') {
            self.bump();
            self.bump();
            self.bump();
            return Some(TokenKind::QuestionQuestionEq);
        }
        if let Some((op, len)) =
            compound_assignment(self.text.as_bytes().get(self.idx..).unwrap_or_default())
        {
            (0..len).for_each(|_| self.bump());
            return Some(TokenKind::OpEq(op));
        }
        if byte == b'?' && next == Some(b'.') && self.peek_at(2) == Some(b'.') {
            (0..3).for_each(|_| self.bump());
            return Some(TokenKind::QuestionDotDot);
        }
        if byte == b'.' && next == Some(b'.') && self.peek_at(2) == Some(b'.') {
            self.bump();
            self.bump();
            self.bump();
            return Some(TokenKind::DotDotDot);
        }
        let two = match (byte, next) {
            (b'.', Some(b'.')) => Some(TokenKind::DotDot),
            (b'=', Some(b'>')) => Some(TokenKind::Arrow),
            (b'=', Some(b'=')) => Some(TokenKind::EqEq),
            (b'!', Some(b'=')) => Some(TokenKind::BangEq),
            (b'<', Some(b'=')) => Some(TokenKind::LtEq),
            (b'>', Some(b'=')) => Some(TokenKind::GtEq),
            (b'&', Some(b'&')) => Some(TokenKind::AmpAmp),
            (b'|', Some(b'|')) => Some(TokenKind::PipePipe),
            (b'+', Some(b'=')) => Some(TokenKind::PlusEq),
            (b'-', Some(b'=')) => Some(TokenKind::MinusEq),
            (b'*', Some(b'=')) => Some(TokenKind::StarEq),
            (b'/', Some(b'=')) => Some(TokenKind::SlashEq),
            (b'+', Some(b'+')) => Some(TokenKind::PlusPlus),
            (b'-', Some(b'-')) => Some(TokenKind::MinusMinus),
            (b'?', Some(b'?')) => Some(TokenKind::QuestionQuestion),
            (b'?', Some(b'[')) if self.follows_operand() => Some(TokenKind::QuestionBracket),
            (b'?', Some(b'.')) if !self.peek_at(2).is_some_and(|b| b.is_ascii_digit()) => {
                Some(TokenKind::QuestionDot)
            }
            (b'~', Some(b'/')) => Some(TokenKind::TildeSlash),
            _ => None,
        };
        if let Some(kind) = two {
            self.bump();
            self.bump();
            return Some(kind);
        }
        let one = match byte {
            b'(' => TokenKind::LParen,
            b')' => TokenKind::RParen,
            b'{' => TokenKind::LBrace,
            b'}' => TokenKind::RBrace,
            b'[' => TokenKind::LBracket,
            b']' => TokenKind::RBracket,
            b',' => TokenKind::Comma,
            b';' => TokenKind::Semi,
            b':' => TokenKind::Colon,
            b'.' => TokenKind::Dot,
            b'?' => TokenKind::Question,
            b'@' => TokenKind::At,
            b'+' => TokenKind::Plus,
            b'-' => TokenKind::Minus,
            b'*' => TokenKind::Star,
            b'/' => TokenKind::Slash,
            b'%' => TokenKind::Percent,
            b'=' => TokenKind::Eq,
            b'<' => TokenKind::Lt,
            b'>' => TokenKind::Gt,
            b'!' => TokenKind::Bang,
            b'|' => TokenKind::Pipe,
            b'&' => TokenKind::Amp,
            b'^' => TokenKind::Caret,
            b'~' => TokenKind::Tilde,
            _ => return None,
        };
        self.bump();
        Some(one)
    }
}

/// The compound assignment operator `rest` starts with, and its length.
fn compound_assignment(rest: &[u8]) -> Option<(&'static str, usize)> {
    const OPS: [(&str, &str); 8] = [
        (">>>=", ">>>"),
        ("<<=", "<<"),
        (">>=", ">>"),
        ("~/=", "~/"),
        ("%=", "%"),
        ("|=", "|"),
        ("&=", "&"),
        ("^=", "^"),
    ];
    OPS.iter()
        .find(|(text, _)| rest.starts_with(text.as_bytes()))
        .map(|(text, op)| (*op, text.len()))
}

fn is_ident_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || b == b'$'
}

pub(super) fn is_ident_continue(b: u8) -> bool {
    is_ident_start(b) || b.is_ascii_digit()
}
