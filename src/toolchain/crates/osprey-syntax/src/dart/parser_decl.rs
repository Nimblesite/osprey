//! Class-like declarations: classes with their modifiers, mixins, extensions,
//! enhanced enums, typedefs and `part` directives.
use super::ast::{DartClass, DartDecl, DartExpr, DartType, DartVar};
use super::enum_fields::EnumConstant;
use super::parser::Parser;
use super::token::TokenKind;
use osprey_ast::Position;

impl Parser {
    /// `const T a = 1, b = 2;` at the top level.
    pub(super) fn parse_var_decls(&mut self) -> Vec<DartVar> {
        let start = self.current().start;
        let pos = self.pos();
        let is_const = self.advance().kind == TokenKind::Const;
        let ty = self.try_parse_type_before_ident();
        let mut variables = Vec::new();
        loop {
            variables.push(self.constant(is_const, |parser| {
                parser.parse_declarator((ty.clone(), false), pos, start)
            }));
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        self.expect(&TokenKind::Semi, "`;`");
        variables
    }

    /// One name of a declaration. A nullable one without an initializer starts as
    /// `null`, unless it is `late`: then it has no value yet.
    pub(super) fn parse_declarator(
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

    /// `class` through its closing brace, after any `abstract`, `base`,
    /// `final`, `interface`, `mixin` or `sealed` modifier.
    pub(super) fn parse_class(&mut self) -> DartClass {
        let start = self.current().start;
        let pos = self.pos();
        let (is_sealed, is_abstract) = self.eat_class_modifiers();
        let name = self.expect_ident("class name");
        let type_params = self.parse_type_params();
        let superclass = if self.eat(&TokenKind::Extends) {
            Some(self.parse_type())
        } else {
            None
        };
        let mixins = self.parse_type_clause(&TokenKind::With);
        let interfaces = self.parse_type_clause(&TokenKind::Implements);
        self.expect(&TokenKind::LBrace, "`{`");
        let members = self.parse_members(&name);
        DartClass {
            is_sealed,
            is_abstract,
            name,
            type_params,
            superclass,
            mixins,
            interfaces,
            is_mixin: false,
            constraints: Vec::new(),
            fields: members.fields,
            constructors: members.constructors,
            methods: members.methods,
            pos,
            start,
        }
    }

    /// The modifiers before `class`: `sealed` and `abstract` shape the class;
    /// `base`, `interface`, `mixin` and `final` only restrict its use.
    fn eat_class_modifiers(&mut self) -> (bool, bool) {
        let (mut is_sealed, mut is_abstract) = (false, false);
        loop {
            match self.peek() {
                TokenKind::Ident(word) if word == "sealed" => is_sealed = true,
                TokenKind::Abstract => is_abstract = true,
                TokenKind::Final => {}
                TokenKind::Ident(word)
                    if matches!(word.as_str(), "base" | "interface" | "mixin") => {}
                _ => break,
            }
            self.bump();
        }
        self.expect(&TokenKind::Class, "`class`");
        (is_sealed, is_abstract)
    }

    /// `keyword T, U` clause of types, or empty.
    pub(super) fn parse_type_clause(&mut self, keyword: &TokenKind) -> Vec<DartType> {
        if !self.eat(keyword) {
            return Vec::new();
        }
        let mut types = vec![self.parse_type()];
        while self.eat(&TokenKind::Comma) {
            types.push(self.parse_type());
        }
        types
    }

    /// `mixin Name<T> on A implements B { … }`: a class whose members the
    /// classes that `with` it copy in.
    pub(super) fn parse_mixin(&mut self) -> DartDecl {
        let start = self.current().start;
        let pos = self.pos();
        self.bump();
        let name = self.expect_ident("mixin name");
        let type_params = self.parse_type_params();
        let constraints = if self.at_word("on") {
            self.bump();
            let mut types = vec![self.parse_type()];
            while self.eat(&TokenKind::Comma) {
                types.push(self.parse_type());
            }
            types
        } else {
            Vec::new()
        };
        let interfaces = self.parse_type_clause(&TokenKind::Implements);
        self.expect(&TokenKind::LBrace, "`{`");
        let members = self.parse_members(&name);
        DartDecl::Class(DartClass {
            is_sealed: false,
            is_abstract: false,
            name,
            type_params,
            superclass: None,
            mixins: Vec::new(),
            interfaces,
            is_mixin: true,
            constraints,
            fields: members.fields,
            constructors: members.constructors,
            methods: members.methods,
            pos,
            start,
        })
    }

    /// `type const Name<T>.named(Value representation) on Type implements … {}`
    /// after `extension`.
    pub(super) fn parse_extension_type(&mut self) {
        self.bump();
        let _is_const = self.eat(&TokenKind::Const);
        let name = self.expect_ident("extension type name");
        drop(self.parse_type_params());
        let _named = self
            .eat(&TokenKind::Dot)
            .then(|| self.expect_ident("constructor name"));
        self.expect(&TokenKind::LParen, "`(`");
        drop(self.parse_type());
        if self.at_identifier() {
            self.bump();
        }
        let _ = self.eat(&TokenKind::Comma);
        self.expect(&TokenKind::RParen, "`)`");
        if self.at_word("on") {
            self.bump();
            drop(self.parse_type());
        }
        let _interfaces = self.parse_type_clause(&TokenKind::Implements);
        self.expect(&TokenKind::LBrace, "`{`");
        drop(self.parse_members(&name));
    }

    /// `typedef Name<T> = Type;`.
    pub(super) fn parse_typedef(&mut self) -> DartDecl {
        let pos = self.pos();
        let start = self.current().start;
        self.bump();
        let name = self.expect_ident("typedef name");
        let type_params = self.parse_type_params();
        self.expect(&TokenKind::Eq, "`=`");
        let record = self.try_parse_record_fields();
        let target = if record.is_some() {
            DartType::Named {
                name: "Record".to_owned(),
                args: Vec::new(),
                pos,
            }
        } else {
            self.parse_type()
        };
        self.expect(&TokenKind::Semi, "`;`");
        DartDecl::Typedef {
            name,
            type_params,
            target,
            record,
            pos,
            start,
        }
    }

    /// `(A, B b, {C c})` followed by `;`: a record type's fields in order,
    /// positional ones named by slot; else `None` with the parser rewound.
    fn try_parse_record_fields(&mut self) -> Option<Vec<(String, DartType)>> {
        if self.peek() != &TokenKind::LParen {
            return None;
        }
        let (saved, saved_errs) = (self.idx, self.errors.len());
        self.bump();
        let mut fields = Vec::new();
        self.parse_record_field_group(&TokenKind::RParen, &mut fields);
        self.expect(&TokenKind::RParen, "`)`");
        if self.peek() == &TokenKind::Semi && self.errors.len() == saved_errs {
            return Some(fields);
        }
        self.idx = saved;
        self.errors.truncate(saved_errs);
        None
    }

    fn parse_record_field_group(
        &mut self,
        close: &TokenKind,
        fields: &mut Vec<(String, DartType)>,
    ) {
        while self.peek() != close && self.peek() != &TokenKind::Eof {
            if self.eat(&TokenKind::LBrace) {
                self.parse_record_field_group(&TokenKind::RBrace, fields);
                self.expect(&TokenKind::RBrace, "`}`");
            } else {
                let _ = self.eat(&TokenKind::Required);
                let ty = self.parse_type();
                let name = if self.at_identifier() {
                    self.expect_ident("record field name")
                } else {
                    osprey_ast::positional_field_name(fields.len())
                };
                fields.push((name, ty));
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
    }

    /// `part 'uri';` / `part of library;` declarations for a split library.
    pub(super) fn parse_part(&mut self) -> DartDecl {
        let pos = self.pos();
        self.bump();
        let declaration = if self.at_word("of") {
            self.bump();
            let owner = if matches!(self.peek(), TokenKind::StrLit(_)) {
                super::ast::PartOwner::Uri(self.parse_uri("part URI string"))
            } else {
                super::ast::PartOwner::Name(self.parse_dotted_name())
            };
            DartDecl::PartOf { owner, pos }
        } else {
            DartDecl::Part {
                uri: self.parse_uri("part URI string"),
                pos,
            }
        };
        self.expect(&TokenKind::Semi, "`;`");
        declaration
    }

    /// `a.b.c` through the dots.
    fn parse_dotted_name(&mut self) -> String {
        let mut name = self.expect_ident("library name");
        while self.eat(&TokenKind::Dot) {
            name.push('.');
            name.push_str(&self.expect_ident("library segment"));
        }
        name
    }

    /// `enum Name { a, b; members }` with payload-free cases and instance members.
    pub(super) fn parse_enum(&mut self) -> DartDecl {
        let start = self.current().start;
        let pos = self.pos();
        self.bump();
        let name = self.expect_ident("enum name");
        let mut enhanced = !self.parse_type_params().is_empty();
        enhanced |= !self.parse_type_clause(&TokenKind::With).is_empty();
        enhanced |= !self.parse_type_clause(&TokenKind::Implements).is_empty();
        self.expect(&TokenKind::LBrace, "`{`");
        let mut constants = Vec::new();
        while !matches!(
            self.peek(),
            TokenKind::Semi | TokenKind::RBrace | TokenKind::Eof
        ) {
            let (constant, other) = self.parse_enum_variant();
            enhanced |= other;
            if !constant.name.is_empty() {
                constants.push(constant);
            }
            if !self.eat(&TokenKind::Comma) {
                break;
            }
        }
        let methods = self.parse_enum_members(&name, &constants, pos, &mut enhanced);
        if enhanced {
            return DartDecl::Unlowered {
                construct: "enum fields, constructors, mixins, interfaces or static members",
                pos,
            };
        }
        DartDecl::Enum {
            name,
            variants: constants
                .into_iter()
                .map(|constant| constant.name)
                .collect(),
            methods,
            pos,
            start,
        }
    }

    fn parse_enum_members(
        &mut self,
        name: &str,
        constants: &[EnumConstant],
        pos: Position,
        unsupported: &mut bool,
    ) -> Vec<super::ast::DartFn> {
        let has_args = constants.iter().any(|constant| !constant.args.is_empty());
        if !self.eat(&TokenKind::Semi) {
            self.expect(&TokenKind::RBrace, "`}`");
            *unsupported |= has_args;
            return Vec::new();
        }
        let mut members = self.parse_members(name);
        let getters = if members.constructors.is_empty() && members.fields.is_empty() {
            (!has_args).then(Vec::new)
        } else {
            super::enum_fields::field_getters(name, constants, &members, pos)
        };
        *unsupported |= getters.is_none()
            || members
                .methods
                .iter()
                .any(|method| method.is_static || method.is_setter);
        members.methods.extend(getters.unwrap_or_default());
        members.methods
    }

    /// One enum constant with its constructor arguments, and whether it
    /// takes type arguments or names a constructor.
    fn parse_enum_variant(&mut self) -> (EnumConstant, bool) {
        self.skip_annotations();
        let has_type_args = !self.parse_type_params().is_empty();
        let mut name = self.expect_ident("enum value");
        let named = self
            .eat(&TokenKind::Dot)
            .then(|| self.expect_ident("constructor name"));
        let args = if self.peek() == &TokenKind::LParen {
            self.parse_call_args()
        } else {
            Vec::new()
        };
        if let Some(ref named) = named {
            name = format!("{name}.{named}");
        }
        (
            EnumConstant { name, args },
            has_type_args || named.is_some(),
        )
    }
}

/// The `null` a variable with no written value starts from, when its type takes one.
pub(super) fn starting_null(ty: Option<&DartType>) -> Option<DartExpr> {
    super::nullable::takes_null(ty?).then_some(DartExpr::Null)
}
