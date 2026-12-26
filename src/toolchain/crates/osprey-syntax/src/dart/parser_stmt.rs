//! Dart statements beyond declarations, `if`, `switch` and `return`: loops,
//! `try`, jumps, `assert` and assignment to fields or indexes. Each parses to
//! the Dart CST; lowering rejects any it cannot lower yet ([FLAVOR-DART-CST]).
use super::ast::{
    DartCatch, DartExpr, DartForIn, DartForParts, DartLoop, DartParam, DartStmt, DartTry, DartType,
};
use super::parser::Parser;
use super::token::TokenKind;
use super::written_params::with_copies;
use osprey_ast::Position;

pub(super) enum ForHead {
    ForIn(DartParam, DartExpr, bool),
    /// `for (final (i, x) in xs.indexed)`: the index binder, the element
    /// binder and `xs` ([FLAVOR-DART-FOR-INDEXED]).
    ForInIndexed(DartParam, DartParam, DartExpr),
    CStyle(DartForParts),
}

impl Parser {
    /// A statement introduced by a keyword this module owns, if one is next.
    pub(super) fn try_parse_control_stmt(&mut self) -> Option<DartStmt> {
        let pos = self.pos();
        match self.peek() {
            TokenKind::For => Some(self.parse_for(pos)),
            _ if self.at_word("await") && self.peek_at(1) == Some(&TokenKind::For) => {
                Some(self.parse_for(pos))
            }
            _ if self.at_word("yield") && self.peek_at(1).is_some_and(|t| t != &TokenKind::Eq) => {
                Some(self.parse_yield(pos))
            }
            TokenKind::While => Some(self.parse_while(pos)),
            TokenKind::Break => Some(self.parse_break_or_continue(pos)),
            _ if self.at_word("do") => Some(self.parse_do(pos)),
            _ if self.at_word("try") => Some(self.parse_try(pos)),
            _ if self.at_word("continue") => Some(self.parse_break_or_continue(pos)),
            _ if self.at_word("rethrow") => {
                self.bump();
                self.expect(&TokenKind::Semi, "`;`");
                Some(DartStmt::Rethrow(pos))
            }
            _ if self.at_word("assert") => Some(self.parse_assert(pos)),
            _ => None,
        }
    }

    fn parse_for(&mut self, pos: Position) -> DartStmt {
        let asynchronous = self.at_word("await");
        let head = self.parse_for_head();
        let body = self.parse_loop_body();
        match head {
            ForHead::ForIn(variable, iterable, true) if !asynchronous => {
                DartStmt::ForIn(DartForIn {
                    body: with_copies([&variable], body, pos),
                    variable,
                    iterable,
                    index: None,
                    pos,
                })
            }
            ForHead::ForInIndexed(index, variable, iterable) if !asynchronous => {
                DartStmt::ForIn(DartForIn {
                    body: with_copies([&variable, &index], body, pos),
                    variable,
                    iterable,
                    index: Some(Box::new(index)),
                    pos,
                })
            }
            ForHead::ForIn(_, _, _) | ForHead::ForInIndexed(..) => DartStmt::Unlowered {
                construct: "`for`-`in` with an existing variable or asynchronous iterator",
                pos,
            },
            ForHead::CStyle(_) if asynchronous => DartStmt::Unlowered {
                construct: "`await for` loops",
                pos,
            },
            ForHead::CStyle(parts) => DartStmt::Loop(DartLoop {
                init: parts.init.map_or_else(Vec::new, |init| vec![*init]),
                condition: parts.condition.map(|condition| *condition),
                updates: parts.updates,
                body,
                test_after: false,
                pos,
            }),
        }
    }

    /// Parse a loop header and preserve either `for`-`in` or C-style `for` parts.
    pub(super) fn parse_for_head(&mut self) -> ForHead {
        let _ = self.at_word("await") && {
            self.bump();
            true
        };
        self.bump();
        self.expect(&TokenKind::LParen, "`(`");
        let head = match self.for_in_head() {
            Some(head) => head,
            None => ForHead::CStyle(self.parse_for_parts()),
        };
        self.expect(&TokenKind::RParen, "`)`");
        head
    }

