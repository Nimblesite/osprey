//! [FLAVOR-DART-EXTENSIONS] `extension Name<T> on Type { … }` desugars to
//! top-level functions. Each instance method or getter `m` becomes the
//! function `Name_m`, generic over the extension's type parameters then its
//! own, whose first parameter `this` has the `on` type. A call `x.m(…)` (or a
//! getter read `x.g`) that no class member of `x`'s declared class answers
//! reaches `Name_m` when `x`'s declared type is the `on` type, or, with `x`'s
//! type unknown, when `Name_m` is the only extension member named `m` and no
//! project class declares an instance member `m`. Osprey's uniform call
//! syntax then passes `x` as `this`. Static members, setters, operators and
//! fields of an extension, and extension types, remain unsupported.
use super::ast::{DartDecl, DartFn, DartParam, DartType, ParamFormal};
use super::hierarchy::ProjectIndex;
use super::parser::Parser;
use super::token::TokenKind;
use osprey_ast::Position;

/// One extension member and the function it lowers to.
#[derive(Debug, Clone)]
pub(super) struct ExtensionMember {
    /// The declared type name the extension applies to.
    pub(super) on: String,
    pub(super) member: String,
    pub(super) function: String,
    pub(super) is_getter: bool,
}

impl Parser {
    /// `extension Name on Type { … }` or `extension type Name(Value value) { … }`.
    pub(super) fn parse_extension(&mut self) -> Vec<DartDecl> {
        let pos = self.pos();
        self.bump();
        if self.at_word("type") && self.peek_at(1) != Some(&TokenKind::Lt) {
            self.parse_extension_type();
            let construct = "extension type declarations";
            return vec![DartDecl::Unlowered { construct, pos }];
        }
        let name = if self.at_identifier() && !self.at_word("on") {
            self.expect_ident("extension name")
        } else {
            format!("Extension_{}_{}", pos.line, pos.column)
        };
        let type_params = self.parse_type_params();
        let on = if self.at_word("on") {
            self.bump();
            Some(self.parse_type())
        } else {
            self.error_here("expected `on`");
            None
        };
        let _interfaces = self.parse_type_clause(&TokenKind::Implements);
        self.expect(&TokenKind::LBrace, "`{`");
        let members = self.parse_members(&name);
        let Some(on) = on else {
            return Vec::new();
        };
        let unsupported = !members.fields.is_empty() || !members.constructors.is_empty();
        desugar(&name, &type_params, &on, members.methods, unsupported, pos)
    }
}

/// The extension's functions and the index entry naming them.
fn desugar(
    name: &str,
    type_params: &[String],
    on: &DartType,
    methods: Vec<DartFn>,
    unsupported: bool,
    pos: Position,
) -> Vec<DartDecl> {
    let DartType::Named { name: on_name, .. } = on else {
        let construct = "extensions on function or nullable types";
        return vec![DartDecl::Unlowered { construct, pos }];
    };
    let mut decls = Vec::new();
    if unsupported || methods.iter().any(|m| !is_supported(m)) {
        let construct = "extension static members, fields, setters or operators";
        decls.push(DartDecl::Unlowered { construct, pos });
    }
    let members = methods
        .into_iter()
        .filter(is_supported)
        .map(|method| {
            let entry = ExtensionMember {
                on: on_name.clone(),
                member: method.name.clone(),
                function: format!("{name}_{}", method.name),
                is_getter: method.is_getter,
            };
            decls.push(DartDecl::Function(member_function(
                &entry.function,
                type_params,
                on,
                method,
            )));
            entry
        })
        .collect();
    decls.push(DartDecl::Extension(members));
    decls
}

fn is_supported(method: &DartFn) -> bool {
    !method.is_static && !method.is_setter && !method.name.starts_with("operator")
}

/// `method` as the top-level function `function(this: on, …)`.
fn member_function(
    function: &str,
    type_params: &[String],
    on: &DartType,
    method: DartFn,
) -> DartFn {
    let this = DartParam {
        name: "this".to_owned(),
        ty: Some(on.clone()),
        is_named: false,
        is_optional: false,
        formal: ParamFormal::Plain,
        default: None,
    };
    DartFn {
        is_getter: false,
        name: function.to_owned(),
        type_params: type_params
            .iter()
            .cloned()
            .chain(method.type_params)
            .collect(),
        params: std::iter::once(this).chain(method.params).collect(),
        ..method
    }
}

impl ProjectIndex {
    /// Record every extension member; a getter read `x.g` becomes a call.
    pub(super) fn collect_extensions(
        &mut self,
        files: &[(&super::ast::DartFile, &[super::token::Comment])],
    ) {
        for (file, _) in files {
            for decl in &file.decls {
                if let DartDecl::Extension(members) = decl {
                    self.extensions.extend(members.iter().cloned());
                }
            }
        }
        let getters = self
            .extensions
            .iter()
            .filter(|e| e.is_getter)
            .map(|e| e.member.clone());
        self.getters.extend(getters);
    }

    /// The function `x.member` reaches through an extension, for `x` of
    /// declared type `owner` (`None` when unknown).
    pub(super) fn extension_member(&self, owner: Option<&str>, member: &str) -> Option<String> {
        let mut candidates = self
            .extensions
            .iter()
            .filter(|entry| entry.member == member);
        if let Some(owner) = owner {
            if self.member_declarer(owner, member).is_some() {
                return None;
            }
            return candidates
                .find(|entry| entry.on == owner)
                .map(|entry| entry.function.clone());
        }
        let only = candidates.next()?;
        let declared = self.classes.values().any(|(_, class)| {
            class
                .methods
                .iter()
                .any(|m| m.name == member && !m.is_static)
                || class
                    .fields
                    .iter()
                    .any(|f| f.name == member && !f.is_static)
        });
        (candidates.next().is_none() && !declared).then(|| only.function.clone())
    }
}
