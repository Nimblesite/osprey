//! Members of a class, mixin, extension or enhanced enum: fields with several
//! declarators, constructors (redirecting factories included), getters,
//! setters, operators and methods.
use super::ast::{DartCtor, DartExpr, DartField, DartFn, DartFnBody, DartParam, DartType};
use super::parser::Parser;
use super::token::TokenKind;
use osprey_ast::Position;

/// The declarations between the braces of a class-like declaration.
#[derive(Default)]
pub(super) struct Members {
    pub(super) fields: Vec<DartField>,
    pub(super) constructors: Vec<DartCtor>,
    pub(super) methods: Vec<DartFn>,
}

/// Modifiers before a member; `external`, `abstract`, and `covariant`
/// only change checks Dart makes elsewhere.
#[derive(Default, Clone, Copy)]
struct Modifiers {
    is_static: bool,
    is_const: bool,
    kind: MemberKind,
}

/// What `factory` and `late` say; no member has both.
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum MemberKind {
    #[default]
    Plain,
    Factory,
    Late,
}

impl Parser {
    /// Members through the closing `}`.
    pub(super) fn parse_members(&mut self, class_name: &str) -> Members {
        let mut members = Members::default();
        while !matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
            let before = self.idx;
            self.parse_member(class_name, &mut members);
            if self.idx == before {
                self.error_here("unexpected token in class body");
                self.bump();
            }
        }
        self.expect(&TokenKind::RBrace, "`}`");
        members
    }

    fn parse_member(&mut self, class_name: &str, members: &mut Members) {
        self.skip_annotations();
        if matches!(self.peek(), TokenKind::RBrace | TokenKind::Eof) {
            return;
        }
        let start = self.current().start;
        let pos = self.pos();
        let modifiers = self.eat_member_modifiers();
        let is_final = self.eat(&TokenKind::Final);
        if modifiers.kind == MemberKind::Factory {
            return self.parse_factory(pos, &mut members.constructors);
        }
        if !modifiers.is_static && !is_final && self.at_constructor(class_name) {
            return self.parse_constructor(pos, &mut members.constructors);
        }
        if is_final || modifiers.is_const {
            let ty = self.try_parse_type_before_ident();
            return self.parse_field_list(modifiers, true, ty.as_ref(), None, &mut members.fields);
        }
        self.parse_method_or_field(modifiers, pos, start, members);
    }

    fn eat_member_modifiers(&mut self) -> Modifiers {
        let mut modifiers = Modifiers::default();
        loop {
            match self.peek() {
                TokenKind::Static => modifiers.is_static = true,
                TokenKind::Factory => modifiers.kind = MemberKind::Factory,
                TokenKind::Const => modifiers.is_const = true,
                TokenKind::Late => modifiers.kind = MemberKind::Late,
                TokenKind::Abstract => {}
                TokenKind::Ident(word) if matches!(word.as_str(), "external" | "covariant") => {}
                _ => break,
            }
            self.bump();
        }
        modifiers
    }

    fn at_constructor(&self, class_name: &str) -> bool {
        matches!(self.peek(), TokenKind::Ident(n) if n == class_name)
            && matches!(self.peek_at(1), Some(TokenKind::LParen | TokenKind::Dot))
    }

    fn parse_constructor(&mut self, pos: Position, ctors: &mut Vec<DartCtor>) {
        let class_name = self.expect_ident("constructor name");
        let named = if self.eat(&TokenKind::Dot) {
            Some(self.expect_ident("constructor name"))
        } else {
            None
        };
        let params = self.parse_params();
        let initializers = if self.eat(&TokenKind::Colon) {
            self.parse_initializer_list()
        } else {
            Vec::new()
        };
        let body = self.parse_optional_fn_body(&params);
        let (is_factory, body, initializers) = match body {
            None => redirect_body(&class_name, &initializers, pos)
                .map_or((false, None, initializers), |redirect| {
                    (true, Some(redirect), Vec::new())
                }),
            body => (false, body, initializers),
        };
        ctors.push(DartCtor {
            named,
            is_factory,
            params,
            body,
            initializers,
            redirect: None,
            pos,
        });
    }

    /// `factory Name(…)` / `factory Name.id(…)`: a body or a redirect target.
    fn parse_factory(&mut self, pos: Position, ctors: &mut Vec<DartCtor>) {
        drop(self.expect_ident("constructor name"));
        let named = if self.eat(&TokenKind::Dot) {
            Some(self.expect_ident("constructor name"))
        } else {
            None
        };
        let params = self.parse_params();
        let redirect = self
            .eat(&TokenKind::Eq)
            .then(|| self.parse_redirect_target());
        let body = if redirect.is_some() {
            None
        } else {
            self.parse_optional_fn_body(&params)
        };
        ctors.push(DartCtor {
            named,
            is_factory: true,
            params,
            body,
            initializers: Vec::new(),
            redirect,
            pos,
        });
    }

    /// `Target<…>.named` after a redirecting factory's `=`.
    fn parse_redirect_target(&mut self) -> (DartType, Option<String>) {
        let target = self.parse_type();
        let member = self
            .eat(&TokenKind::Dot)
            .then(|| self.expect_ident("constructor name"));
        self.expect(&TokenKind::Semi, "`;`");
        (target, member)
    }

    fn parse_method_or_field(
        &mut self,
        modifiers: Modifiers,
        pos: Position,
        start: usize,
        members: &mut Members,
    ) {
        let is_static = modifiers.is_static;
        let (return_type, is_getter, setter_decl) = self.parse_accessor_prefix();
        let name = self
            .parse_operator_name()
            .unwrap_or_else(|| self.expect_ident("member name"));
        if is_getter {
            let (body, receiver_tests) = self.parse_member_body(&[]);
            members.methods.push(DartFn {
                is_static,
                is_getter: true,
                is_setter: false,
                name,
                type_params: Vec::new(),
                params: Vec::new(),
                return_type,
                body,
                receiver_tests,
                pos,
                start,
            });
            return;
        }
        if matches!(self.peek(), TokenKind::LParen | TokenKind::Lt) {
            let type_params = self.parse_type_params();
            let params = self.parse_params();
            let (body, receiver_tests) = self.parse_member_body(&params);
            members.methods.push(DartFn {
                is_static,
                is_getter: false,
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
                receiver_tests,
                pos,
                start,
            });
            return;
        }
        self.parse_field_list(
            modifiers,
            false,
            return_type.as_ref(),
            Some(name),
            &mut members.fields,
        );
    }

    fn parse_member_body(&mut self, params: &[DartParam]) -> (Option<DartFnBody>, Vec<DartType>) {
        self.receiver_tests = Some(Vec::new());
        let body = self.parse_optional_fn_body(params);
        (body, self.receiver_tests.take().unwrap_or_default())
    }

    /// `name = init, name = init;` fields of one declared type; `first` is a
    /// declarator's name already read.
    fn parse_field_list(
        &mut self,
        modifiers: Modifiers,
        is_final: bool,
        ty: Option<&DartType>,
        first: Option<String>,
        fields: &mut Vec<DartField>,
    ) {
        let mut pending = first;
        loop {
            let pos = self.pos();
            let name = pending
                .take()
                .unwrap_or_else(|| self.expect_ident("field name"));
            let init = if self.eat(&TokenKind::Eq) {
                Some(self.constant(modifiers.is_const, Self::parse_expr))
            } else {
                None
            };
            let ty = ty.cloned().or_else(|| match &init {
                Some(DartExpr::List(_, _, ty)) => ty.clone(),
                _ => None,
            });
            fields.push(DartField {
                is_static: modifiers.is_static,
                is_final,
                is_late: modifiers.kind == MemberKind::Late,
                name,
                ty,
                init,
                pos,
            });
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::Semi, "`;`");
    }
}

/// [FLAVOR-DART-CONSTRUCTOR-REDIRECT] `C.a(…) : this(args)` builds exactly
/// what `C(args)` builds, so it is the factory body `=> C(args)` (and
/// `: this.b(args)` is `=> C.b(args)`): every argument reaches the target and
/// the target's defaults fill the rest (#719).
fn redirect_body(class_name: &str, initializers: &[DartExpr], pos: Position) -> Option<DartFnBody> {
    let [DartExpr::Call {
        callee,
        type_args,
        args,
        ..
    }] = initializers
    else {
        return None;
    };
    let class = Box::new(DartExpr::Ident(class_name.to_owned()));
    let target = match callee.as_ref() {
        DartExpr::Ident(this) if this == "this" => class,
        DartExpr::Field { target, field } if matches!(target.as_ref(), DartExpr::Ident(t) if t == "this") => {
            Box::new(DartExpr::Field {
                target: class,
                field: field.clone(),
            })
        }
        _ => return None,
    };
    Some(DartFnBody::Expr(DartExpr::Call {
        callee: target,
        type_args: type_args.clone(),
        args: args.clone(),
        pos,
    }))
}
