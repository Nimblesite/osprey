//! Expression and pattern parsing for the Dart flavor frontend.
use super::ast::{
    DartArg, DartExpr, DartFnBody, DartInterpPart, DartParam, DartPattern, DartSwitchArm,
};
use super::lexer;
use super::parser::Parser;
use super::token::{StrPart, TokenKind};

impl Parser {
    pub(super) fn parse_expr(&mut self) -> DartExpr {
        self.parse_assignment(true)
    }

    fn parse_assignment(&mut self, cascades: bool) -> DartExpr {
        if !self.enter() {
            return DartExpr::Int(0);
        }
        let target = if cascades {
            self.parse_cascade()
        } else {
            self.parse_ternary(false)
        };
        let expr = self.parse_assignment_tail(target, cascades);
        self.leave();
        expr
    }

    fn parse_assignment_tail(&mut self, target: DartExpr, cascades: bool) -> DartExpr {
        let pos = self.pos();
        match self.assignment_op() {
            Some(op) => DartExpr::Assign {
                target: Box::new(target),
                op: (!op.is_empty()).then(|| op.to_owned()),
                value: Box::new(self.parse_assignment(cascades)),
                pos,
            },
            None => target,
        }
    }

    fn parse_cascade(&mut self) -> DartExpr {
        let mut expr = self.parse_ternary(true);
        while self.eat(&TokenKind::DotDot) {
            let pos = self.pos();
            let section = self.parse_cascade_section(pos);
            expr = DartExpr::Cascade {
                target: Box::new(expr),
                section: Box::new(section),
                pos,
            };
        }
        expr
    }

    fn parse_cascade_section(&mut self, pos: osprey_ast::Position) -> DartExpr {
        let receiver = DartExpr::CascadeReceiver(pos);
        let first = if self.peek() == &TokenKind::LBracket {
            receiver
        } else {
            DartExpr::Field {
                target: Box::new(receiver),
                field: self.expect_ident("cascade member name"),
            }
        };
        let target = self.parse_postfix_chain(first);
        self.parse_assignment_tail(target, false)
    }

    fn parse_ternary(&mut self, cascades: bool) -> DartExpr {
        let cond = self.parse_null_coalesce();
        if self.eat(&TokenKind::Question) {
            let then_expr = self.parse_assignment(cascades);
            self.expect(&TokenKind::Colon, "`:`");
            let else_expr = self.parse_assignment(cascades);
            return DartExpr::Ternary {
                cond: Box::new(cond),
                then_expr: Box::new(then_expr),
                else_expr: Box::new(else_expr),
            };
        }
        cond
    }

    fn parse_null_coalesce(&mut self) -> DartExpr {
        let mut left = self.parse_or();
        while self.peek() == &TokenKind::QuestionQuestion {
            let pos = self.pos();
            self.bump();
            let right = self.parse_or();
            left = DartExpr::Binary {
                op: "??".to_owned(),
                left: Box::new(left),
                right: Box::new(right),
                pos,
            };
        }
        left
    }

    fn parse_or(&mut self) -> DartExpr {
        let mut left = self.parse_and();
        while self.peek() == &TokenKind::PipePipe {
            let pos = self.pos();
            self.bump();
            let right = self.parse_and();
            left = DartExpr::Binary {
                op: "||".to_owned(),
                left: Box::new(left),
                right: Box::new(right),
                pos,
            };
        }
        left
    }

    fn parse_and(&mut self) -> DartExpr {
        let mut left = self.parse_equality();
        while self.peek() == &TokenKind::AmpAmp {
            let pos = self.pos();
            self.bump();
            let right = self.parse_equality();
            left = DartExpr::Binary {
                op: "&&".to_owned(),
                left: Box::new(left),
                right: Box::new(right),
                pos,
            };
        }
        left
    }

    fn parse_equality(&mut self) -> DartExpr {
        let mut left = self.parse_comparison();
        while matches!(self.peek(), TokenKind::EqEq | TokenKind::BangEq) {
            let pos = self.pos();
            let op = if self.advance().kind == TokenKind::EqEq {
                "=="
            } else {
                "!="
            };
            let right = self.parse_comparison();
            left = DartExpr::Binary {
                op: op.to_owned(),
                left: Box::new(left),
                right: Box::new(right),
                pos,
            };
        }
        left
    }