    /// `for (final x in xs)` / `for (T x in xs)` / `for (x in xs)`.
    fn for_in_head(&mut self) -> Option<ForHead> {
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
                let variable = plain_param(name, ty);
                return Some(ForHead::ForIn(variable, self.parse_expr(), declares));
            }
        }
        self.idx = saved;
        self.errors.truncate(saved_errs);
        self.pattern_for_in_head(saved_errs)
    }

    /// `for (final (i, x) in xs.indexed)` walks `xs` with its index; any
    /// other pattern reports as not declaring.
    fn pattern_for_in_head(&mut self, saved_errs: usize) -> Option<ForHead> {
        let saved = self.idx;
        if !matches!(self.peek(), TokenKind::Final | TokenKind::Var) || !self.pattern_follows(1) {
            return None;
        }
        self.bump();
        let pattern = self.parse_pattern();
        if self.errors.len() == saved_errs && self.eat(&TokenKind::In) {
            let iterable = self.parse_expr();
            return Some(match (record_binders(&pattern), iterable) {
                (Some([index, item]), DartExpr::Field { target, field }) if field == "indexed" => {
                    ForHead::ForInIndexed(index, item, *target)
                }
                (_, iterable) => ForHead::ForIn(plain_param("_".to_owned(), None), iterable, false),
            });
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
    fn parse_for_parts(&mut self) -> DartForParts {
        let init = (!self.eat(&TokenKind::Semi)).then(|| Box::new(self.parse_stmt()));
        let condition = if self.eat(&TokenKind::Semi) {
            None
        } else {
            let cond = self.parse_expr();
            self.expect(&TokenKind::Semi, "`;`");
            Some(Box::new(cond))
        };
        let mut updates = Vec::new();
        while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
            updates.push(self.parse_expr());
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        DartForParts {
            init,
            condition,
            updates,
        }
    }

    fn parse_while(&mut self, pos: Position) -> DartStmt {
        self.bump();
        let condition = self.parse_paren_expr();
        let body = self.parse_loop_body();
        while_loop(condition, body, false, pos)
    }

    fn parse_do(&mut self, pos: Position) -> DartStmt {
        self.bump();
        let body = self.parse_loop_body();
        self.expect(&TokenKind::While, "`while`");
        let condition = self.parse_paren_expr();
        self.expect(&TokenKind::Semi, "`;`");
        while_loop(condition, body, true, pos)
    }

    fn parse_paren_expr(&mut self) -> DartExpr {
        self.expect(&TokenKind::LParen, "`(`");
        let expr = self.parse_expr();
        self.expect(&TokenKind::RParen, "`)`");
        expr
    }

    /// `break;` or `continue;`; a labeled jump is left to lowering to reject.
    fn parse_break_or_continue(&mut self, pos: Position) -> DartStmt {
        let is_break = self.peek() == &TokenKind::Break;
        self.bump();
        let labeled = self.at_identifier() && {
            self.bump();
            true
        };
        self.expect(&TokenKind::Semi, "`;`");
        match (labeled, is_break) {
            (true, _) => DartStmt::Unlowered {
                construct: "labeled `break` and `continue`",
                pos,
            },
            (false, true) => DartStmt::Break(pos),
            (false, false) => DartStmt::Continue(pos),
        }
    }

    fn parse_loop_body(&mut self) -> Vec<DartStmt> {
        if self.peek() == &TokenKind::LBrace {
            self.parse_block()
        } else {
            vec![self.parse_stmt()]
        }
    }

    /// `try { } on T catch (e, s) { } finally { }`.
    fn parse_try(&mut self, pos: Position) -> DartStmt {
        self.bump();
        let body = self.parse_block();
        let mut catches = Vec::new();
        while self.at_word("on") || self.at_word("catch") {
            catches.push(self.parse_catch());
        }
        let finally = self.at_word("finally").then(|| {
            self.bump();
            self.parse_block()
        });
        DartStmt::Try(DartTry {
            body,
            catches,
            finally,
            pos,
        })
    }

    /// `on T`, `catch (e)`, `catch (e, s)` or `on T catch (e, s)`, then the body.
    fn parse_catch(&mut self) -> DartCatch {
        let pos = self.pos();
        let on = self.at_word("on").then(|| {
            self.bump();
            let ty = self.parse_type();
            self.record_tested_type(&ty);
            ty
        });
        let (mut exception, mut stack) = (None, None);
        if self.at_word("catch") {
            self.bump();
            self.expect(&TokenKind::LParen, "`(`");
            exception = Some(self.expect_ident("exception name"));
            if self.eat(&TokenKind::Comma) {
                stack = Some(self.expect_ident("stack trace name"));
            }
            self.expect(&TokenKind::RParen, "`)`");
        }
        DartCatch {
            on,
            exception,
            stack,
            body: self.parse_block(),
            pos,
        }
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
        let stmt = expr_stmt(self.parse_expr(), pos);
        self.expect(&TokenKind::Semi, "`;`");
        stmt
    }

    /// `final [a, b] = e;` or `var (x, y) = e;`: a destructuring
    /// declaration, which lowering does not support yet.
    pub(super) fn parse_pattern_var_decl(&mut self) -> DartStmt {
        let pos = self.pos();
        self.bump();
        drop(self.parse_pattern());
        self.expect(&TokenKind::Eq, "`=`");
        drop(self.parse_expr());
        self.expect(&TokenKind::Semi, "`;`");
        DartStmt::Unlowered {
            construct: "pattern variable declarations",
            pos,
        }
    }

    /// `yield e;` / `yield* e;` in a generator body: desugars to appending to
    /// [`super::parser::YIELD_ACC`].
    fn parse_yield(&mut self, pos: Position) -> DartStmt {
        self.bump();
        let star = self.eat(&TokenKind::Star);
        let expr = self.parse_expr();
        self.expect(&TokenKind::Semi, "`;`");
        if !self.in_generator {
            return DartStmt::Unlowered {
                construct: "`yield`",
                pos,
            };
        }
        let acc = super::parser::YIELD_ACC.to_owned();
        if star {
            const ITEM: &str = "__dart#yield_item";
            let append = yield_append(&acc, DartExpr::Ident(ITEM.to_owned()), pos);
            return DartStmt::ForIn(DartForIn {
                variable: plain_param(ITEM.to_owned(), None),
                iterable: expr,
                index: None,
                body: vec![append],
                pos,
            });
        }
        super::assign_hoist::hoist_leading_assign(expr, pos, |value| yield_append(&acc, value, pos))
    }
}

fn yield_append(acc: &str, value: DartExpr, pos: Position) -> DartStmt {
    DartStmt::Assign {
        name: acc.to_owned(),
        op: None,
        value: DartExpr::Call {
            callee: Box::new(DartExpr::Ident("listAppend".to_owned())),
            type_args: Vec::new(),
            args: vec![
                super::ast::DartArg {
                    name: None,
                    value: DartExpr::Ident(acc.to_owned()),
                },
                super::ast::DartArg { name: None, value },
            ],
            pos,
        },
        pos,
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
            Some(TokenKind::Final | TokenKind::Abstract)
        ) || self
            .peek_at(offset)
            .is_some_and(|kind| matches!(kind, TokenKind::Ident(word) if matches!(word.as_str(), "base" | "interface" | "mixin" | "sealed")))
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

/// `expr` run as a statement: an assignment becomes an assignment statement to
/// the variable, field or index it names, so `e;` and the arrow body `=> e` of
/// a callback whose result is discarded mean the same.
pub(super) fn expr_stmt(expr: DartExpr, pos: Position) -> DartStmt {
    match expr {
        DartExpr::Assign {
            target, op, value, ..
        } => assignment_stmt(*target, op, *value, pos),
        expr => {
            super::assign_hoist::hoist_leading_assign(expr, pos, |expr| DartStmt::Expr(expr, pos))
        }
    }
}

/// [FLAVOR-DART-CHAINED-ASSIGN] The assignment statement `target op= value`.
/// A chain `a = b = v;` whose targets read back without side effects (a
/// variable, or a field of one) desugars to `{ b = v; a = b; }`; a block's
/// assignments reach the code after it, as Dart's do.
pub(super) fn assignment_stmt(
    target: DartExpr,
    op: Option<String>,
    value: DartExpr,
    pos: Position,
) -> DartStmt {
    if let DartExpr::Assign {
        target: inner,
        op: None,
        value: inner_value,
        postfix: false,
        ..
    } = &value
        && op.is_none()
        && [inner, &target]
            .into_iter()
            .all(super::assign_hoist::reads_back)
    {
        let first = assignment_stmt(*inner.clone(), None, *inner_value.clone(), pos);
        let second = assignment_stmt(target, None, *inner.clone(), pos);
        return DartStmt::Block(vec![first, second], pos);
    }
    match target {
        DartExpr::Ident(name) => DartStmt::Assign {
            name,
            op,
            value,
            pos,
        },
        target => DartStmt::MemberAssign {
            target,
            op,
            value,
            pos,
        },
    }
}

fn plain_param(name: String, ty: Option<DartType>) -> DartParam {
    DartParam {
        name,
        ty,
        is_named: false,
        is_optional: false,
        formal: super::ast::ParamFormal::Plain,
        default: None,
    }
}

/// The two binders of `(i, x)` / `(int i, T x)`; a bare name binds in a
/// `final`/`var` declaration.
fn record_binders(pattern: &super::ast::DartPattern) -> Option<[DartParam; 2]> {
    use super::ast::DartPattern;
    let DartPattern::Record(slots) = pattern else {
        return None;
    };
    let binder = |slot: &DartPattern| match slot {
        DartPattern::Binding(name) | DartPattern::Literal(DartExpr::Ident(name)) => {
            Some(plain_param(name.clone(), None))
        }
        DartPattern::TypedBinding { name, ty, .. } => {
            Some(plain_param(name.clone(), Some(ty.clone())))
        }
        _ => None,
    };
    match slots.as_slice() {
        [index, item] => Some([binder(index)?, binder(item)?]),
        _ => None,
    }
}

fn while_loop(
    condition: DartExpr,
    body: Vec<DartStmt>,
    test_after: bool,
    pos: Position,
) -> DartStmt {
    DartStmt::Loop(DartLoop {
        init: Vec::new(),
        condition: Some(condition),
        updates: Vec::new(),
        body,
        test_after,
        pos,
    })
}
