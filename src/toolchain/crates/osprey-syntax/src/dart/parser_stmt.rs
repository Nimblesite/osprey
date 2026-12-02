//! Dart statements beyond declarations, `if`, `switch` and `return`: loops,
//! `try`, jumps, `assert` and assignment to fields or indexes. Each parses to
//! the Dart CST; lowering rejects any it cannot lower yet ([FLAVOR-DART-CST]).
use super::ast::{DartExpr, DartForIn, DartParam, DartStmt};
use super::parser::Parser;
use super::token::TokenKind;
use osprey_ast::Position;

impl Parser {
    /// A statement introduced by a keyword this module owns, if one is next.
    pub(super) fn try_parse_control_stmt(&mut self) -> Option<DartStmt> {
        let pos = self.pos();
        let construct = match self.peek() {
            TokenKind::For => return Some(self.parse_for(pos)),
            _ if self.at_word("await") && self.peek_at(1) == Some(&TokenKind::For) => {
                return Some(self.parse_for(pos));
            }
            _ if self.at_word("yield") && self.peek_at(1).is_some_and(|t| t != &TokenKind::Eq) => {
                self.parse_yield()
            }
            TokenKind::While => self.parse_while(),
            TokenKind::Break => self.parse_jump("`break`"),
            _ if self.at_word("do") => self.parse_do(),
            _ if self.at_word("try") => self.parse_try(),
            _ if self.at_word("continue") => self.parse_jump("`continue`"),
            _ if self.at_word("rethrow") => self.parse_jump("`rethrow`"),
            _ if self.at_word("assert") => return Some(self.parse_assert(pos)),
            _ => return None,
        };
        Some(DartStmt::Unlowered { construct, pos })
    }

    fn parse_for(&mut self, pos: Position) -> DartStmt {
        let asynchronous = self.at_word("await");
        let head = self.parse_for_head();
        let body = self.parse_loop_body();
        match head {
            Some((variable, iterable, true)) if !asynchronous => DartStmt::ForIn(DartForIn {
                variable,
                iterable,
                body,
                pos,
            }),
            Some(_) => DartStmt::Unlowered {
                construct: "`for`-`in` with an existing variable or asynchronous iterator",
                pos,
            },
            None => DartStmt::Unlowered {
                construct: "`for` loops",
                pos,
            },
        }
    }

    /// Parse a loop header and preserve the iterable and declaration for `for`-`in`.
    pub(super) fn parse_for_head(&mut self) -> Option<(DartParam, DartExpr, bool)> {
        let _ = self.at_word("await") && {
            self.bump();
            true
        };
        self.bump();
        self.expect(&TokenKind::LParen, "`(`");
        let for_in = self.for_in_head();
        if for_in.is_none() {
            self.parse_for_parts();
        }
        self.expect(&TokenKind::RParen, "`)`");
        for_in
    }

    /// `for (final x in xs)` / `for (T x in xs)` / `for (x in xs)`.
    fn for_in_head(&mut self) -> Option<(DartParam, DartExpr, bool)> {
        let saved = self.idx;
        let saved_errs = self.errors.len();
        let declares = matches!(self.peek(), TokenKind::Final | TokenKind::Var) && {
            self.bump();
            true
        };
        let ty = self.try_parse_type_before_ident();
        if matches!(self.peek(), TokenKind::Ident(_)) {
            let name = self.expect_ident("loop variable");
            if self.eat(&TokenKind::In) {
                let declares = declares || ty.is_some();
                let variable = DartParam {
                    name,
                    ty,
                    is_named: false,
                    is_optional: false,
                    formal: super::ast::ParamFormal::Plain,
                    default: None,
                };
                return Some((variable, self.parse_expr(), declares));
            }
        }
        self.idx = saved;
        self.errors.truncate(saved_errs);
        self.pattern_for_in_head(saved_errs)
    }

    /// `for (final (a, b) in xs)` or `for (final T(:x) in xs)`: lowering has
    /// no destructuring loop variable, so the head reports as not declaring.
    fn pattern_for_in_head(&mut self, saved_errs: usize) -> Option<(DartParam, DartExpr, bool)> {
        let saved = self.idx;
        if !matches!(self.peek(), TokenKind::Final | TokenKind::Var) || !self.pattern_follows(1) {
            return None;
        }
        self.bump();
        let _ = self.parse_pattern();
        if self.errors.len() == saved_errs && self.eat(&TokenKind::In) {
            let variable = DartParam {
                name: "_".to_owned(),
                ty: None,
                is_named: false,
                is_optional: false,
                formal: super::ast::ParamFormal::Plain,
                default: None,
            };
            return Some((variable, self.parse_expr(), false));
        }
        self.idx = saved;
        self.errors.truncate(saved_errs);
        None
    }