    fn parse_comparison(&mut self) -> DartExpr {
        let mut left = self.parse_bitwise_or();
        while matches!(
            self.peek(),
            TokenKind::Lt | TokenKind::LtEq | TokenKind::Gt | TokenKind::GtEq
        ) {
            let pos = self.pos();
            let op = match self.advance().kind {
                TokenKind::Lt => "<",
                TokenKind::LtEq => "<=",
                TokenKind::Gt => ">",
                _ => ">=",
            };
            let right = self.parse_bitwise_or();
            left = DartExpr::Binary {
                op: op.to_owned(),
                left: Box::new(left),
                right: Box::new(right),
                pos,
            };
        }
        loop {
            let pos = self.pos();
            if self.eat(&TokenKind::As) {
                let ty = self.parse_test_type();
                left = DartExpr::Cast {
                    expr: Box::new(left),
                    ty,
                    pos,
                };
            } else if self.at_word("is") {
                self.bump();
                let negated = self.eat(&TokenKind::Bang);
                let ty = self.parse_test_type();
                if matches!(&left, DartExpr::Ident(name) if name == "this") {
                    if let Some(tests) = &mut self.receiver_tests {
                        tests.push(ty.clone());
                    }
                }
                left = DartExpr::Is {
                    expr: Box::new(left),
                    ty,
                    negated,
                    pos,
                };
            } else {
                return left;
            }
        }
    }

    pub(super) fn parse_additive(&mut self) -> DartExpr {
        let mut left = self.parse_multiplicative();
        while matches!(self.peek(), TokenKind::Plus | TokenKind::Minus) {
            let pos = self.pos();
            let op = if self.advance().kind == TokenKind::Plus {
                "+"
            } else {
                "-"
            };
            let right = self.parse_multiplicative();
            left = DartExpr::Binary {
                op: op.to_owned(),
                left: Box::new(left),
                right: Box::new(right),
                pos,
            };
        }
        left
    }

    fn parse_multiplicative(&mut self) -> DartExpr {
        let mut left = self.parse_unary();
        while matches!(
            self.peek(),
            TokenKind::Star | TokenKind::Slash | TokenKind::TildeSlash | TokenKind::Percent
        ) {
            let pos = self.pos();
            let op = match self.advance().kind {
                TokenKind::Star => "*",
                TokenKind::Slash | TokenKind::TildeSlash => "/",
                _ => "%",
            };
            let right = self.parse_unary();
            left = DartExpr::Binary {
                op: op.to_owned(),
                left: Box::new(left),
                right: Box::new(right),
                pos,
            };
        }
        left
    }

