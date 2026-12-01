//! Recursive-descent parser for the Dart flavor frontend.
use super::ast::{
    DartDecl, DartExpr, DartFile, DartFn, DartFnBody, DartParam, DartStmt, DartSwitchCase,
    DartType, DartVar,
};
use super::token::{Token, TokenKind};
use crate::{SyntaxError, MAX_SYNTAX_DEPTH};
use osprey_ast::Position;

pub(super) struct ParseOutput {
    pub(super) file: DartFile,
    pub(super) errors: Vec<SyntaxError>,
}

pub(super) fn parse_tokens(tokens: Vec<Token>) -> ParseOutput {
    let mut parser = Parser::new(tokens);
    let decls = parser.parse_file();
    ParseOutput {
        file: DartFile { decls },
        errors: parser.errors,
    }
}

pub(super) struct Parser {
    pub(super) tokens: Vec<Token>,
    pub(super) idx: usize,
    pub(super) depth: usize,
    pub(super) errors: Vec<SyntaxError>,
    pub(super) receiver_tests: Option<Vec<DartType>>,
}

impl Parser {
    pub(super) fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            idx: 0,
            depth: 0,
            errors: Vec::new(),
            receiver_tests: None,
        }
    }

    pub(super) fn current(&self) -> &Token {
        static EOF: std::sync::LazyLock<Token> = std::sync::LazyLock::new(|| Token {
            kind: TokenKind::Eof,
            pos: Position { line: 1, column: 0 },
            start: 0,
        });
        self.tokens
            .get(self.idx)
            .or_else(|| self.tokens.last())
            .unwrap_or(&EOF)
    }

    pub(super) fn peek(&self) -> &TokenKind {
        &self.current().kind
    }

    pub(super) fn peek_at(&self, offset: usize) -> Option<&TokenKind> {
        self.tokens.get(self.idx + offset).map(|t| &t.kind)
    }

    pub(super) fn pos(&self) -> Position {
        self.current().pos
    }

    pub(super) fn advance(&mut self) -> Token {
        let tok = self.current().clone();
        if self.idx + 1 < self.tokens.len() {
            self.idx += 1;
        }
        tok
    }

    pub(super) fn bump(&mut self) {
        let _ = self.advance();
    }

    pub(super) fn eat(&mut self, expected: &TokenKind) -> bool {
        if self.peek() == expected {
            self.bump();
            true
        } else {
            false
        }
    }

    /// Whether the current token is the contextual word `word`.
    pub(super) fn at_word(&self, word: &str) -> bool {
        matches!(self.peek(), TokenKind::Ident(name) if name == word)
    }

    /// Skips an `async`, `async*` or `sync*` body modifier before `{` or
    /// `=>` ([FLAVOR-DART-ASYNC]); whether it marks a generator.
    pub(super) fn eat_body_modifier(&mut self) -> bool {
        let generator = self.peek_at(1) == Some(&TokenKind::Star);
        let width = if generator { 2 } else { 1 };
        let is_modifier = (self.at_word("async") || (generator && self.at_word("sync")))
            && matches!(
                self.peek_at(width),
                Some(TokenKind::LBrace | TokenKind::Arrow)
            );
        if is_modifier {
            self.idx += width;
        }
        is_modifier && generator
    }

    pub(super) fn expect(&mut self, expected: &TokenKind, label: &str) {
        if !self.eat(expected) {
            self.error_here(&format!("expected {label}"));
        }
    }

    pub(super) fn error_here(&mut self, msg: &str) {
        self.errors.push(SyntaxError {
            message: msg.to_owned(),
            position: self.pos(),
        });
    }

    pub(super) fn enter(&mut self) -> bool {
        self.depth += 1;
        if self.depth > MAX_SYNTAX_DEPTH {
            self.errors.push(crate::nesting_error(self.pos()));
            false
        } else {
            true
        }
    }

    pub(super) fn leave(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    pub(super) fn expect_ident(&mut self, label: &str) -> String {
        let kind = self.peek().clone();
        let name = match &kind {
            TokenKind::Ident(name) => Some(name.clone()),
            other => other.builtin_identifier().map(str::to_owned),
        };
        if let Some(name) = name {
            self.bump();
            name
        } else {
            self.error_here(&format!("expected {label}"));
            String::new()
        }
    }

    /// Whether an identifier, including a built-in one such as `library`, is next.
    pub(super) fn at_identifier(&self) -> bool {
        matches!(self.peek(), TokenKind::Ident(_)) || self.peek().builtin_identifier().is_some()
    }

    pub(super) fn skip_annotations(&mut self) {
        while self.eat(&TokenKind::At) {
            let _ = self.expect_ident("annotation name");
            while self.eat(&TokenKind::Dot) {
                let _ = self.expect_ident("annotation member");
            }
            if self.eat(&TokenKind::LParen) {
                let mut depth: usize = 1;
                while depth > 0 && !matches!(self.peek(), TokenKind::Eof) {
                    match self.peek() {
                        TokenKind::LParen => depth += 1,
                        TokenKind::RParen => depth -= 1,
                        _ => {}
                    }
                    self.bump();
                }
            }
        }
    }

    fn parse_file(&mut self) -> Vec<DartDecl> {
        let mut decls = Vec::new();
        while !matches!(self.peek(), TokenKind::Eof) {
            let before = self.idx;
            if let Some(decl) = self.parse_top_level() {
                decls.push(decl);
            }
            if self.idx == before {
                self.error_here("unexpected token at top level");
                self.bump();
            }
        }
        decls
    }

    fn parse_top_level(&mut self) -> Option<DartDecl> {
        self.skip_annotations();
        // `late` and `external` precede any declaration and change nothing a
        // single program observes.
        if self.peek() == &TokenKind::Late || self.at_word("external") {
            self.bump();
        }
        match self.peek() {
            TokenKind::Library => Some(self.parse_library()),
            TokenKind::Import => Some(self.parse_import()),
            TokenKind::Export => Some(self.parse_export()),
            TokenKind::Typedef => Some(self.parse_typedef()),
            TokenKind::Enum => Some(self.parse_enum()),
            TokenKind::Sealed | TokenKind::Abstract | TokenKind::Class => {
                Some(DartDecl::Class(self.parse_class()))
            }
            _ if self.class_ahead() => Some(DartDecl::Class(self.parse_class())),
            _ if self.at_word("mixin") => Some(self.parse_mixin()),
            _ if self.at_word("extension") => Some(self.parse_extension()),
            _ if self.at_word("part") => Some(self.parse_part()),
            TokenKind::Const | TokenKind::Final | TokenKind::Var => {
                Some(DartDecl::Var(self.parse_var_decl()))
            }
            TokenKind::Eof => None,
            _ => Some(self.parse_top_fn_or_var()),
        }
    }

    fn parse_library(&mut self) -> DartDecl {
        let pos = self.pos();
        self.bump();
        if self.eat(&TokenKind::Semi) {
            return DartDecl::Export {
                uri: String::new(),
                combinators: Vec::new(),
                conditional: false,
            };
        }
        let mut name = self.expect_ident("library name");
        while self.eat(&TokenKind::Dot) {
            name.push('.');
            name.push_str(&self.expect_ident("library segment"));
        }
        self.expect(&TokenKind::Semi, "`;`");
        DartDecl::Library { name, pos }
    }

    fn parse_import(&mut self) -> DartDecl {
        let pos = self.pos();
        self.bump();
        let uri = self.parse_uri("import URI string");
        let alias = if self.eat(&TokenKind::As) {
            Some(self.expect_ident("import alias"))
        } else {
            None
        };
        let show = self
            .parse_combinators()
            .into_iter()
            .filter_map(|combinator| match combinator {
                super::ast::ExportCombinator::Show(names) => Some(names),
                super::ast::ExportCombinator::Hide(_) => None,
            })
            .flatten()
            .collect();
        self.expect(&TokenKind::Semi, "`;`");
        DartDecl::Import {
            uri,
            alias,
            show,
            pos,
        }
    }

    fn parse_export(&mut self) -> DartDecl {
        self.bump();
        let uri = self.parse_uri("export URI string");
        let combinators = self.parse_combinators();
        let conditional = !matches!(self.peek(), TokenKind::Semi | TokenKind::Eof);
        while !matches!(self.peek(), TokenKind::Semi | TokenKind::Eof) {
            self.bump();
        }
        self.expect(&TokenKind::Semi, "`;`");
        DartDecl::Export {
            uri,
            combinators,
            conditional,
        }
    }

    pub(super) fn parse_uri(&mut self, label: &str) -> String {
        if let TokenKind::StrLit(uri) = self.peek().clone() {
            self.bump();
            uri
        } else {
            self.error_here(&format!("expected {label}"));
            String::new()
        }
    }

    fn parse_combinators(&mut self) -> Vec<super::ast::ExportCombinator> {
        use super::ast::ExportCombinator;
        let mut combinators = Vec::new();
        while self.at_word("show") || self.at_word("hide") {
            let is_show = self.at_word("show");
            self.bump();
            let mut names = Vec::new();
            loop {
                let name = self.expect_ident("combinator name");
                if !name.is_empty() {
                    names.push(name);
                }
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            combinators.push(if is_show {
                ExportCombinator::Show(names)
            } else {
                ExportCombinator::Hide(names)
            });
        }
        combinators
    }

    pub(super) fn parse_initializer_list(&mut self) -> Vec<DartExpr> {
        let mut initializers = Vec::new();
        while !matches!(
            self.peek(),
            TokenKind::Semi | TokenKind::LBrace | TokenKind::Arrow | TokenKind::Eof
        ) {
            initializers.push(self.parse_expr());
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        if initializers.is_empty() {
            self.error_here("expected constructor initializer");
        }
        initializers
    }

    /// A top-level function, getter, setter or variable.
    fn parse_top_fn_or_var(&mut self) -> DartDecl {
        let start = self.current().start;
        let pos = self.pos();
        let return_type = self.try_parse_type_before_ident();
        let is_getter = self.eat(&TokenKind::Get);
        let setter_decl = self.at_word("set")
            && matches!(self.peek_at(1), Some(TokenKind::Ident(_)))
            && self.peek_at(2) == Some(&TokenKind::LParen);
        if setter_decl {
            self.bump();
        }
        let name = self.expect_ident("declaration name");
        if is_getter || setter_decl || matches!(self.peek(), TokenKind::LParen | TokenKind::Lt) {
            let (type_params, params) = if is_getter {
                (Vec::new(), Vec::new())
            } else {
                (self.parse_type_params(), self.parse_params())
            };
            return DartDecl::Function(DartFn {
                is_static: false,
                is_getter,
                is_setter: setter_decl,
                name: if setter_decl {
                    format!("set_{name}")
                } else {
                    name
                },
                type_params,
                params,
                return_type,
                body: self.parse_optional_fn_body(),
                receiver_tests: Vec::new(),
                pos,
                start,
            });
        }
        // `T? x;` starts as `null`; a non-nullable `T x;` binds at its first
        // assignment, as Dart's definite assignment requires.
        let init = if self.eat(&TokenKind::Eq) {
            Some(self.parse_expr())
        } else {
            matches!(return_type, Some(DartType::Nullable(_))).then_some(DartExpr::Null)
        };
        self.expect(&TokenKind::Semi, "`;`");
        DartDecl::Var(DartVar {
            name,
            ty: return_type,
            init,
            pos,
            start,
        })
    }

    pub(super) fn parse_var_decl(&mut self) -> DartVar {
        let start = self.current().start;
        let pos = self.pos();
        self.bump();
        let ty = self.try_parse_type_before_ident();
        let name = self.expect_ident("variable name");
        let init = if self.eat(&TokenKind::Eq) {
            Some(self.parse_expr())
        } else if matches!(ty, Some(DartType::Nullable(_))) {
            Some(DartExpr::Null)
        } else {
            None
        };
        self.expect(&TokenKind::Semi, "`;`");
        DartVar {
            name,
            ty,
            init,
            pos,
            start,
        }
    }

    pub(super) fn parse_type_params(&mut self) -> Vec<String> {
        let mut params = Vec::new();
        if !self.eat(&TokenKind::Lt) {
            return params;
        }
        while !matches!(self.peek(), TokenKind::Gt | TokenKind::Eof) {
            let name = self.expect_ident("type parameter");
            if self.eat(&TokenKind::Extends) {
                let _ = self.parse_type();
            }
            if !name.is_empty() {
                params.push(name);
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::Gt, "`>`");
        params
    }

    pub(super) fn parse_params(&mut self) -> Vec<DartParam> {
        let mut params = Vec::new();
        self.expect(&TokenKind::LParen, "`(`");
        while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
            if self.eat(&TokenKind::LBrace) {
                while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
                    params.push(self.parse_one_param(true, true));
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RBrace, "`}`");
                let _ = self.eat(&TokenKind::Comma);
                break;
            }
            if self.eat(&TokenKind::LBracket) {
                while !matches!(self.peek(), TokenKind::RBracket | TokenKind::Eof) {
                    params.push(self.parse_one_param(false, true));
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::RBracket, "`]`");
                let _ = self.eat(&TokenKind::Comma);
                break;
            }
            params.push(self.parse_one_param(false, false));
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::RParen, "`)`");
        params
    }

    fn parse_one_param(&mut self, is_named: bool, optional_group: bool) -> DartParam {
        self.skip_annotations();
        let required = self.eat(&TokenKind::Required);
        // `covariant` only loosens an override's parameter type check.
        let _covariant =
            self.at_word("covariant") && matches!(self.peek_at(1), Some(TokenKind::Ident(_))) && {
                self.bump();
                true
            };
        let _final = self.eat(&TokenKind::Final);
        let ty = self.try_parse_param_type();
        let initializes_field = self.peek() == &TokenKind::This && self.at_field_param();
        if self.at_field_param() {
            self.bump();
            self.bump();
        }
        let name = self.expect_ident("parameter name");
        let default = if self.eat(&TokenKind::Eq) {
            Some(self.parse_expr())
        } else {
            None
        };
        DartParam {
            name,
            ty,
            is_named,
            is_optional: optional_group && !required,
            initializes_field,
            default,
        }
    }

    pub(super) fn parse_optional_fn_body(&mut self) -> Option<DartFnBody> {
        if self.eat(&TokenKind::Semi) {
            return None;
        }
        let pos = self.pos();
        let generator = self.eat_body_modifier();
        let body = if self.eat(&TokenKind::Arrow) {
            let expr = self.parse_expr();
            self.expect(&TokenKind::Semi, "`;`");
            DartFnBody::Expr(expr)
        } else {
            DartFnBody::Block(self.parse_block(), pos)
        };
        Some(if generator {
            unlowered_body("generator functions", pos)
        } else {
            body
        })
    }

    pub(super) fn parse_block(&mut self) -> Vec<DartStmt> {
        let mut stmts = Vec::new();
        if !self.enter() {
            return stmts;
        }
        self.expect(&TokenKind::LBrace, "`{`");
        while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
            let before = self.idx;
            stmts.push(self.parse_stmt());
            if self.idx == before {
                self.error_here("unexpected token in block");
                self.bump();
            }
        }
        self.expect(&TokenKind::RBrace, "`}`");
        self.leave();
        stmts
    }

    pub(super) fn parse_stmt(&mut self) -> DartStmt {
        if let Some(stmt) = self.try_parse_control_stmt() {
            return stmt;
        }
        let _ = self.eat(&TokenKind::Late);
        if self.at_const_expr_stmt() {
            let pos = self.pos();
            return self.finish_expr_stmt(pos);
        }
        match self.peek() {
            TokenKind::Final | TokenKind::Const | TokenKind::Var
                if matches!(
                    self.peek_at(1),
                    Some(TokenKind::LBracket | TokenKind::LParen | TokenKind::LBrace)
                ) =>
            {
                self.parse_pattern_var_decl()
            }
            TokenKind::Final | TokenKind::Const | TokenKind::Var => {
                DartStmt::Var(self.parse_var_decl())
            }
            TokenKind::Return => self.parse_return_stmt(),
            TokenKind::If => self.parse_if_stmt(),
            TokenKind::Switch => self.parse_switch_stmt(),
            TokenKind::LBrace => {
                let pos = self.pos();
                DartStmt::Block(self.parse_block(), pos)
            }
            _ => self.parse_typed_var_or_expr_stmt(),
        }
    }

    fn parse_return_stmt(&mut self) -> DartStmt {
        let pos = self.pos();
        self.bump();
        if self.eat(&TokenKind::Semi) {
            return DartStmt::Return(None, pos);
        }
        let expr = self.parse_expr();
        self.expect(&TokenKind::Semi, "`;`");
        DartStmt::Return(Some(expr), pos)
    }

    fn parse_if_stmt(&mut self) -> DartStmt {
        let pos = self.pos();
        self.bump();
        self.expect(&TokenKind::LParen, "`(`");
        let cond = self.parse_expr();
        self.expect(&TokenKind::RParen, "`)`");
        let then_branch = self.parse_branch_body();
        let else_branch = if self.eat(&TokenKind::Else) {
            Some(self.parse_branch_body())
        } else {
            None
        };
        DartStmt::If {
            cond,
            then_branch,
            else_branch,
            pos,
        }
    }

    fn parse_branch_body(&mut self) -> Vec<DartStmt> {
        if self.peek() == &TokenKind::LBrace {
            self.parse_block()
        } else {
            vec![self.parse_stmt()]
        }
    }

    fn parse_switch_stmt(&mut self) -> DartStmt {
        let pos = self.pos();
        self.bump();
        self.expect(&TokenKind::LParen, "`(`");
        let scrutinee = self.parse_expr();
        self.expect(&TokenKind::RParen, "`)`");
        self.expect(&TokenKind::LBrace, "`{`");
        let mut cases = Vec::new();
        while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
            let pattern = if self.eat(&TokenKind::Case) {
                self.parse_pattern()
            } else if self.eat(&TokenKind::Default) {
                super::ast::DartPattern::Wildcard
            } else {
                self.error_here("expected `case` or `default`");
                self.bump();
                continue;
            };
            self.expect(&TokenKind::Colon, "`:`");
            let mut body = Vec::new();
            while !matches!(
                self.peek(),
                TokenKind::Case | TokenKind::Default | TokenKind::RBrace | TokenKind::Eof
            ) {
                if self.eat(&TokenKind::Break) {
                    self.expect(&TokenKind::Semi, "`;`");
                    break;
                }
                body.push(self.parse_stmt());
            }
            cases.push(DartSwitchCase { pattern, body });
        }
        self.expect(&TokenKind::RBrace, "`}`");
        DartStmt::Switch {
            scrutinee,
            cases,
            pos,
        }
    }

    fn try_parse_local_fn_stmt(&mut self, pos: Position, start: usize) -> Option<DartStmt> {
        let saved = self.idx;
        let saved_errs = self.errors.len();
        let name = self.expect_ident("function name");
        let _ = self.parse_type_params();
        let params = self.parse_params();
        let at_body = matches!(self.peek(), TokenKind::LBrace | TokenKind::Arrow)
            || self.at_word("async")
            || self.at_word("sync");
        let Some(body) = at_body.then(|| self.parse_optional_fn_body()).flatten() else {
            self.idx = saved;
            self.errors.truncate(saved_errs);
            return None;
        };
        Some(DartStmt::Var(DartVar {
            name,
            ty: None,
            init: Some(DartExpr::Lambda {
                params,
                body: Box::new(body),
                pos,
            }),
            pos,
            start,
        }))
    }

    fn parse_typed_var_or_expr_stmt(&mut self) -> DartStmt {
        let start = self.current().start;
        let pos = self.pos();
        let saved = self.idx;
        if let Some(ty) = self.try_parse_type_before_ident() {
            if self.at_identifier() {
                if self.peek_at(1) == Some(&TokenKind::Semi) {
                    let name = self.expect_ident("variable name");
                    self.bump();
                    // `T? x;` starts as `null`; a non-nullable `T x;` binds
                    // at its first assignment, as Dart's definite assignment requires.
                    let init = matches!(ty, DartType::Nullable(_)).then_some(DartExpr::Null);
                    return DartStmt::Var(DartVar {
                        name,
                        ty: Some(ty),
                        init,
                        pos,
                        start,
                    });
                }
                if self.peek_at(1) == Some(&TokenKind::Eq) {
                    let name = self.expect_ident("variable name");
                    self.bump();
                    let init = Some(self.parse_expr());
                    if self.eat_more_declarators() {
                        return DartStmt::Unlowered {
                            construct: "several variables in one declaration",
                            pos,
                        };
                    }
                    self.expect(&TokenKind::Semi, "`;`");
                    return DartStmt::Var(DartVar {
                        name,
                        ty: Some(ty),
                        init,
                        pos,
                        start,
                    });
                }
                if matches!(self.peek_at(1), Some(TokenKind::LParen | TokenKind::Lt))
                    && !matches!(ty, DartType::Named { ref name, .. } if name == "await")
                {
                    if let Some(stmt) = self.try_parse_local_fn_stmt(pos, start) {
                        return stmt;
                    }
                }
            }
            self.idx = saved;
        }
        self.finish_expr_stmt(pos)
    }

    /// A type, when `follows` holds for the token after it; else `None` with
    /// the parser rewound and its errors dropped.
    fn try_parse_type_until(&mut self, follows: fn(&Self) -> bool) -> Option<DartType> {
        let saved = self.idx;
        let saved_errs = self.errors.len();
        let ty = self.parse_type();
        if self.errors.len() == saved_errs && follows(self) {
            Some(ty)
        } else {
            self.idx = saved;
            self.errors.truncate(saved_errs);
            None
        }
    }

    /// The declared type of a declaration, member or variable: an identifier
    /// (a getter's `get` included) follows it.
    pub(super) fn try_parse_type_before_ident(&mut self) -> Option<DartType> {
        self.try_parse_type_until(Self::at_identifier)
    }

    /// A parameter's declared type: a name, or `this.name` / `super.name`
    /// initialising a field, follows it.
    fn try_parse_param_type(&mut self) -> Option<DartType> {
        self.try_parse_type_until(|parser| parser.at_identifier() || parser.at_field_param())
    }

    /// Whether `this.name` / `super.name` comes next.
    fn at_field_param(&self) -> bool {
        matches!(self.peek(), TokenKind::This | TokenKind::Super)
            && self.peek_at(1) == Some(&TokenKind::Dot)
    }

    pub(super) fn parse_type(&mut self) -> DartType {
        let pos = self.pos();
        let base = if self.eat(&TokenKind::Void) {
            DartType::Named {
                name: "void".to_owned(),
                args: Vec::new(),
                pos,
            }
        } else {
            let mut name = self.expect_ident("type name");
            // `ui.Image`: a type through an import prefix keeps its prefix.
            if self.peek() == &TokenKind::Dot
                && matches!(self.peek_at(1), Some(TokenKind::Ident(_)))
            {
                self.bump();
                name = format!("{name}.{}", self.expect_ident("type name"));
            }
            let mut args = Vec::new();
            if self.eat(&TokenKind::Lt) {
                while !matches!(self.peek(), TokenKind::Gt | TokenKind::Eof) {
                    args.push(self.parse_type());
                    if !self.eat(&TokenKind::Comma) {
                        break;
                    }
                }
                self.expect(&TokenKind::Gt, "`>`");
            }
            nullable_if(
                self.eat(&TokenKind::Question),
                DartType::Named { name, args, pos },
            )
        };
        if self.eat(&TokenKind::Function) {
            let _ = self.parse_type_params();
            self.expect(&TokenKind::LParen, "`(`");
            let mut params = Vec::new();
            while !matches!(self.peek(), TokenKind::RParen | TokenKind::Eof) {
                let pty = self.parse_type();
                if matches!(self.peek(), TokenKind::Ident(_)) {
                    self.bump();
                }
                params.push(pty);
                if !self.eat(&TokenKind::Comma) {
                    break;
                }
            }
            self.expect(&TokenKind::RParen, "`)`");
            return nullable_if(
                self.eat(&TokenKind::Question),
                DartType::Function {
                    params,
                    ret: Box::new(base),
                    pos,
                },
            );
        }
        base
    }
}

/// `ty`, or `ty?` when the source marked it nullable ([FLAVOR-DART-NULLABLE]).
fn nullable_if(nullable: bool, ty: DartType) -> DartType {
    if nullable {
        DartType::Nullable(Box::new(ty))
    } else {
        ty
    }
}

/// A body the parser accepts but lowering does not support yet; it reports
/// `construct` at `pos` ([FLAVOR-DART-CST]).
pub(super) fn unlowered_body(construct: &'static str, pos: Position) -> DartFnBody {
    DartFnBody::Block(vec![DartStmt::Unlowered { construct, pos }], pos)
}
