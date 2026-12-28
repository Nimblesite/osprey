//! Dart 3 patterns ([FLAVOR-DART-CST]): logical-or and logical-and,
//! relational, null-check, null-assert and cast patterns, variable, constant,
//! record, list, map and object patterns. Forms lowering does not handle yet
//! parse fully and become `DartPattern::Unlowered`.
use super::ast::{DartExpr, DartPattern};
use super::parser::Parser;
use super::token::TokenKind;
use osprey_ast::Position;

impl Parser {
    pub(super) fn parse_pattern(&mut self) -> DartPattern {
        if !self.enter() {
            return DartPattern::Wildcard;
        }
        let first = self.parse_and_pattern();
        let pattern = if self.peek() == &TokenKind::PipePipe {
            let mut alternatives = vec![first];
            while self.eat(&TokenKind::PipePipe) {
                alternatives.push(self.parse_and_pattern());
            }
            DartPattern::Or(alternatives)
        } else {
            first
        };
        self.leave();
        pattern
    }

    /// `case p when guard`, the guard parsed and returned beside the pattern.
    pub(super) fn parse_guarded_pattern(&mut self) -> (DartPattern, Option<DartExpr>) {
        let pattern = self.parse_pattern();
        let guard = self.at_word("when").then(|| {
            self.bump();
            self.parse_expr()
        });
        (pattern, guard)
    }

    /// `case p when g` after an `if` condition, when one is there.
    pub(super) fn parse_if_case(&mut self) -> Option<(DartPattern, Option<DartExpr>)> {
        self.eat(&TokenKind::Case)
            .then(|| self.parse_guarded_pattern())
    }

    fn parse_and_pattern(&mut self) -> DartPattern {
        let pos = self.pos();
        let first = self.parse_relational_pattern();
        if self.peek() != &TokenKind::AmpAmp {
            return first;
        }
        while self.eat(&TokenKind::AmpAmp) {
            drop(self.parse_relational_pattern());
        }
        unlowered("logical-and patterns", pos)
    }

    fn parse_relational_pattern(&mut self) -> DartPattern {
        let pos = self.pos();
        let relational = matches!(
            self.peek(),
            TokenKind::EqEq
                | TokenKind::BangEq
                | TokenKind::Lt
                | TokenKind::LtEq
                | TokenKind::Gt
                | TokenKind::GtEq
        );
        if !relational {
            return self.parse_postfix_pattern();
        }
        self.bump();
        drop(self.parse_bitwise_or());
        unlowered("relational patterns", pos)
    }

    /// A primary pattern followed by `?`, `!` or `as T`.
    fn parse_postfix_pattern(&mut self) -> DartPattern {
        let pos = self.pos();
        let mut pattern = self.parse_primary_pattern();
        loop {
            if self.eat(&TokenKind::Question) {
                pattern = unlowered("null-check patterns", pos);
            } else if self.eat(&TokenKind::Bang) {
                pattern = unlowered("null-assert patterns", pos);
            } else if self.peek() == &TokenKind::As {
                self.bump();
                drop(self.parse_type());
                pattern = unlowered("cast patterns", pos);
            } else {
                return pattern;
            }
        }
    }

    fn parse_primary_pattern(&mut self) -> DartPattern {
        let pos = self.pos();
        match self.peek().clone() {
            TokenKind::LParen => self.parse_grouped_pattern(),
            TokenKind::LBracket => self.parse_list_pattern(pos),
            TokenKind::LBrace => self.parse_map_pattern(pos),
            TokenKind::Lt => {
                self.skip_type_args();
                match self.peek() {
                    TokenKind::LBrace => self.parse_map_pattern(pos),
                    _ => self.parse_list_pattern(pos),
                }
            }
            TokenKind::Var | TokenKind::Final => self.parse_variable_pattern(),
            TokenKind::Ident(name) if name == "_" => {
                self.bump();
                DartPattern::Wildcard
            }
            TokenKind::Ident(_) | TokenKind::Void => self.parse_named_pattern(pos),
            _ => DartPattern::Literal(self.parse_bitwise_or()),
        }
    }

    /// `var x`, `final x`, `final T x`.
    fn parse_variable_pattern(&mut self) -> DartPattern {
        let keyword = self.advance();
        if keyword.kind == TokenKind::Final {
            let saved = self.idx;
            if let Some(ty) = self.try_parse_type_before_ident() {
                if !self.at_word("when") && !self.at_word("as") {
                    let name = self.expect_ident("pattern binding");
                    return DartPattern::TypedBinding {
                        name,
                        ty,
                        pos: keyword.pos,
                    };
                }
                self.idx = saved;
            }
        }
        match self.expect_ident("pattern binding") {
            name if name == "_" => DartPattern::Wildcard,
            name => DartPattern::Binding(name),
        }
    }

