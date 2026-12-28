//! A type arm over an `any` (`t: Tree => …`) says what the value is, so where
//! every function it can hold has a written row, its declaration says all that
//! a call through it performs ([EFFECTS-FIELD-ROWS], [TYPE-ANY-REIFIED]). Such
//! a value is not followed back to where it was built: a function that walks
//! nested data by calling itself would add a path for each way down, and each
//! round of the solver would multiply them.
//!
//! An `any` field can hold any function at all, and only a type arm takes one
//! out again. So one arm in the program that could answer a function without a
//! written row turns this off, and every value is followed as before.
use super::field_rows::FieldInstance;
use super::Value;
use crate::convert::{type_expr_to_type, type_name_to_type};
use crate::ty::{names, Type};
use osprey_ast::{walk_program, AstVisitor, Expr, Pattern, Program};
use osprey_ast::{TypeExpr, TypeParam, TypeVariant};
use std::collections::{BTreeMap, BTreeSet, HashMap};

/// What the fields of each declared type hold.
#[derive(Default)]
pub(super) struct SealedTypes {
    /// The types of the fields of each type without parameters, but for the
    /// functions that have a written row.
    fields: BTreeMap<String, Vec<Type>>,
    /// Types this search does not look into: a generic type or an alias.
    open: BTreeSet<String>,
    /// Whether every arm in the program answers a sealed type.
    closed: bool,
}

impl SealedTypes {
    pub(super) fn collect(
        &mut self,
        name: &str,
        parameters: &[TypeParam],
        variants: &[TypeVariant],
        alias: Option<&TypeExpr>,
    ) {
        if !parameters.is_empty() || alias.is_some() || variants.is_empty() {
            let _ = self.open.insert(name.to_owned());
        }
        let none = HashMap::new();
        let fields = variants.iter().flat_map(|variant| &variant.fields);
        let written = fields
            .map(|field| (type_name_to_type(&field.ty, &none), field.effects.is_some()))
            .filter(|(ty, has_row)| !(*has_row && matches!(ty, Type::Fun { .. })))
            .map(|(ty, _)| ty);
        self.fields
            .entry(name.to_owned())
            .or_default()
            .extend(written);
    }

    /// Reads every arm of `program`, once its types are collected.
    pub(super) fn close(&mut self, program: &Program) {
        let mut arms = Arms {
            types: self,
            sealed: true,
        };
        walk_program(program, &mut arms);
        self.closed = arms.sealed;
    }

    fn seals(&self, pattern: &Pattern) -> bool {
        match pattern {
            Pattern::TypeAnnotated { ty, .. } => {
                let ty = type_expr_to_type(ty, &HashMap::new());
                self.is_sealed(&ty, &mut BTreeSet::new())
            }
            Pattern::Constructor {
                sub_patterns: inner,
                ..
            }
            | Pattern::List {
                elements: inner, ..
            }
            | Pattern::Or(inner) => inner.iter().all(|slot| self.seals(slot)),
            Pattern::Structural { .. } => false,
            Pattern::Wildcard | Pattern::Literal(_) | Pattern::Binding(_) => true,
        }
    }

    /// The value an arm typed `written` binds, where its type says all that the
    /// value can perform.
    pub(super) fn bound_value(&self, written: &TypeExpr) -> Option<Value> {
        let ty = type_expr_to_type(written, &HashMap::new());
        let (true, Type::Con { name, .. }) = (self.closed, &ty) else {
            return None;
        };
        let holds_any = *name == names::LIST || *name == names::MAP;
        let declared = self.fields.contains_key(name);
        if !(holds_any || declared) || !self.is_sealed(&ty, &mut BTreeSet::new()) {
            return None;
        }
        Some(Value {
            field_owner: declared.then(|| FieldInstance {
                name: name.clone(),
                arguments: Vec::new(),
            }),
            ..Value::unknown_value()
        })
    }

    fn is_sealed(&self, ty: &Type, seen: &mut BTreeSet<String>) -> bool {
        let Type::Con { name, args } = ty else {
            return false;
        };
        if !args.iter().all(|argument| self.is_sealed(argument, seen)) {
            return false;
        }
        if self.open.contains(name) {
            return false;
        }
        match self.fields.get(name) {
            Some(_) if !seen.insert(name.clone()) => true,
            Some(fields) => fields.iter().all(|field| self.is_sealed(field, seen)),
            None => is_plain(name),
        }
    }
}

/// Looks for an arm that could take a function without a written row out of an
/// `any`.
struct Arms<'a> {
    types: &'a SealedTypes,
    sealed: bool,
}

impl AstVisitor for Arms<'_> {
    fn expression(&mut self, expression: &Expr) {
        if let Expr::Match { arms, .. } | Expr::Select { arms, .. } = expression {
            self.sealed = self.sealed && arms.iter().all(|arm| self.types.seals(&arm.pattern));
        }
    }
}

/// Whether the built-in type `name` holds no function that its arguments do not say.
fn is_plain(name: &str) -> bool {
    crate::numeric::Numeric::of_name(name).is_some()
        || [
            names::ANY,
            names::STRING,
            names::BOOL,
            names::UNIT,
            names::LIST,
            names::MAP,
        ]
        .contains(&name)
}