    /// Whether `final T x`, with `T` possibly a record type, comes next.
    pub(super) fn typed_declarator_follows(&mut self) -> bool {
        let saved = self.idx;
        let saved_errs = self.errors.len();
        self.bump();
        let typed = self.try_parse_type_before_ident().is_some();
        self.idx = saved;
        self.errors.truncate(saved_errs);
        typed
    }

    /// Whether a destructuring pattern starts `offset` tokens ahead.
    pub(super) fn pattern_follows(&self, offset: usize) -> bool {
        match self.peek_at(offset) {
            Some(TokenKind::LParen | TokenKind::LBracket | TokenKind::LBrace) => true,
            Some(TokenKind::Ident(_)) => matches!(
                self.peek_at(offset + 1),
                Some(TokenKind::LParen | TokenKind::Lt | TokenKind::Dot)
            ),
            _ => false,
        }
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
            let _ = self.parse_expr();
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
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

    fn parse_assert(&mut self, pos: Position) -> DartStmt {
        self.bump();
        self.expect(&TokenKind::LParen, "`(`");
        let condition = self.parse_expr();
        let message = if self.eat(&TokenKind::Comma) && self.peek() != &TokenKind::RParen {
            let message = self.parse_expr();
            let _ = self.eat(&TokenKind::Comma);
            Some(message)
        } else {
            None
        };
        self.expect(&TokenKind::RParen, "`)`");
        self.expect(&TokenKind::Semi, "`;`");
        DartStmt::Assert {
            condition,
            message,
            pos,
        }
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
            TokenKind::OpEq(op) => op,
            _ => return None,
        };
        self.bump();
        Some(op)
    }

    /// An expression statement; an assignment becomes an assignment statement
    /// to the variable, field or index it names.
    pub(super) fn finish_expr_stmt(&mut self, pos: Position) -> DartStmt {
        let stmt = match self.parse_expr() {
            DartExpr::Assign {
                target, op, value, ..
            } => match *target {
                DartExpr::Ident(name) => DartStmt::Assign {
                    name,
                    op,
                    value: *value,
                    pos,
                },
                target => DartStmt::MemberAssign {
                    target,
                    op,
                    value: *value,
                    pos,
                },
            },
            expr => DartStmt::Expr(expr, pos),
        };
        self.expect(&TokenKind::Semi, "`;`");
        stmt
    }

    /// `final [a, b] = e;` or `var (x, y) = e;`: a destructuring
    /// declaration, which lowering does not support yet.
    pub(super) fn parse_pattern_var_decl(&mut self) -> DartStmt {
        let pos = self.pos();
        self.bump();
        let _ = self.parse_pattern();
        self.expect(&TokenKind::Eq, "`=`");
        let _ = self.parse_expr();
        self.expect(&TokenKind::Semi, "`;`");
        DartStmt::Unlowered {
            construct: "pattern variable declarations",
            pos,
        }
    }

    /// `yield e;` / `yield* e;` in a generator body.
    fn parse_yield(&mut self) -> &'static str {
        self.bump();
        let _ = self.eat(&TokenKind::Star);
        let _ = self.parse_expr();
        self.expect(&TokenKind::Semi, "`;`");
        "`yield`"
    }
}

impl Parser {
    /// Whether a `class` keyword follows a run of class modifiers such as
    /// `abstract final`, `base mixin` or `final`: Dart 3 class modifiers,
    /// which restrict use outside the library and change nothing a single
    /// program observes.
    pub(super) fn class_ahead(&self) -> bool {
        let mut offset = 0;
        while matches!(
            self.peek_at(offset),
            Some(TokenKind::Final | TokenKind::Sealed | TokenKind::Abstract)
        ) || self
            .peek_at(offset)
            .is_some_and(|kind| matches!(kind, TokenKind::Ident(word) if matches!(word.as_str(), "base" | "interface" | "mixin")))
        {
            offset += 1;
        }
        offset > 0 && self.peek_at(offset) == Some(&TokenKind::Class)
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
