//! Turning `any` off. Implements [TYPE-ANY-OFF].
//!
//! `any` enters a program only through a type somebody wrote: inference never
//! picks it. So reporting every written type that names it finds every use, in
//! every flavor, `dynamic`, `Object`, `unknown` and `Any` included. The rule is
//! `allow` by default; a project that sets it to `deny` has no `any` at all.

use osprey_ast::{
    walk_statement, AstVisitor, EffectOperation, EffectRef, Expr, Pattern, Position, Program,
    SignatureItem, SignatureType, Stmt, TypeExpr,
};

use osprey_syntax::Flavor;

use crate::{ty::names, TypeWarning};

/// Shared rule identifier for compiler and editor diagnostics.
pub(crate) const ANY_TYPE: &str = "any-type";

/// Whether `ty` names `any` anywhere: it asks for an erased value, which is
/// stored as a box and never inferable away. It lives here and not on the AST,
/// where `any` is a type name like every other ([TYPE-ANY-NOT-IN-AST]).
#[must_use]
pub fn mentions_any(ty: &TypeExpr) -> bool {
    let parts = ty.generic_params.iter().chain(&ty.parameter_types);
    let inner = [&ty.array_element, &ty.return_type];
    let inner = inner.into_iter().filter_map(|part| part.as_deref());
    ty.name == names::ANY || parts.chain(inner).any(mentions_any)
}

const WRITTEN: &str = "This type uses `any`, which hides what the value is. Write the real type, or a union of the types it can be.";
const CLOJURE: &str = "Clojure holds every value as `any`, and this project turns `any` off. Allow `any-type` in `osprey.toml`, or write this file in another flavor.";

/// Every written type in `program` that names `any`, in source order. Nobody
/// writes a type in Clojure, so a whole Clojure file is one use of it.
#[must_use]
pub(crate) fn any_types(program: &Program, flavor: Flavor) -> Vec<TypeWarning> {
    let mut uses = Uses::default();
    for statement in &program.statements {
        if !crate::bundled::is_bundled_statement(statement) {
            walk_statement(statement, &mut uses);
        }
    }
    uses.found.sort_unstable();
    uses.found.dedup();
    let clojure = flavor == Flavor::Clojure;
    let message = if clojure { CLOJURE } else { WRITTEN };
    let reported = if clojure { 1 } else { usize::MAX };
    uses.found
        .into_iter()
        .take(reported)
        .map(|(line, column)| TypeWarning {
            message: message.to_owned(),
            position: (line > 0).then_some(Position { line, column }),
            rule: ANY_TYPE,
        })
        .collect()
}

/// The places found so far, and the statement being read, whose position
/// stands in for a type that carries none.
#[derive(Default)]
struct Uses {
    found: Vec<(u32, u32)>,
    statement: Option<Position>,
}

impl Uses {
    fn at(&mut self, position: Option<Position>) {
        let place = position.or(self.statement).unwrap_or_default();
        self.found.push((place.line, place.column));
    }

    /// A frontend that keeps no place for a type gives it line zero, so the
    /// statement's place is used. Module contracts are filled in later than
    /// this lint reads a file.
    fn written(&mut self, ty: &TypeExpr) {
        if mentions_any(ty) {
            self.at(ty.position.filter(|position| position.line > 0));
        }
    }

    fn all<'a>(&mut self, types: impl IntoIterator<Item = &'a TypeExpr>) {
        for ty in types {
            self.written(ty);
        }
    }

    fn effects(&mut self, effects: &[EffectRef]) {
        self.all(effects.iter().flat_map(|effect| &effect.type_args));
    }

    /// An operation keeps its whole type as text.
    fn operations(&mut self, operations: &[EffectOperation]) {
        for operation in operations {
            if text_names_any(&operation.ty) {
                self.at(operation.position);
            }
        }
    }

    fn signature(&mut self, item: &SignatureItem) {
        match item {
            SignatureItem::Value { ty, position, .. }
            | SignatureItem::Type {
                definition: SignatureType::Manifest(ty),
                position,
                ..
            } => {
                if mentions_any(ty) {
                    self.at(ty.position.or(*position));
                }
            }
            SignatureItem::Function {
                parameters,
                return_type,
                effects,
                position,
                ..
            } => {
                let arguments = effects.iter().flat_map(|effect| &effect.type_args);
                let mut types = parameters.iter().chain([return_type]).chain(arguments);
                if types.any(mentions_any) {
                    self.at(*position);
                }
            }
            SignatureItem::Effect { operations, .. } => self.operations(operations),
            SignatureItem::Type { .. } | SignatureItem::Module { .. } => {}
        }
    }

    fn pattern(&mut self, pattern: &Pattern) {
        match pattern {
            Pattern::TypeAnnotated { ty, .. } => self.written(ty),
            Pattern::Constructor {
                sub_patterns: inner,
                ..
            }
            | Pattern::List {
                elements: inner, ..
            }
            | Pattern::Or(inner) => {
                for slot in inner {
                    self.pattern(slot);
                }
            }
            Pattern::Structural { fields, .. } => {
                for (_, slot) in fields {
                    self.pattern(slot);
                }
            }
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Binding(_) => {}
        }
    }
}

/// Whether type text such as `List<any>` names `any`. A record field's name
/// is followed by a colon, so `{ any: int }` does not.
fn text_names_any(text: &str) -> bool {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(names::ANY).any(|(start, name)| {
        let (before, rest) = text.split_at(start);
        let after = rest.strip_prefix(name).unwrap_or_default();
        !before.ends_with(word) && !after.starts_with(word) && !after.trim_start().starts_with(':')
    })
}

impl AstVisitor for Uses {
    fn statement(&mut self, statement: &Stmt) {
        self.statement = osprey_ast::stmt_meta::statement_position(statement).or(self.statement);
        match statement {
            Stmt::Let { ty, .. } => self.all(ty),
            Stmt::Function {
                parameters,
                return_type,
                effects,
                ..
            } => {
                self.all(parameters.iter().filter_map(|p| p.ty.as_ref()));
                self.all(return_type);
                self.effects(effects);
            }
            Stmt::Extern {
                parameters,
                return_type,
                ..
            } => self.all(parameters.iter().map(|p| &p.ty).chain(return_type)),
            Stmt::Type {
                variants, alias, ..
            } => {
                self.all(alias);
                let mut fields = variants.iter().flat_map(|variant| &variant.fields);
                if fields.any(|field| text_names_any(&field.ty)) {
                    self.at(None);
                }
            }
            Stmt::Effect { operations, .. } => self.operations(operations),
            Stmt::Signature { items, .. } => items.iter().for_each(|item| self.signature(item)),
            Stmt::Import(_)
            | Stmt::Namespace { .. }
            | Stmt::Module { .. }
            | Stmt::Assignment { .. }
            | Stmt::Expr { .. } => {}
        }
    }

    fn expression(&mut self, expression: &Expr) {
        match expression {
            Expr::TypeApply { type_args, .. } | Expr::TypeConstructor { type_args, .. } => {
                self.all(type_args);
            }
            Expr::Lambda {
                parameters,
                return_type,
                ..
            } => self.all(
                parameters
                    .iter()
                    .filter_map(|p| p.ty.as_ref())
                    .chain(return_type),
            ),
            Expr::Match { arms, .. } | Expr::Select { arms, .. } => {
                for arm in arms {
                    self.pattern(&arm.pattern);
                }
            }
            _ => {}
        }
    }
}