    fn parse_unary(&mut self) -> DartExpr {
        if self.at_word("throw") {
            self.bump();
            return DartExpr::Throw(Box::new(self.parse_expr()));
        }
        // [FLAVOR-DART-ASYNC] `await e` is `e`: Osprey has no futures, so the
        // awaited call has already completed. `await` followed by an operator
        // or terminator stays an ordinary identifier.
        if self.at_word("await") && self.peek_at(1).is_some_and(starts_operand) {
            self.bump();
            return self.parse_unary();
        }
        if self.peek() == &TokenKind::Tilde {
            self.bump();
            return DartExpr::Unary {
                op: "~".to_owned(),
                operand: Box::new(self.parse_unary()),
            };
        }
        if let Some(op) = self.step_op() {
            let pos = self.pos();
            self.bump();
            return step(self.parse_unary(), op, pos);
        }
        if matches!(self.peek(), TokenKind::Bang | TokenKind::Minus) {
            let op = if self.advance().kind == TokenKind::Bang {
                "!"
            } else {
                "-"
            };
            let operand = self.parse_unary();
            return DartExpr::Unary {
                op: op.to_owned(),
                operand: Box::new(operand),
            };
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> DartExpr {
        let primary = self.parse_primary();
        self.parse_postfix_chain(primary)
    }

    /// The selectors after `expr`; a `?.` takes the rest of the chain into a
    /// [`DartExpr::NullAware`] so the whole chain short-circuits on `null`.
    fn parse_postfix_chain(&mut self, mut expr: DartExpr) -> DartExpr {
        loop {
            let pos = self.pos();
            if self.eat(&TokenKind::Bang) {
                expr = DartExpr::NullCheck(Box::new(expr), pos);
                continue;
            }
            if let Some(op) = self.step_op() {
                self.bump();
                return step(expr, op, pos);
            }
            if matches!(
                self.peek(),
                TokenKind::QuestionDot | TokenKind::QuestionBracket
            ) {
                return self.parse_null_aware(expr);
            }
            if self.eat(&TokenKind::Dot) {
                if self.eat(&TokenKind::New) {
                    expr = DartExpr::ConstructorTearOff {
                        target: Box::new(expr),
                        pos,
                    };
                    continue;
                }
                let field = self.expect_ident("member name");
                expr = DartExpr::Field {
                    target: Box::new(expr),
                    field,
                };
                continue;
            }
            if self.peek() == &TokenKind::LParen {
                let args = self.parse_call_args();
                expr = DartExpr::Call {
                    callee: Box::new(expr),
                    type_args: Vec::new(),
                    args,
                    pos,
                };
                continue;
            }
            if self.peek() == &TokenKind::Lt {
                if let Some(type_args) = self.try_parse_call_type_args() {
                    if !matches!(self.peek(), TokenKind::LParen | TokenKind::Dot) {
                        // `PopupMenuButton<String>` as a value.
                        return DartExpr::Unlowered {
                            construct: "generic type literals",
                            pos,
                        };
                    }
                    // `List<int>.generate(…)`: the class's type arguments
                    // apply to the named constructor call that follows.
                    if self.eat(&TokenKind::Dot) {
                        expr = DartExpr::Field {
                            target: Box::new(expr),
                            field: self.expect_ident("constructor name"),
                        };
                    }
                    let args = self.parse_call_args();
                    expr = DartExpr::Call {
                        callee: Box::new(expr),
                        type_args,
                        args,
                        pos,
                    };
                    continue;
                }
            }
            if self.eat(&TokenKind::LBracket) {
                let index = self.parse_expr();
                self.expect(&TokenKind::RBracket, "`]`");
                expr = DartExpr::Index {
                    target: Box::new(expr),
                    index: Box::new(index),
                    pos,
                };
                continue;
            }
            break;
        }
        expr
    }

    /// `target?.member…` or `target?[index]…`: the rest of the chain applies
    /// to a binder and short-circuits to `null` ([FLAVOR-DART-NULLABLE]).
    fn parse_null_aware(&mut self, target: DartExpr) -> DartExpr {
        let binder = format!("__nullAware{}", self.idx);
        let bound = Box::new(DartExpr::Ident(binder.clone()));
        let selected = if self.eat(&TokenKind::QuestionDot) {
            DartExpr::Field {
                target: bound,
                field: self.expect_ident("member name"),
            }
        } else {
            let pos = self.pos();
            self.bump();
            let index = self.parse_expr();
            self.expect(&TokenKind::RBracket, "`]`");
            DartExpr::Index {
                target: bound,
                index: Box::new(index),
                pos,
            }
        };
        DartExpr::NullAware {
            target: Box::new(target),
            binder,
            rest: Box::new(self.parse_postfix_chain(selected)),
        }
    }

    /// The `+`/`-` of a `++`/`--` that is next, without consuming it.
    fn step_op(&self) -> Option<&'static str> {
        match self.peek() {
            TokenKind::PlusPlus => Some("+"),
            TokenKind::MinusMinus => Some("-"),
            _ => None,
        }
    }

    fn try_parse_call_type_args(&mut self) -> Option<Vec<super::ast::DartType>> {
        let saved = self.idx;
        let saved_errs = self.errors.len();
        self.bump();
        let mut args = Vec::new();
        while !matches!(self.peek(), TokenKind::Gt | TokenKind::Eof) {
            args.push(self.parse_type());
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        if self.eat(&TokenKind::Gt)
            && self.errors.len() == saved_errs
            && matches!(
                self.peek(),
                TokenKind::LParen
                    | TokenKind::Dot
                    | TokenKind::RParen
                    | TokenKind::Comma
                    | TokenKind::RBracket
                    | TokenKind::Semi
            )
        {
            Some(args)
        } else {
            self.idx = saved;
            self.errors.truncate(saved_errs);
            None
        }
    }

    pub(super) fn parse_call_args(&mut self) -> Vec<DartArg> {
        let mut args = Vec::new();
        self.expect(&TokenKind::LParen, "`(`");
        while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
            let name = if matches!(self.peek(), TokenKind::Ident(_))
                && self.peek_at(1) == Some(&TokenKind::Colon)
            {
                let label = self.expect_ident("argument name");
                self.bump();
                Some(label)
            } else {
                None
            };
            let value = self.parse_expr();
            args.push(DartArg { name, value });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`)`");
        args
    }

    fn parse_primary(&mut self) -> DartExpr {
        let pos = self.pos();
        match self.peek().clone() {
            TokenKind::Const | TokenKind::New => {
                self.bump();
                self.parse_postfix()
            }
            TokenKind::IntLit(n) => {
                self.bump();
                DartExpr::Int(n)
            }
            TokenKind::FloatLit(f) => {
                self.bump();
                DartExpr::Float(f)
            }
            TokenKind::True => {
                self.bump();
                DartExpr::Bool(true)
            }
            TokenKind::False => {
                self.bump();
                DartExpr::Bool(false)
            }
            TokenKind::Null => {
                self.bump();
                DartExpr::Null
            }
            TokenKind::StrLit(_) | TokenKind::Interpolated(_) => self.parse_adjacent_strings(),
            TokenKind::Dot => {
                // Dart 3.10 dot shorthand `.ltr`: the member of the context type.
                self.bump();
                DartExpr::DotShorthand {
                    member: self.expect_ident("member name"),
                    pos,
                }
            }
            TokenKind::Super => {
                self.bump();
                DartExpr::Ident("super".to_owned())
            }
            TokenKind::This => {
                self.bump();
                DartExpr::Ident("this".to_owned())
            }
            TokenKind::Ident(name) => {
                self.bump();
                DartExpr::Ident(name)
            }
            TokenKind::LBracket => self.parse_list_literal(pos, None),
            TokenKind::Lt => self.try_parse_typed_collection().unwrap_or_else(|| {
                self.error_here("unexpected `<`");
                self.bump();
                DartExpr::Int(0)
            }),
            TokenKind::Symbol(_) => self.try_parse_symbol().unwrap_or(DartExpr::Int(0)),
            TokenKind::LBrace => self.parse_map_literal(),
            TokenKind::Switch => self.parse_switch_expr(),
            TokenKind::LParen => self.parse_paren_or_lambda(pos),
            other => {
                if let Some(name) = other.builtin_identifier() {
                    self.bump();
                    DartExpr::Ident(name.to_owned())
                } else {
                    self.error_here("expected expression");
                    self.bump();
                    DartExpr::Int(0)
                }
            }
        }
    }

    /// Adjacent string literals, which Dart concatenates: one `Str` when
    /// none interpolates, else one `Interpolated`.
    fn parse_adjacent_strings(&mut self) -> DartExpr {
        let mut parts = Vec::new();
        loop {
            match self.peek().clone() {
                TokenKind::StrLit(text) => parts.push(DartInterpPart::Text(text)),
                TokenKind::Interpolated(pieces) => {
                    for piece in pieces {
                        parts.push(self.interp_part(piece));
                    }
                }
                _ => break,
            }
            self.bump();
        }
        if parts.iter().all(|p| matches!(p, DartInterpPart::Text(_))) {
            let text = parts
                .into_iter()
                .filter_map(|p| match p {
                    DartInterpPart::Text(t) => Some(t),
                    DartInterpPart::Expr(_) => None,
                })
                .collect();
            return DartExpr::Str(text);
        }
        DartExpr::Interpolated(parts)
    }

    fn interp_part(&mut self, part: StrPart) -> DartInterpPart {
        match part {
            StrPart::Text(t) => DartInterpPart::Text(t),
            StrPart::Ident(id) => DartInterpPart::Expr(DartExpr::Ident(id)),
            StrPart::Expr(src, p) => {
                let lexed = lexer::lex(&src);
                self.errors.extend(lexed.errors);
                let mut sub = Parser::new(lexed.tokens);
                let e = sub.parse_expr();
                for mut err in sub.errors {
                    err.position = p;
                    self.errors.push(err);
                }
                DartInterpPart::Expr(e)
            }
        }
    }

    pub(super) fn parse_list_literal(
        &mut self,
        pos: osprey_ast::Position,
        ty: Option<super::ast::DartType>,
    ) -> DartExpr {
        let items = self.parse_list_literal_in(&TokenKind::LBracket, &TokenKind::RBracket);
        DartExpr::List(items, pos, ty)
    }

    pub(super) fn parse_map_literal(&mut self) -> DartExpr {
        self.expect(&TokenKind::LBrace, "`{`");
        let mut entries = Vec::new();
        while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
            let k = self.parse_expr();
            self.expect(&TokenKind::Colon, "`:`");
            let v = self.parse_expr();
            entries.push((k, v));
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RBrace, "`}`");
        DartExpr::Map(entries)
    }

    fn parse_paren_or_lambda(&mut self, pos: osprey_ast::Position) -> DartExpr {
        let saved = self.idx;
        let saved_errs = self.errors.len();
        if let Some(params) = self.try_parse_lambda_params() {
            if self.eat_body_modifier() {
                let _ = self.parse_optional_fn_body();
                return DartExpr::Unlowered {
                    construct: "generator functions",
                    pos,
                };
            }
            if self.eat(&TokenKind::Arrow) {
                let expr = self.parse_expr();
                return DartExpr::Lambda {
                    params,
                    body: Box::new(DartFnBody::Expr(expr)),
                    pos,
                };
            }
            if self.peek() == &TokenKind::LBrace {
                let stmts = self.parse_block();
                return DartExpr::Lambda {
                    params,
                    body: Box::new(DartFnBody::Block(stmts, pos)),
                    pos,
                };
            }
        }
        self.idx = saved;
        self.errors.truncate(saved_errs);
        self.expect(&TokenKind::LParen, "`(`");
        if self.eat(&TokenKind::RParen) {
            return DartExpr::Record(Vec::new());
        }
        let expr = self.parse_expr();
        if self.eat(&TokenKind::Comma) {
            return DartExpr::Record(self.parse_record_tail(expr, Self::parse_expr));
        }
        self.expect(&TokenKind::RParen, "`)`");
        expr
    }

    fn parse_record_tail<T>(&mut self, first: T, parse_item: fn(&mut Self) -> T) -> Vec<T> {
        let mut items = vec![first];
        while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
            items.push(parse_item(self));
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`)`");
        items
    }

    /// A lambda's parameter list, when a lambda body follows it; else `None`
    /// with the parser rewound.
    fn try_parse_lambda_params(&mut self) -> Option<Vec<DartParam>> {
        let saved = self.idx;
        let saved_errs = self.errors.len();
        let params = self.parse_params();
        let at_body = matches!(self.peek(), TokenKind::Arrow | TokenKind::LBrace)
            || self.at_word("async")
            || self.at_word("sync");
        if at_body && self.errors.len() == saved_errs {
            return Some(params);
        }
        self.idx = saved;
        self.errors.truncate(saved_errs);
        None
    }

    /// The type after `is` / `as`. Its trailing `?` is the conditional
    /// operator, not nullability, when an operand follows it:
    /// `flags is int ? a : b`.
    fn parse_test_type(&mut self) -> super::ast::DartType {
        let ty = self.parse_type();
        let ends_in_question = self.idx > 0
            && self.tokens.get(self.idx - 1).map(|t| &t.kind) == Some(&TokenKind::Question);
        match ty {
            super::ast::DartType::Nullable(inner)
                if ends_in_question && starts_operand(self.peek()) =>
            {
                self.idx -= 1;
                *inner
            }
            ty => ty,
        }
    }

    fn parse_switch_expr(&mut self) -> DartExpr {
        let pos = self.pos();
        self.bump();
        self.expect(&TokenKind::LParen, "`(`");
        let scrutinee = self.parse_expr();
        self.expect(&TokenKind::RParen, "`)`");
        self.expect(&TokenKind::LBrace, "`{`");
        let mut arms = Vec::new();
        while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
            let pattern = self.parse_pattern();
            let guard = if self.at_word("when") {
                self.bump();
                Some(self.parse_expr())
            } else {
                None
            };
            self.expect(&TokenKind::Arrow, "`=>`");
            let body = self.parse_expr();
            arms.push(DartSwitchArm {
                pattern,
                guard,
                body,
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RBrace, "`}`");
        DartExpr::SwitchExpr {
            scrutinee: Box::new(scrutinee),
            arms,
            pos,
        }
    }

    pub(super) fn parse_pattern(&mut self) -> DartPattern {
        let first = self.parse_pattern_atom();
        if !self.eat(&TokenKind::PipePipe) {
            return first;
        }
        let mut alternatives = vec![first];
        loop {
            alternatives.push(self.parse_pattern_atom());
            if !self.eat(&TokenKind::PipePipe) {
                return DartPattern::Or(alternatives);
            }
        }
    }

    fn parse_pattern_atom(&mut self) -> DartPattern {
        match self.peek().clone() {
            TokenKind::LParen => self.parse_grouped_pattern(),
            TokenKind::Var | TokenKind::Final => {
                let keyword = self.advance();
                let ty = (keyword.kind == TokenKind::Final)
                    .then(|| self.try_parse_type_before_ident())
                    .flatten();
                let name = self.expect_ident("pattern binding");
                if let Some(ty) = ty {
                    DartPattern::TypedBinding {
                        name,
                        ty,
                        pos: keyword.pos,
                    }
                } else if name == "_" {
                    DartPattern::Wildcard
                } else {
                    DartPattern::Binding(name)
                }
            }
            TokenKind::Ident(name) if name == "_" => {
                self.bump();
                DartPattern::Wildcard
            }
            TokenKind::Ident(name) if self.peek_at(1) == Some(&TokenKind::Dot) => {
                self.bump();
                self.bump();
                let member = self.expect_ident("variant name");
                DartPattern::Qualified(name, member)
            }
            TokenKind::Ident(name) if self.peek_at(1) == Some(&TokenKind::LParen) => {
                self.bump();
                self.bump();
                let mut fields = Vec::new();
                while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
                    let _final = self.eat(&TokenKind::Final);
                    let _var = self.eat(&TokenKind::Var);
                    let field = self.expect_ident("pattern field");
                    let binding = if self.eat(&TokenKind::Colon) {
                        let _ = self.eat(&TokenKind::Final);
                        let _ = self.eat(&TokenKind::Var);
                        let _ = self.try_parse_type_before_ident();
                        self.expect_ident("pattern binding")
                    } else {
                        field.clone()
                    };
                    fields.push((field, binding));
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RParen, "`)`");
                DartPattern::Variant { name, fields }
            }
            _ => DartPattern::Literal(self.parse_and()),
        }
    }

    fn parse_grouped_pattern(&mut self) -> DartPattern {
        if !self.enter() {
            return DartPattern::Wildcard;
        }
        self.bump();
        let pattern = if self.eat(&TokenKind::RParen) {
            DartPattern::Record(Vec::new())
        } else {
            let first = self.parse_pattern();
            if self.eat(&TokenKind::Comma) {
                DartPattern::Record(self.parse_record_tail(first, Self::parse_pattern))
            } else {
                self.expect(&TokenKind::RParen, "`)`");
                first
            }
        };
        self.leave();
        pattern
    }
}

/// Whether `kind` can begin the operand of a prefix `await` ([FLAVOR-DART-ASYNC]).
/// `++target` / `target++` as `target op= 1`.
fn step(target: DartExpr, op: &str, pos: osprey_ast::Position) -> DartExpr {
    DartExpr::Assign {
        target: Box::new(target),
        op: Some(op.to_owned()),
        value: Box::new(DartExpr::Int(1)),
        pos,
    }
}

fn starts_operand(kind: &TokenKind) -> bool {
    matches!(
        kind,
        TokenKind::Ident(_)
            | TokenKind::IntLit(_)
            | TokenKind::FloatLit(_)
            | TokenKind::StrLit(_)
            | TokenKind::Interpolated(_)
            | TokenKind::True
            | TokenKind::False
            | TokenKind::Null
            | TokenKind::This
            | TokenKind::Const
            | TokenKind::New
            | TokenKind::Switch
            | TokenKind::LParen
            | TokenKind::LBracket
            | TokenKind::LBrace
            | TokenKind::Lt
            | TokenKind::Minus
            | TokenKind::Tilde
            | TokenKind::Dot
            | TokenKind::Symbol(_)
            | TokenKind::Bang
    )
}
