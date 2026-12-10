//! A sealed class's direct subclass names a variant of the sealed union, not
//! a type of its own: declarations typed as it hold union values
//! ([FLAVOR-DART-SEALED]).
use super::ast::{DartField, DartFn, DartType};
use super::hierarchy::ProjectIndex;

impl ProjectIndex {
    /// `ty` with every argument-free sealed variant replaced by its union.
    pub(super) fn sealed_widened(&self, ty: &DartType) -> DartType {
        match ty {
            DartType::Named { name, args, pos } => {
                if let Some(parent) = self.sealed_parents.get(name) {
                    let parent_arity = self
                        .classes
                        .get(parent)
                        .map_or(0, |(_, cls)| cls.type_params.len());
                    let widened_args = if parent_arity == 0 {
                        Vec::new()
                    } else {
                        args.iter().map(|arg| self.sealed_widened(arg)).collect()
                    };
                    return DartType::Named {
                        name: parent.clone(),
                        args: widened_args,
                        pos: *pos,
                    };
                }
                DartType::Named {
                    name: name.clone(),
                    args: args.iter().map(|arg| self.sealed_widened(arg)).collect(),
                    pos: *pos,
                }
            }
            DartType::Function { params, ret, pos } => DartType::Function {
                params: params.iter().map(|p| self.sealed_widened(p)).collect(),
                ret: Box::new(self.sealed_widened(ret)),
                pos: *pos,
            },
            DartType::Nullable(inner) => DartType::Nullable(Box::new(self.sealed_widened(inner))),
        }
    }

    pub(super) fn sealed_widened_field(&self, mut field: DartField) -> DartField {
        field.ty = field.ty.map(|ty| self.sealed_widened(&ty));
        field
    }

    /// Parameter and return types only; `receiver_tests` keep the variant.
    pub(super) fn sealed_widened_method(&self, mut method: DartFn) -> DartFn {
        for param in &mut method.params {
            param.ty = param.ty.take().map(|ty| self.sealed_widened(&ty));
        }
        method.return_type = method.return_type.map(|ty| self.sealed_widened(&ty));
        method
    }
}
