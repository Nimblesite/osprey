//! Dart statements beyond declarations, `if`, `switch` and `return`: loops,
//! `try`, jumps, `assert` and assignment to fields or indexes. Each parses to
//! the Dart CST; lowering rejects any it cannot lower yet ([FLAVOR-DART-CST]).
use super::ast::{DartExpr, DartStmt};
use super::parser::Parser;
use super::token::TokenKind;
use osprey_ast::Position;

impl Parser {
    /// A statement introduced by a keyword this module owns, if one is next.
    pub(super) fn try_parse_control_stmt(&mut self) -> Option<DartStmt> {
        let pos = self.pos();
        let construct = match self.peek() {
            TokenKind::For => self.parse_for(),
            TokenKind::While => self.parse_while(),
            TokenKind::Break => self.parse_jump("`break`"),
            _ if self.at_word("do") => self.parse_do(),
            _ if self.at_word("try") => self.parse_try(),
            _ if self.at_word("continue") => self.parse_jump("`continue`"),
            _ if self.at_word("rethrow") => self.parse_jump("`rethrow`"),
            _ if self.at_word("assert") => self.parse_assert(),
            _ => return None,
        };
        Some(DartStmt::Unlowered { construct, pos })
    }

    fn parse_for(&mut self) -> &'static str {
        self.bump();
        let _ = self.at_word("await") && {
            self.bump();
            true
        };
        self.expect(&TokenKind::LParen, "`(`");
        let construct = if self.for_in_head() {
            "`for`-`in` loops"
        } else {
            self.parse_for_parts();
            "`for` loops"
        };
        self.expect(&TokenKind::RParen, "`)`");
        let _ = self.parse_loop_body();
        construct
    }

    /// `for (final x in xs)` / `for (T x in xs)` / `for (x in xs)`.
    fn for_in_head(&mut self) -> bool {
        let saved = self.idx;
        let saved_errs = self.errors.len();
        let _ = matches!(self.peek(), TokenKind::Final | TokenKind::Var) && {
            self.bump();
            true
        };
        if self.try_parse_type_before_ident().is_none()
            && !matches!(self.peek(), TokenKind::Ident(_))
        {
            self.idx = saved;
            return false;
        }
        let _ = self.expect_ident("loop variable");
        if self.eat(&TokenKind::In) {
            let _ = self.parse_expr();
            return true;
        }
        self.idx = saved;
        self.errors.truncate(saved_errs);
        false
    }

    /// `init; condition; updates` of a C-style `for`.
    fn parse_for_parts(&mut self) {
        if !self.eat(&TokenKind::Semi) {
            let _ = self.parse_stmt();
        }
        if !self.eat(&TokenKind::Semi) {
            let _ = self.parse_expr();
            self.expect(&TokenKind::Semi, "`;`");
        }
        while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
            let _ = self.parse_update_expr();
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
    }

    /// `i++`, `i += 2`, `x = y` or a plain expression in a `for` update list.
    fn parse_update_expr(&mut self) -> DartExpr {
        let target = self.parse_expr();
        if self.assignment_op().is_some() {
            return self.parse_expr();
        }
        let _ = matches!(self.peek(), TokenKind::PlusPlus | TokenKind::MinusMinus) && {
            self.bump();
            true
        };
        target
    }

    fn parse_while(&mut self) -> &'static str {
        self.bump();
        self.expect(&TokenKind::LParen, "`(`");
        let _ = self.parse_expr();
        self.expect(&TokenKind::RParen, "`)`");
        let _ = self.parse_loop_body();
        "`while` loops"
    }

    fn parse_do(&mut self) -> &'static str {
        self.bump();
        let _ = self.parse_loop_body();
        if !self.at_word("while") && self.peek() != &TokenKind::While {
            self.error_here("expected `while`");
        }
        self.bump();
        self.expect(&TokenKind::LParen, "`(`");
        let _ = self.parse_expr();
        self.expect(&TokenKind::RParen, "`)`");
        self.expect(&TokenKind::Semi, "`;`");
        "`do`-`while` loops"
    }

    fn parse_loop_body(&mut self) -> Vec<DartStmt> {
        if self.peek() == &TokenKind::LBrace {
            self.parse_block()
        } else {
            vec![self.parse_stmt()]
        }
    }

    /// `try { } on T catch (e, s) { } finally { }`.
    fn parse_try(&mut self) -> &'static str {
        self.bump();
        let _ = self.parse_block();
        loop {
            if self.at_word("on") {
                self.bump();
                let _ = self.parse_type();
            }
            if self.at_word("catch") {
                self.bump();
                self.expect(&TokenKind::LParen, "`(`");
                let _ = self.expect_ident("exception name");
                if self.eat(&TokenKind::Comma) {
                    let _ = self.expect_ident("stack trace name");
                }
                self.expect(&TokenKind::RParen, "`)`");
            }
            if self.peek() != &TokenKind::LBrace {
                break;
            }
            let _ = self.parse_block();
        }
        if self.at_word("finally") {
            self.bump();
            let _ = self.parse_block();
        }
        "`try` statements"
    }

    /// `break;`, `break label;`, `continue;` and `rethrow;`.
    fn parse_jump(&mut self, construct: &'static str) -> &'static str {
        self.bump();
        let _ = matches!(self.peek(), TokenKind::Ident(_)) && {
            self.bump();
            true
        };
        self.expect(&TokenKind::Semi, "`;`");
        construct
    }

    fn parse_assert(&mut self) -> &'static str {
        self.bump();
        let _ = self.parse_call_args();
        self.expect(&TokenKind::Semi, "`;`");
        "`assert`"
    }

    /// The binary operator of an assignment (`""` for plain `=`), consuming
    /// it when one is next.
    pub(super) fn assignment_op(&mut self) -> Option<&'static str> {
        let op = match self.peek() {
            TokenKind::Eq => "",
            TokenKind::PlusEq => "+",
            TokenKind::MinusEq => "-",
            TokenKind::StarEq => "*",
            TokenKind::SlashEq => "/",
            TokenKind::QuestionQuestionEq => "??",
            _ => return None,
        };
        self.bump();
        Some(op)
    }

    /// An expression statement, or an assignment to the field or index it names.
    pub(super) fn finish_expr_stmt(&mut self, pos: Position) -> DartStmt {
        let target = self.parse_expr();
        let stmt = match self.assignment_op() {
            Some(op) if matches!(target, DartExpr::Ident(_)) => DartStmt::Assign {
                name: match target {
                    DartExpr::Ident(name) => name,
                    _ => String::new(),
                },
                op: (!op.is_empty()).then(|| op.to_owned()),
                value: self.parse_expr(),
                pos,
            },
            Some(op) => DartStmt::MemberAssign {
                target,
                op: (!op.is_empty()).then(|| op.to_owned()),
                value: self.parse_expr(),
                pos,
            },
            None => DartStmt::Expr(target, pos),
        };
        self.expect(&TokenKind::Semi, "`;`");
        stmt
    }
}

impl Parser {
    /// `final`, `base`, `interface` or `mixin` directly before `class`: Dart 3
    /// class modifiers, which restrict use outside the library and change
    /// nothing a single program observes.
    pub(super) fn at_class_modifier(&self) -> bool {
        let modifier = matches!(self.peek(), TokenKind::Final)
            || ["base", "interface", "mixin"]
                .iter()
                .any(|w| self.at_word(w));
        modifier && self.peek_at(1) == Some(&TokenKind::Class)
    }

    /// `const Foo(…);` used as a statement rather than a declaration.
    pub(super) fn at_const_expr_stmt(&self) -> bool {
        self.peek() == &TokenKind::Const
            && matches!(self.peek_at(1), Some(TokenKind::Ident(_)))
            && matches!(
                self.peek_at(2),
                Some(TokenKind::LParen | TokenKind::Dot | TokenKind::Lt)
            )
    }
}
