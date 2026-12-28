//! Recursive-descent parser for the Dart flavor frontend.
use super::ast::{
    DartDecl, DartExpr, DartFile, DartFn, DartFnBody, DartParam, DartStmt, DartSwitchCase,
    DartType, DartVar,
};
use super::function_values::in_name_order;
use super::private_names::Renames;
use super::token::{Token, TokenKind};
use crate::{SyntaxError, MAX_SYNTAX_DEPTH};
use osprey_ast::Position;

pub(super) struct ParseOutput {
    pub(super) file: DartFile,
    pub(super) errors: Vec<SyntaxError>,
}

pub(super) fn parse_tokens(tokens: Vec<Token>, renames: Renames) -> ParseOutput {
    let mut parser = Parser::new(tokens, renames);
    let decls = parser.parse_file();
    ParseOutput {
        file: DartFile {
            decls,
            tested_types: parser.tested_types,
            slots: std::collections::BTreeMap::new(),
        },
        errors: parser.errors,
    }
}

pub(super) struct Parser {
    pub(super) tokens: Vec<Token>,
    pub(super) idx: usize,
    /// Whether the local declaration read next has `late` before it.
    after_late: bool,
    pub(super) depth: usize,
    pub(super) errors: Vec<SyntaxError>,
    pub(super) receiver_tests: Option<Vec<DartType>>,
    /// Inside a map literal: an element's leaf is a `key: value` entry.
    pub(super) map_elements: bool,
    /// Classes named by runtime type tests so far ([FLAVOR-DART-RUNTIME-TAG]).
    pub(super) tested_types: Vec<String>,
    /// Inside a `sync*` / `async*` generator body: `yield` appends to
    /// [`YIELD_ACC`] and bare `return;` returns it.
    pub(super) in_generator: bool,
    /// What the library's private names are called ([FLAVOR-DART-PRIVATE-NAMES]).
    pub(super) renames: Renames,
}

/// Synthetic local list collecting yielded values in a generator body.
pub(super) const YIELD_ACC: &str = "__dart#yield";