    /// An identifier opens a typed binding `T x`, an object pattern
    /// `T(…)` or `T<A>(…)`, or a constant `a`, `E.v` or `p.E.v`.
    fn parse_named_pattern(&mut self, pos: Position) -> DartPattern {
        let saved = self.idx;
        if let Some(ty) = self.try_parse_type_before_ident() {
            if !self.at_word("when") && !self.at_word("as") {
                let name = self.expect_ident("pattern binding");
                return DartPattern::TypedBinding { name, ty, pos };
            }
            self.idx = saved;
        }
        let mut path = vec![self.expect_ident("pattern name")];
        while self.peek() == &TokenKind::Dot && self.ident_at(1) {
            self.bump();
            path.push(self.expect_ident("pattern name"));
        }
        let generic = self.peek() == &TokenKind::Lt && {
            self.skip_type_args();
            true
        };
        if self.peek() == &TokenKind::LParen {
            return self.parse_object_pattern(path, generic, pos);
        }
        match path.as_slice() {
            [single] => DartPattern::Literal(DartExpr::Ident(single.clone())),
            [owner, member] => DartPattern::Qualified(owner.clone(), member.clone()),
            _ => DartPattern::Literal(qualified_expr(path)),
        }
    }

    /// `T(field: p, :binding)`: a variant pattern when every field binds a
    /// name or `_` and the type is a plain name.
    fn parse_object_pattern(
        &mut self,
        path: Vec<String>,
        generic: bool,
        pos: Position,
    ) -> DartPattern {
        self.bump();
        let mut fields = Vec::new();
        let mut simple = !generic && path.len() == 1;
        while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
            let (field, pattern) = self.parse_named_field_pattern();
            match (field, pattern) {
                (Some(field), DartPattern::Binding(binding)) => fields.push((field, binding)),
                (Some(field), DartPattern::Wildcard) => fields.push((field, "_".to_owned())),
                _ => simple = false,
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`)`");
        match path.into_iter().next() {
            Some(name) if simple => DartPattern::Variant { name, fields },
            _ => unlowered("object patterns with nested subpatterns", pos),
        }
    }

    /// `name: p`, `:p` (the field named by `p`'s variable) or a positional `p`.
    fn parse_named_field_pattern(&mut self) -> (Option<String>, DartPattern) {
        if self.eat(&TokenKind::Colon) {
            let pattern = self.parse_pattern();
            return (binding_name(&pattern), pattern);
        }
        if self.at_identifier() && self.peek_at(1) == Some(&TokenKind::Colon) {
            let field = self.expect_ident("pattern field");
            self.bump();
            return (Some(field), self.parse_pattern());
        }
        (None, self.parse_pattern())
    }

    fn parse_grouped_pattern(&mut self) -> DartPattern {
        let pos = self.pos();
        self.bump();
        if self.eat(&TokenKind::RParen) {
            return DartPattern::Record(Vec::new());
        }
        let mut slots = Vec::new();
        let mut named = false;
        let mut trailing_comma = false;
        while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
            let (field, pattern) = self.parse_named_field_pattern();
            named |= field.is_some();
            slots.push(pattern);
            trailing_comma = self.eat(&TokenKind::Comma);
            if !trailing_comma {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`)`");
        match slots.len() {
            _ if named => unlowered("named record patterns", pos),
            1 if !trailing_comma => slots.pop().unwrap_or(DartPattern::Wildcard),
            _ => DartPattern::Record(slots),
        }
    }

    fn parse_list_pattern(&mut self, pos: Position) -> DartPattern {
        self.expect(&TokenKind::LBracket, "`[`");
        while !matches!(self.peek(), TokenKind::RBracket | TokenKind::Eof) {
            if self.eat(&TokenKind::DotDotDot) {
                if !matches!(self.peek(), TokenKind::Comma | TokenKind::RBracket) {
                    drop(self.parse_pattern());
                }
            } else {
                drop(self.parse_pattern());
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RBracket, "`]`");
        unlowered("list patterns", pos)
    }

    fn parse_map_pattern(&mut self, pos: Position) -> DartPattern {
        self.expect(&TokenKind::LBrace, "`{`");
        while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
            if !self.eat(&TokenKind::DotDotDot) {
                drop(self.parse_bitwise_or());
                self.expect(&TokenKind::Colon, "`:`");
                drop(self.parse_pattern());
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RBrace, "`}`");
        unlowered("map patterns", pos)
    }
}

impl Parser {
    /// `<A, B>` before a list, map or object pattern; lowering ignores it.
    fn skip_type_args(&mut self) {
        self.bump();
        while !matches!(self.peek(), TokenKind::Gt | TokenKind::Eof) {
            drop(self.parse_type());
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::Gt, "`>`");
    }
}

fn unlowered(construct: &'static str, pos: Position) -> DartPattern {
    DartPattern::Unlowered { construct, pos }
}

/// The variable a `:p` field shorthand names.
fn binding_name(pattern: &DartPattern) -> Option<String> {
    match pattern {
        DartPattern::Binding(name) | DartPattern::TypedBinding { name, .. } => Some(name.clone()),
        _ => None,
    }
}

fn qualified_expr(path: Vec<String>) -> DartExpr {
    let mut parts = path.into_iter();
    let first = DartExpr::Ident(parts.next().unwrap_or_default());
    parts.fold(first, |target, field| DartExpr::Field {
        target: Box::new(target),
        field,
    })
}

/// `if (value case pattern when guard) then else otherwise` as the switch
/// `pattern => if (guard) then else otherwise; _ => otherwise`, without the
/// fallback arm when `pattern` matches every value
/// ([FLAVOR-DART-IF-CASE]). A `break` or `continue` would leave the switch
/// instead of the enclosing loop, so a branch holding one stays unlowered.
pub(super) fn if_case_switch(
    scrutinee: DartExpr,
    pattern: DartPattern,
    guard: Option<DartExpr>,
    then_branch: Vec<super::ast::DartStmt>,
    else_branch: Option<Vec<super::ast::DartStmt>>,
    pos: Position,
) -> super::ast::DartStmt {
    let otherwise = else_branch.unwrap_or_default();
    if let DartPattern::TypedBinding {
        name,
        ty,
        pos: ppos,
    } = pattern
    {
        return if_case_typed_binding(
            scrutinee,
            name,
            ty,
            guard,
            then_branch,
            otherwise,
            pos,
            ppos,
        );
    }
    if jumps_out(&then_branch) || jumps_out(&otherwise) {
        return super::ast::DartStmt::Unlowered {
            construct: "`if`-`case` statements that `break` or `continue`",
            pos,
        };
    }
    let matched = match guard {
        None => then_branch,
        Some(cond) => vec![super::ast::DartStmt::If {
            cond,
            then_branch,
            else_branch: Some(otherwise.clone()),
            pos,
        }],
    };
    let irrefutable = matches!(pattern, DartPattern::Wildcard | DartPattern::Binding(_));
    let mut cases = vec![super::ast::DartSwitchCase {
        pattern,
        body: matched,
    }];
    if !irrefutable {
        cases.push(super::ast::DartSwitchCase {
            pattern: DartPattern::Wildcard,
            body: otherwise,
        });
    }
    super::ast::DartStmt::Switch {
        scrutinee,
        cases,
        pos,
    }
}

/// `if (scrutinee case final T name when guard) then else otherwise` lowered
/// via a local `is T` test so flow promotion supplies the narrowed binding.
#[expect(clippy::too_many_arguments)]
fn if_case_typed_binding(
    scrutinee: DartExpr,
    name: String,
    ty: super::ast::DartType,
    guard: Option<DartExpr>,
    then_branch: Vec<super::ast::DartStmt>,
    otherwise: Vec<super::ast::DartStmt>,
    pos: Position,
    pattern_pos: Position,
) -> super::ast::DartStmt {
    const SCRUT: &str = "__dart#if_case";
    let is_ident = matches!(scrutinee, DartExpr::Ident(_));
    let scrut_ident = if is_ident {
        scrutinee.clone()
    } else {
        DartExpr::Ident(SCRUT.to_owned())
    };
    let mut body = Vec::new();
    if name != "_" {
        body.push(super::ast::DartStmt::Vars(vec![super::ast::DartVar {
            name,
            ty: Some(ty.clone()),
            init: Some(scrut_ident.clone()),
            late: false,
            pos: pattern_pos,
            start: 0,
        }]));
    }
    match guard {
        None => body.extend(then_branch),
        Some(cond) => body.push(super::ast::DartStmt::If {
            cond,
            then_branch,
            else_branch: (!otherwise.is_empty()).then(|| otherwise.clone()),
            pos,
        }),
    }
    let if_stmt = super::ast::DartStmt::If {
        cond: DartExpr::Is {
            expr: Box::new(scrut_ident),
            ty,
            negated: false,
            pos: pattern_pos,
        },
        then_branch: body,
        else_branch: (!otherwise.is_empty()).then_some(otherwise),
        pos,
    };
    if is_ident {
        return if_stmt;
    }
    super::ast::DartStmt::Block(
        vec![
            super::ast::DartStmt::Vars(vec![super::ast::DartVar {
                name: SCRUT.to_owned(),
                ty: None,
                init: Some(scrutinee),
                late: false,
                pos,
                start: 0,
            }]),
            if_stmt,
        ],
        pos,
    )
}

/// Whether a `break` or `continue` in `stmts` targets a loop around them.
fn jumps_out(stmts: &[super::ast::DartStmt]) -> bool {
    stmts.iter().any(|stmt| match stmt {
        super::ast::DartStmt::Break(_) | super::ast::DartStmt::Continue(_) => true,
        super::ast::DartStmt::Loop(_) | super::ast::DartStmt::ForIn(_) => false,
        other => other
            .nested_statements()
            .into_iter()
            .any(|inner| jumps_out(std::slice::from_ref(inner))),
    })
}
