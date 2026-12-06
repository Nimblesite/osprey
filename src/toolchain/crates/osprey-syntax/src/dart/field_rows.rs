//! [FLAVOR-DART-FIELD-ROWS] A Dart function-typed instance field lowers with
//! the closed empty effect row `![]` ([EFFECTS-FIELD-ROWS]), so a call through
//! the field is provably pure wherever the value travels. The row is left off
//! when a parameter of the field's function type is itself a function or a
//! type parameter of the class (which a construction may instantiate with a
//! function): Osprey writes no row on a parameter's function type, so a stored
//! function that calls that parameter could never be proven to fit `![]`.
use super::ast::{DartField, DartType};
use super::lower::Lowerer;
use osprey_ast::TypeField;

impl Lowerer<'_> {
    /// The record fields of a class's instance fields, with their rows.
    pub(super) fn instance_type_fields(
        &self,
        fields: &[DartField],
        type_params: &[String],
    ) -> Vec<TypeField> {
        fields
            .iter()
            .filter(|field| !field.is_static)
            .map(|field| TypeField {
                name: field.name.clone(),
                ty: field
                    .ty
                    .as_ref()
                    .map_or_else(|| "any".to_owned(), |ty| self.type_string(ty)),
                constraint: None,
                effects: field
                    .ty
                    .as_ref()
                    .is_some_and(|ty| closes_row(ty, type_params))
                    .then(Vec::new),
            })
            .collect()
    }
}

/// Whether a field of type `ty` gets the closed row `![]`.
fn closes_row(ty: &DartType, type_params: &[String]) -> bool {
    let DartType::Function { params, .. } = ty else {
        return false;
    };
    !params.iter().any(|param| may_be_called(param, type_params))
}

/// Whether a parameter of this type may hold a function its callee calls.
fn may_be_called(ty: &DartType, type_params: &[String]) -> bool {
    match ty {
        DartType::Function { .. } => true,
        DartType::Nullable(inner) => may_be_called(inner, type_params),
        DartType::Named { name, args, .. } => args.is_empty() && type_params.contains(name),
    }
}