impl Parser {
    pub(super) fn new(mut tokens: Vec<Token>, renames: Renames) -> Self {
        super::private_names::rename(&mut tokens, &renames);
        Self {
            tokens,
            idx: 0,
            after_late: false,
            depth: 0,
            errors: Vec::new(),
            receiver_tests: None,
            map_elements: false,
            tested_types: Vec::new(),
            in_generator: false,
            renames,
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
        drop(self.advance());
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

    /// `get` introducing a getter, not a member named `get`.
    pub(super) fn eat_getter_keyword(&mut self) -> bool {
        let getter = self.peek() == &TokenKind::Get
            && self.peek_at(1).is_some_and(|k| {
                matches!(k, TokenKind::Ident(_)) || k.builtin_identifier().is_some()
            });
        if getter {
            self.bump();
        }
        getter
    }

    /// `set` introducing a setter (`set name(`), not a method named `set(...)`.
    pub(super) fn eat_setter_keyword(&mut self) -> bool {
        let setter = self.at_word("set")
            && self.peek_at(1).is_some_and(|k| {
                matches!(k, TokenKind::Ident(_)) || k.builtin_identifier().is_some()
            })
            && self.peek_at(2) == Some(&TokenKind::LParen);
        if setter {
            self.bump();
        }
        setter
    }

    /// Optional return type plus `get` or `set` accessor keyword (`set x(...)`,
    /// `void set x(...)`, `T get x`, `get x`) (#678).
    pub(super) fn parse_accessor_prefix(&mut self) -> (Option<DartType>, bool, bool) {
        if self.eat_setter_keyword() {
            return (None, false, true);
        }
        let return_type = self.try_parse_type_before_ident();
        let is_getter = self.eat_getter_keyword();
        let setter_decl = !is_getter && self.eat_setter_keyword();
        (return_type, is_getter, setter_decl)
    }

    /// `<A, B Function(C)>`: type arguments, as in an annotation.
    pub(super) fn parse_type_params_as_types(&mut self) -> Vec<DartType> {
        self.expect(&TokenKind::Lt, "`<`");
        let mut types = Vec::new();
        while !matches!(self.peek(), TokenKind::Gt | TokenKind::Eof) {
            types.push(self.parse_type());
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::Gt, "`>`");
        types
    }

    /// `name:` labelling the next `case` or `default`.
    fn case_label_follows(&self) -> bool {
        self.at_identifier()
            && self.peek_at(1) == Some(&TokenKind::Colon)
            && matches!(self.peek_at(2), Some(TokenKind::Case | TokenKind::Default))
    }

    /// Whether an identifier, possibly a built-in one, is `offset` tokens ahead.
    pub(super) fn ident_at(&self, offset: usize) -> bool {
        self.peek_at(offset)
            .is_some_and(|k| matches!(k, TokenKind::Ident(_)) || k.builtin_identifier().is_some())
    }

    /// Whether an identifier, including a built-in one such as `library`, is next.
    pub(super) fn at_identifier(&self) -> bool {
        matches!(self.peek(), TokenKind::Ident(_)) || self.peek().builtin_identifier().is_some()
    }

    pub(super) fn skip_annotations(&mut self) {
        while self.eat(&TokenKind::At) {
            drop(self.expect_ident("annotation name"));
            while self.eat(&TokenKind::Dot) {
                drop(self.expect_ident("annotation member"));
            }
            if self.peek() == &TokenKind::Lt {
                drop(self.parse_type_params_as_types());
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
            decls.extend(self.parse_top_level());
            if self.idx == before {
                self.error_here("unexpected token at top level");
                self.bump();
            }
        }
        decls
    }

    fn parse_top_level(&mut self) -> Vec<DartDecl> {
        self.skip_annotations();
        // `late` and `external` precede any declaration and change nothing a
        // single program observes.
        if self.peek() == &TokenKind::Late || self.at_word("external") {
            self.bump();
        }
        match self.peek() {
            TokenKind::Library => vec![self.parse_library()],
            TokenKind::Import => vec![self.parse_import()],
            TokenKind::Export => vec![self.parse_export()],
            TokenKind::Typedef => vec![self.parse_typedef()],
            TokenKind::Enum => vec![self.parse_enum()],
            TokenKind::Abstract | TokenKind::Class => {
                vec![DartDecl::Class(self.parse_class())]
            }
            _ if self.class_ahead() => vec![DartDecl::Class(self.parse_class())],
            _ if self.at_word("mixin") => vec![self.parse_mixin()],
            _ if self.at_word("extension") => self.parse_extension(),
            _ if self.at_word("part") => vec![self.parse_part()],
            TokenKind::Const | TokenKind::Final | TokenKind::Var => self
                .parse_var_decls()
                .into_iter()
                .map(DartDecl::Var)
                .collect(),
            TokenKind::Eof => Vec::new(),
            _ => vec![self.parse_top_fn_or_var()],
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
        // A native build takes the default URI: no `dart.library.*` test
        // names a library only the web provides ([FLAVOR-DART-CST]).
        let _ = self.parse_configurations();
        let _deferred = self.at_word("deferred") && {
            self.bump();
            true
        };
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
        let conditional = self.parse_configurations();
        let combinators = self.parse_combinators();
        self.expect(&TokenKind::Semi, "`;`");
        DartDecl::Export {
            uri,
            combinators,
            conditional,
        }
    }

    /// `if (dart.library.io) 'uri'` or `if (a.b == 'v') 'uri'` clauses after
    /// an import or export URI; whether there were any.
    fn parse_configurations(&mut self) -> bool {
        let mut any = false;
        while self.eat(&TokenKind::If) {
            any = true;
            self.expect(&TokenKind::LParen, "`(`");
            drop(self.expect_ident("configuration name"));
            while self.eat(&TokenKind::Dot) {
                drop(self.expect_ident("configuration name"));
            }
            if self.eat(&TokenKind::EqEq) {
                drop(self.parse_uri("configuration value"));
            }
            self.expect(&TokenKind::RParen, "`)`");
            drop(self.parse_uri("configuration URI"));
        }
        any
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
        let (return_type, is_getter, setter_decl) = self.parse_accessor_prefix();
        let name = self.expect_ident("declaration name");
        if is_getter || setter_decl || matches!(self.peek(), TokenKind::LParen | TokenKind::Lt) {
            let (type_params, params) = if is_getter {
                (Vec::new(), Vec::new())
            } else {
                (self.parse_type_params(), self.parse_params())
            };
            let body = self.parse_optional_fn_body(&params);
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
                body,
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
            starting_null(return_type.as_ref())
        };
        self.expect(&TokenKind::Semi, "`;`");
        DartDecl::Var(DartVar {
            name,
            ty: return_type,
            init,
            late: false,
            pos,
            start,
        })
    }

    /// `const T a = 1, b = 2;` at the top level.
    fn parse_var_decls(&mut self) -> Vec<DartVar> {
        let start = self.current().start;
        let pos = self.pos();
        self.bump();
        let ty = self.try_parse_type_before_ident();
        let mut variables = vec![self.parse_declarator((ty.clone(), false), pos, start)];
        while self.eat(&TokenKind::Comma) {
            variables.push(self.parse_declarator((ty.clone(), false), pos, start));
        }
        self.expect(&TokenKind::Semi, "`;`");
        variables
    }

    /// One name of a declaration. A nullable one without an initializer starts as
    /// `null`, unless it is `late`: then it has no value yet.
    fn parse_declarator(
        &mut self,
        (ty, late): (Option<DartType>, bool),
        pos: Position,
        start: usize,
    ) -> DartVar {
        let name = self.expect_ident("variable name");
        let init = if self.eat(&TokenKind::Eq) {
            Some(self.parse_expr())
        } else if late {
            None
        } else {
            starting_null(ty.as_ref())
        };
        DartVar {
            name,
            ty,
            init,
            late,
            pos,
            start,
        }
    }

    fn parse_local_declarators(
        &mut self,
        ty: Option<&DartType>,
        pos: Position,
        start: usize,
    ) -> DartStmt {
        let late = std::mem::take(&mut self.after_late);
        let mut variables = vec![self.parse_declarator((ty.cloned(), late), pos, start)];
        while self.eat(&TokenKind::Comma) {
            variables.push(self.parse_declarator(
                (ty.cloned(), late),
                self.pos(),
                self.current().start,
            ));
        }
        self.expect(&TokenKind::Semi, "`;`");
        DartStmt::Vars(variables)
    }

    pub(super) fn parse_type_params(&mut self) -> Vec<String> {
        let mut params = Vec::new();
        if !self.eat(&TokenKind::Lt) {
            return params;
        }
        while !matches!(self.peek(), TokenKind::Gt | TokenKind::Eof) {
            let name = self.expect_ident("type parameter");
            if self.eat(&TokenKind::Extends) {
                drop(self.parse_type());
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
                self.parse_optional_param_group(&TokenKind::RBrace, "`}`", true, &mut params);
                break;
            }
            if self.eat(&TokenKind::LBracket) {
                self.parse_optional_param_group(&TokenKind::RBracket, "`]`", false, &mut params);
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

    fn parse_optional_param_group(
        &mut self,
        close: &TokenKind,
        label: &str,
        named: bool,
        params: &mut Vec<DartParam>,
    ) {
        while self.peek() != close && !matches!(self.peek(), TokenKind::Eof) {
            params.push(self.parse_one_param(named, true));
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(close, label);
        let _ = self.eat(&TokenKind::Comma);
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
        let formal = match self.peek() {
            TokenKind::This if self.at_field_param() => super::ast::ParamFormal::This,
            TokenKind::Super if self.at_field_param() => super::ast::ParamFormal::Super,
            _ => super::ast::ParamFormal::Plain,
        };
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
            formal,
            default,
        }
    }

    /// A body, or none before a `;`, of a function that takes `params`.
    pub(super) fn parse_optional_fn_body(&mut self, params: &[DartParam]) -> Option<DartFnBody> {
        if self.eat(&TokenKind::Semi) {
            return None;
        }
        let pos = self.pos();
        let generator = self.eat_body_modifier();
        let prev_gen = std::mem::replace(&mut self.in_generator, generator);
        let body = if self.eat(&TokenKind::Arrow) {
            let expr = self.parse_expr();
            self.expect(&TokenKind::Semi, "`;`");
            DartFnBody::Expr(expr)
        } else {
            let stmts = self.parse_block();
            DartFnBody::Block(
                if generator {
                    wrap_generator_stmts(stmts, pos)
                } else {
                    stmts
                },
                pos,
            )
        };
        self.in_generator = prev_gen;
        Some(super::written_params::own_written(params, body))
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
        self.skip_annotations();
        if self.at_identifier() && self.peek_at(1) == Some(&TokenKind::Colon) {
            let pos = self.pos();
            self.bump();
            self.bump();
            drop(self.parse_stmt());
            return DartStmt::Unlowered {
                construct: "labeled statements",
                pos,
            };
        }
        if let Some(stmt) = self.try_parse_control_stmt() {
            return stmt;
        }
        self.after_late = self.eat(&TokenKind::Late);
        if self.at_const_expr_stmt() {
            let pos = self.pos();
            return self.finish_expr_stmt(pos);
        }
        let destructures = matches!(
            self.peek(),
            TokenKind::Final | TokenKind::Const | TokenKind::Var
        ) && self.pattern_follows(1)
            && !self.typed_declarator_follows();
        match self.peek() {
            TokenKind::Final | TokenKind::Const | TokenKind::Var if destructures => {
                self.parse_pattern_var_decl()
            }
            TokenKind::Final | TokenKind::Const | TokenKind::Var => {
                let token = self.advance();
                let ty = self.try_parse_type_before_ident();
                self.parse_local_declarators(ty.as_ref(), token.pos, token.start)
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
            let value = self
                .in_generator
                .then(|| DartExpr::Ident(YIELD_ACC.to_owned()));
            return DartStmt::Return(value, pos);
        }
        let expr = self.parse_expr();
        self.expect(&TokenKind::Semi, "`;`");
        super::assign_hoist::hoist_leading_assign(expr, pos, |expr| {
            DartStmt::Return(Some(expr), pos)
        })
    }

    fn parse_if_stmt(&mut self) -> DartStmt {
        let pos = self.pos();
        self.bump();
        self.expect(&TokenKind::LParen, "`(`");
        let cond = self.parse_expr();
        let if_case = self.parse_if_case();
        self.expect(&TokenKind::RParen, "`)`");
        let then_branch = self.parse_branch_body();
        let else_branch = if self.eat(&TokenKind::Else) {
            Some(self.parse_branch_body())
        } else {
            None
        };
        if let Some((pattern, guard)) = if_case {
            return super::parser_pattern::if_case_switch(
                cond,
                pattern,
                guard,
                then_branch,
                else_branch,
                pos,
            );
        }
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

    pub(super) fn parse_switch_header(&mut self) -> (Position, DartExpr) {
        let pos = self.pos();
        self.bump();
        self.expect(&TokenKind::LParen, "`(`");
        let scrutinee = self.parse_expr();
        self.expect(&TokenKind::RParen, "`)`");
        self.expect(&TokenKind::LBrace, "`{`");
        (pos, scrutinee)
    }

    fn parse_switch_stmt(&mut self) -> DartStmt {
        let (pos, scrutinee) = self.parse_switch_header();
        let mut cases = Vec::new();
        let mut labeled = false;
        while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
            if self.at_identifier() && self.peek_at(1) == Some(&TokenKind::Colon) {
                self.bump();
                self.bump();
                labeled = true;
                continue;
            }
            let pattern = if self.eat(&TokenKind::Case) {
                let case_pos = self.pos();
                match self.parse_guarded_pattern() {
                    (pattern, None) => pattern,
                    (_, Some(_)) => super::ast::DartPattern::Unlowered {
                        construct: "guarded `case` clauses",
                        pos: case_pos,
                    },
                }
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
            ) && !self.case_label_follows()
            {
                if self.eat(&TokenKind::Break) {
                    self.expect(&TokenKind::Semi, "`;`");
                    break;
                }
                body.push(self.parse_stmt());
            }
            cases.push(DartSwitchCase { pattern, body });
        }
        self.expect(&TokenKind::RBrace, "`}`");
        if labeled {
            return DartStmt::Unlowered {
                construct: "labeled switch cases",
                pos,
            };
        }
        DartStmt::Switch {
            scrutinee,
            cases,
            pos,
        }
    }

    /// `ret name(params) body`, a variable that holds the function.
    fn try_parse_local_fn_stmt(
        &mut self,
        ret: DartType,
        pos: Position,
        start: usize,
    ) -> Option<DartStmt> {
        let saved = self.idx;
        let saved_errs = self.errors.len();
        let name = self.expect_ident("function name");
        let generic = !self.parse_type_params().is_empty();
        let params = self.parse_params();
        let at_body = matches!(self.peek(), TokenKind::LBrace | TokenKind::Arrow)
            || self.at_word("async")
            || self.at_word("sync");
        let Some(body) = at_body
            .then(|| self.parse_optional_fn_body(&params))
            .flatten()
        else {
            self.idx = saved;
            self.errors.truncate(saved_errs);
            return None;
        };
        let params = in_name_order(params);
        Some(DartStmt::Vars(vec![DartVar {
            name,
            ty: signature(&params, ret, pos).filter(|_| !generic),
            init: Some(DartExpr::Lambda {
                params,
                body: Box::new(body),
                pos,
            }),
            late: false,
            pos,
            start,
        }]))
    }

    fn parse_typed_var_or_expr_stmt(&mut self) -> DartStmt {
        let start = self.current().start;
        let pos = self.pos();
        if self.at_word("throw") || self.at_word("await") {
            return self.finish_expr_stmt(pos);
        }
        let saved = self.idx;
        if let Some(ty) = self.try_parse_type_before_ident() {
            if self.at_identifier() {
                if matches!(
                    self.peek_at(1),
                    Some(TokenKind::Semi | TokenKind::Eq | TokenKind::Comma)
                ) {
                    return self.parse_local_declarators(Some(&ty), pos, start);
                }
                if matches!(self.peek_at(1), Some(TokenKind::LParen | TokenKind::Lt))
                    && !matches!(ty, DartType::Named { ref name, .. } if name == "await")
                    && let Some(stmt) = self.try_parse_local_fn_stmt(ty.clone(), pos, start)
                {
                    return stmt;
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
        let base = if self.peek() == &TokenKind::LParen {
            let record = self.parse_record_type();
            nullable_if(self.eat(&TokenKind::Question), record)
        } else if self.eat(&TokenKind::Void) {
            DartType::Named {
                name: "void".to_owned(),
                args: Vec::new(),
                pos,
            }
        } else {
            let mut name = self.expect_ident("type name");
            // `ui.Image`: a type through an import prefix keeps its prefix.
            if self.peek() == &TokenKind::Dot && self.ident_at(1) {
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
        let mut ty = base;
        while self.eat(&TokenKind::Function) {
            drop(self.parse_type_params());
            let params = self.parse_function_type_params();
            ty = nullable_if(
                self.eat(&TokenKind::Question),
                DartType::Function {
                    params,
                    ret: Box::new(ty),
                    pos,
                },
            );
        }
        ty
    }
}

/// `ty`, or `ty?` when the source marked it nullable ([FLAVOR-DART-NULLABLE]).
impl Parser {
    /// `(A, B)`, `(A a, {B b})` or `({A a})`: Dart's record types, carried as
    /// the `Record` supertype every record has; lowering has no record types
    /// yet ([FLAVOR-DART-CST]).
    fn parse_record_type(&mut self) -> DartType {
        let pos = self.pos();
        drop(self.parse_function_type_params());
        DartType::Named {
            name: "Record".to_owned(),
            args: Vec::new(),
            pos,
        }
    }

    /// `(A a, [B b])` or `(A, {required B b})`: each parameter's type in
    /// order, named ones in the order of their names ([FLAVOR-DART-FUNCTION-VALUES]).
    fn parse_function_type_params(&mut self) -> Vec<DartType> {
        self.expect(&TokenKind::LParen, "`(`");
        let mut params = Vec::new();
        self.parse_type_param_group(&TokenKind::RParen, &mut params);
        self.expect(&TokenKind::RParen, "`)`");
        params.into_iter().map(|(_, ty)| ty).collect()
    }

    fn parse_type_param_group(
        &mut self,
        close: &TokenKind,
        params: &mut Vec<(Option<String>, DartType)>,
    ) {
        while self.peek() != close && self.peek() != &TokenKind::Eof {
            let group_close = match self.peek() {
                TokenKind::LBrace => Some(TokenKind::RBrace),
                TokenKind::LBracket => Some(TokenKind::RBracket),
                _ => None,
            };
            if let Some(group_close) = group_close {
                self.bump();
                let mut group = Vec::new();
                self.parse_type_param_group(&group_close, &mut group);
                if group_close == TokenKind::RBrace {
                    group.sort_by(|(one, _), (other, _)| one.cmp(other));
                }
                params.append(&mut group);
                self.expect(&group_close, "closing bracket");
            } else {
                let _ = self.eat(&TokenKind::Required);
                let ty = self.parse_type();
                let name = self
                    .at_identifier()
                    .then(|| self.expect_ident("parameter name"));
                params.push((name, ty));
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
    }
}

fn nullable_if(nullable: bool, ty: DartType) -> DartType {
    if nullable {
        DartType::Nullable(Box::new(ty))
    } else {
        ty
    }
}

/// Wrap a `sync*`/`async*` generator block in a mutable list accumulator and
/// trailing return so `yield`/`yield*` collect into an eager list.
pub(super) fn wrap_generator_stmts(mut body: Vec<DartStmt>, pos: Position) -> Vec<DartStmt> {
    let mut out = Vec::with_capacity(body.len() + 2);
    out.push(DartStmt::Vars(vec![DartVar {
        name: YIELD_ACC.to_owned(),
        ty: None,
        init: Some(DartExpr::List(Vec::new(), pos, None)),
        late: false,
        pos,
        start: 0,
    }]));
    out.append(&mut body);
    out.push(DartStmt::Return(
        Some(DartExpr::Ident(YIELD_ACC.to_owned())),
        pos,
    ));
    out
}

/// The type of a function that takes `params` and answers `ret`, when a call
/// gives every parameter and each has a type.
fn signature(params: &[DartParam], ret: DartType, pos: Position) -> Option<DartType> {
    let typed = |param: &DartParam| param.ty.clone().filter(|_| !param.is_optional);
    Some(DartType::Function {
        params: params.iter().map(typed).collect::<Option<_>>()?,
        ret: Box::new(ret),
        pos,
    })
}

/// The `null` a variable with no written value starts from, when its type takes one.
fn starting_null(ty: Option<&DartType>) -> Option<DartExpr> {
    super::nullable::takes_null(ty?).then_some(DartExpr::Null)
}
