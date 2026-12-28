//! [FLAVOR-DART-TEXT] Dart's text literals: escapes, `'''` texts and `$`.
use super::lexer::{is_ident_continue, Lexer};
use super::token::{StrPart, TokenKind};
use crate::SyntaxError;
use osprey_ast::Position;

const NO_NUL: &str = "A text with the character of code 0 is not supported yet, because an Osprey string ends there. Use another character, or a list of bytes";
const LONE_SURROGATE: &str = "Half of a character that UTF-16 writes in two parts is not a text here. Write both parts, as in `\\uD83D\\uDE00`, or the whole character, as in `\\u{1F600}`";
const NO_CHARACTER: &str = "There is no character with this code. Use one up to `\\u{10FFFF}`";

/// The digits of the longest `\u{…}`.
const MAX_CODE_DIGITS: usize = 6;

/// The code of the character that UTF-16 writes as `high` and `low`.
fn paired(high: u32, low: u32) -> Option<u32> {
    let high = high.checked_sub(0xD800).filter(|half| *half < 0x400)?;
    let low = low.checked_sub(0xDC00).filter(|half| *half < 0x400)?;
    Some(0x1_0000 + (high << 10) + low)
}

impl Lexer<'_> {
    pub(super) fn scan_string(&mut self, quote: u8, raw: bool, pos: Position) -> TokenKind {
        let triple = self.peek_at(1) == Some(quote) && self.peek_at(2) == Some(quote);
        self.bump();
        if triple {
            self.bump();
            self.bump();
            self.skip_blank_first_line();
        }
        let mut parts: Vec<StrPart> = Vec::new();
        let mut buf = String::new();
        loop {
            let Some(b) = self.peek() else {
                self.refuse_text("unterminated string literal", pos);
                break;
            };
            if b == quote && !triple {
                self.bump();
                break;
            }
            if b == quote && self.peek_at(1) == Some(quote) && self.peek_at(2) == Some(quote) {
                self.bump();
                self.bump();
                self.bump();
                break;
            }
            match b {
                b'\\' if !raw => self.scan_escape(&mut buf),
                b'$' if !raw => {
                    if !buf.is_empty() {
                        parts.push(StrPart::Text(std::mem::take(&mut buf)));
                    }
                    self.scan_interpolation(&mut parts);
                }
                // Dart reads every line end in a text as `\n`.
                b'\r' if self.peek_at(1) == Some(b'\n') => self.bump(),
                _ => self.take_char(&mut buf),
            }
        }
        if parts.is_empty() {
            return TokenKind::StrLit(buf);
        }
        if !buf.is_empty() {
            parts.push(StrPart::Text(buf));
        }
        TokenKind::Interpolated(parts)
    }

    fn refuse_text(&mut self, message: &str, position: Position) {
        self.errors.push(SyntaxError {
            message: message.to_owned(),
            position,
        });
    }

    /// The whole character at the cursor, whatever its bytes.
    fn take_char(&mut self, buf: &mut String) {
        let start = self.idx;
        self.bump();
        while self.idx < self.src.len() && !self.text.is_char_boundary(self.idx) {
            self.idx += 1;
        }
        buf.push_str(&self.span(start));
    }

    /// The first line of a `'''` text is no part of it when it is blank.
    fn skip_blank_first_line(&mut self) {
        let rest = self.src.get(self.idx..).unwrap_or_default();
        let blank = rest
            .iter()
            .take_while(|b| matches!(b, b' ' | b'\t' | b'\r'))
            .count();
        if rest.get(blank) == Some(&b'\n') {
            for _ in 0..=blank {
                self.bump();
            }
        }
    }

    fn scan_escape(&mut self, buf: &mut String) {
        let pos = self.pos();
        self.bump();
        let plain = match self.peek() {
            Some(b'n') => '\n',
            Some(b'r') => '\r',
            Some(b't') => '\t',
            Some(b'b') => '\u{8}',
            Some(b'f') => '\u{c}',
            Some(b'v') => '\u{b}',
            Some(b'x' | b'u') => {
                match self.scan_code() {
                    Ok(character) => buf.push(character),
                    Err(problem) => self.refuse_text(problem, pos),
                }
                return;
            }
            Some(_) => return self.take_char(buf),
            None => return,
        };
        self.bump();
        buf.push(plain);
    }

    /// The character of `\x41`, `\u00e9`, `\u{1F600}` or `\uD83D\uDE00`.
    fn scan_code(&mut self) -> Result<char, &'static str> {
        let code = self.scan_code_unit()?;
        let is_pair = self.peek() == Some(b'\\') && self.peek_at(1) == Some(b'u');
        let code = if (0xD800..0xDC00).contains(&code) && is_pair {
            self.bump();
            let low = self.scan_code_unit()?;
            paired(code, low).ok_or(LONE_SURROGATE)?
        } else {
            code
        };
        if code == 0 {
            return Err(NO_NUL);
        }
        if (0xD800..0xE000).contains(&code) {
            return Err(LONE_SURROGATE);
        }
        char::from_u32(code).ok_or(NO_CHARACTER)
    }

    /// The code after a `\`, from its `x` or `u` on.
    fn scan_code_unit(&mut self) -> Result<u32, &'static str> {
        let is_byte = self.peek() == Some(b'x');
        self.bump();
        if !is_byte && self.peek() == Some(b'{') {
            self.bump();
            let code = self.scan_hex(1..=MAX_CODE_DIGITS);
            let closed = self.peek() == Some(b'}');
            self.bump();
            return code
                .filter(|_| closed)
                .ok_or("`\\u{` takes 1 to 6 hexadecimal digits and a `}`, as in `\\u{1F600}`");
        }
        if is_byte {
            self.scan_hex(2..=2)
                .ok_or("`\\x` takes 2 hexadecimal digits, as in `\\x41`")
        } else {
            self.scan_hex(4..=4)
                .ok_or("`\\u` takes 4 hexadecimal digits, as in `\\u00e9`")
        }
    }

    fn scan_hex(&mut self, digits: std::ops::RangeInclusive<usize>) -> Option<u32> {
        let start = self.idx;
        while self.idx - start < *digits.end() && self.peek().is_some_and(|b| b.is_ascii_hexdigit())
        {
            self.bump();
        }
        let enough = digits.contains(&(self.idx - start));
        let code = u32::from_str_radix(&self.span(start), 16).ok();
        code.filter(|_| enough)
    }

    fn scan_interpolation(&mut self, parts: &mut Vec<StrPart>) {
        let pos = self.pos();
        self.bump(); // consume '$'
        if self.peek() == Some(b'{') {
            self.bump();
            let expr_pos = self.pos();
            let start = self.idx;
            if self.skip_to_closing_brace() {
                let expr_src = self.span(start).into_owned();
                self.bump();
                parts.push(StrPart::Expr(expr_src, expr_pos));
            } else {
                self.refuse_text("unterminated string interpolation", pos);
            }
            return;
        }
        // `$name` takes an identifier without `$` (Dart's IDENTIFIER_NO_DOLLAR).
        let start = self.idx;
        while self
            .peek()
            .is_some_and(|b| b != b'$' && is_ident_continue(b))
        {
            self.bump();
        }
        let ident = self.span(start).into_owned();
        parts.push(if ident.is_empty() {
            StrPart::Text("$".to_owned())
        } else {
            StrPart::Ident(ident)
        });
    }

    /// Steps to the `}` that ends an interpolation, past the texts in it.
    /// Their mistakes are reported when the expression itself is read.
    fn skip_to_closing_brace(&mut self) -> bool {
        let mut depth: usize = 0;
        while let Some(b) = self.peek() {
            match b {
                b'}' if depth == 0 => return true,
                b'}' => depth -= 1,
                b'{' => depth += 1,
                b'\'' | b'"' => {
                    let reported = self.errors.len();
                    let raw = self.is_after_raw_mark();
                    let _text = self.scan_string(b, raw, self.pos());
                    self.errors.truncate(reported);
                    continue;
                }
                _ => {}
            }
            self.bump();
        }
        false
    }

    /// Whether the cursor follows the `r` of a raw text.
    fn is_after_raw_mark(&self) -> bool {
        let before = |steps: usize| {
            let at = self.idx.checked_sub(steps)?;
            self.src.get(at).copied()
        };
        before(1) == Some(b'r') && !before(2).is_some_and(is_ident_continue)
    }
}
