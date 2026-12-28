//! [FLAVOR-DART-RECORD-PATTERNS] Dart positional records use the canonical structural AST.
use super::ast::{DartExpr, DartPattern, DartType};
use super::lower::Lowerer;
use super::receiver_witness::witness_key;
use osprey_ast::{positional_field_name, tuple_pattern, Expr, FieldAssignment, Pattern, Position};
use std::collections::BTreeMap;

impl Lowerer<'_> {
    pub(super) fn lower_record(&mut self, values: &[DartExpr]) -> Expr {
        Expr::Object(
            values
                .iter()
                .enumerate()
                .map(|(index, value)| FieldAssignment {
                    name: positional_field_name(index),
                    value: self.lower_expr(value),
                })
                .collect(),
        )
    }

    /// `(a: 1, b: 2)`: the one record typedef with exactly these fields when
    /// the project declares one, else an anonymous record
    /// ([FLAVOR-DART-RECORDS]).
    pub(super) fn lower_named_record(&mut self, fields: &[(String, DartExpr)]) -> Expr {
        let lowered: Vec<FieldAssignment> = fields
            .iter()
            .map(|(name, value)| FieldAssignment {
                name: name.clone(),
                value: self.lower_expr(value),
            })
            .collect();
        let names = fields.iter().map(|(name, _)| name.clone()).collect();
        match self
            .project
            .and_then(|index| index.record_typedefs.get(&names))
            .map(Vec::as_slice)
        {
            Some([typedef]) => Expr::TypeConstructor {
                name: typedef.clone(),
                type_args: Vec::new(),
                fields: lowered,
            },
            _ => Expr::Object(lowered),
        }
    }

    pub(super) fn lower_value_pattern(
        &mut self,
        pattern: &DartPattern,
        value: &DartExpr,
    ) -> Pattern {
        match (pattern, value) {
            (DartPattern::Record(slots), DartExpr::Record(values))
                if slots.len() == values.len() =>
            {
                tuple_pattern(
                    slots
                        .iter()
                        .zip(values)
                        .map(|(slot, value)| self.lower_value_pattern(slot, value))
                        .collect(),
                )
            }
            (DartPattern::TypedBinding { name, ty, .. }, value)
                if self.same_pattern_type(ty, value) =>
            {
                if name == "_" {
                    Pattern::Wildcard
                } else {
                    Pattern::Binding(name.clone())
                }
            }
            (DartPattern::Or(alternatives), value) => Pattern::Or(
                alternatives
                    .iter()
                    .map(|pattern| self.lower_value_pattern(pattern, value))
                    .collect(),
            ),
            _ => self.lower_pattern(pattern, self.enum_context(value).as_deref()),
        }
    }

    fn same_pattern_type(&self, declared: &DartType, value: &DartExpr) -> bool {
        let actual = self
            .expression_type_hint(value)
            .and_then(|ty| witness_key(&ty));
        witness_key(declared).is_some_and(|expected| actual.as_ref() == Some(&expected))
    }

    pub(super) fn with_pattern_bindings<T>(
        &mut self,
        pattern: &DartPattern,
        work: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let mut bindings = BTreeMap::new();
        pattern_bindings(pattern, &mut bindings);
        self.type_variant_bindings(pattern, &mut bindings);
        if bindings.is_empty() {
            return work(self);
        }
        let previous = self.bindings.clone();
        for name in bindings.keys() {
            self.drop_mirror(name);
        }
        self.bindings.extend(bindings);
        let lowered = work(self);
        self.bindings = previous;
        lowered
    }
}

impl Lowerer<'_> {
    /// A class pattern's field binders take the declared field types, so a
    /// bound `T?` stays a `T?` ([FLAVOR-DART-NULLABLE]).
    fn type_variant_bindings(
        &self,
        pattern: &DartPattern,
        bindings: &mut BTreeMap<String, Option<DartType>>,
    ) {
        match pattern {
            DartPattern::Record(slots) | DartPattern::Or(slots) => {
                for slot in slots {
                    self.type_variant_bindings(slot, bindings);
                }
            }
            DartPattern::Variant { name, fields } => {
                let owner = super::lower_context::named_dart_type(name, Position::default());
                for (field, binder) in fields {
                    let declared = self
                        .project
                        .and_then(|project| project.instance_member_type(&owner, field));
                    if let (Some(slot), Some(ty)) = (bindings.get_mut(binder), declared) {
                        *slot = Some(ty);
                    }
                }
            }
            _ => {}
        }
    }
}

fn pattern_bindings(pattern: &DartPattern, bindings: &mut BTreeMap<String, Option<DartType>>) {
    match pattern {
        DartPattern::Binding(name) => {
            drop(bindings.insert(name.clone(), None));
        }
        DartPattern::TypedBinding { name, ty, .. } if name != "_" => {
            drop(bindings.insert(name.clone(), Some(ty.clone())));
        }
        DartPattern::Record(slots) | DartPattern::Or(slots) => {
            for slot in slots {
                pattern_bindings(slot, bindings);
            }
        }
        DartPattern::Variant { fields, .. } => bindings.extend(
            fields
                .iter()
                .filter(|(_, name)| name != "_")
                .map(|(_, name)| (name.clone(), None)),
        ),
        _ => {}
    }
}
