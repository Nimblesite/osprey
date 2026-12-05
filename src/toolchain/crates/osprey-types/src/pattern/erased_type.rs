//! Checked type arms over an erased `any` ([TYPE-ANY-REIFIED]).
//!
//! A value converted to `any` carries a tag naming its exact type. A literal
//! arm or a type-annotated arm over `any` is therefore not a raw read: codegen
//! compares the tag with the arm's type first and reads the payload only when
//! they are the same type, so the arm declines every other value.

use crate::check::Checker;
use crate::convert::type_expr_to_type;
use crate::numeric::Numeric;
use crate::ty::{has_type_var, names, Type};
use osprey_ast::{Expr, Pattern};
use std::collections::HashMap;

/// The type a pattern tests an erased value for, when it is a checked arm: a
/// literal's own scalar or an annotation's type.
pub(super) fn checked_type(pattern: &Pattern) -> Option<Type> {
    match pattern {
        Pattern::Literal(literal) => literal_scalar(literal),
        Pattern::TypeAnnotated { ty, .. } => Some(type_expr_to_type(ty, &HashMap::new())),
        _ => None,
    }
}

fn literal_scalar(literal: &Expr) -> Option<Type> {
    let name = match literal {
        Expr::Integer(_) => names::INT,
        Expr::Float(_) => names::FLOAT,
        Expr::Str(_) => names::STRING,
        Expr::Bool(_) => names::BOOL,
        _ => return None,
    };
    Some(Type::con(name, vec![]))
}

/// The built-in generic types an arm can name without their arguments.
const FAMILIES: [&str; 3] = [names::LIST, names::MAP, names::RESULT];

impl Checker {
    /// Why an arm of type `ty` cannot be tested against an erased value's
    /// tag, or `None` when it can: the type must be complete, and its head
    /// must be one a tag names.
    pub(super) fn untestable(&self, ty: &Type) -> Option<String> {
        if has_type_var(ty) {
            return Some(format!(
                "`{ty}` is not a complete type: an arm over an erased `any` names every type argument"
            ));
        }
        let tagged = match ty {
            Type::Fun { .. } => true,
            Type::Con { name, args } => self.tagged_head(name, args),
            _ => false,
        };
        (!tagged).then(|| {
            format!("a value of type `{ty}` cannot be selected from an erased `any` by its type")
        })
    }

    fn tagged_head(&self, name: &str, args: &[Type]) -> bool {
        match name {
            names::LIST => args.len() == 1,
            names::MAP => args.first().is_some_and(|key| key.is_named(names::STRING)),
            names::STRING | names::BOOL => args.is_empty(),
            numeric if Numeric::of_name(numeric).is_some() => args.is_empty(),
            names::RESULT => args.len() == 2,
            declared => self.declares(declared, args.len()),
        }
    }

    /// Whether `ty` names a generic type without its type arguments: an arm
    /// of that type tests the family and keeps the value erased
    /// ([TYPE-ANY-FAMILY]).
    pub(super) fn is_family(&self, ty: &Type) -> bool {
        let Type::Con { name, args } = ty else {
            return false;
        };
        let generic = |ctor: &crate::check::CtorInfo| !ctor.type_params.is_empty();
        let declared = || self.ctors.values().any(|c| c.owner == *name && generic(c));
        args.is_empty() && (FAMILIES.contains(&name.as_str()) || declared())
    }

    /// Whether `name` is a declared union or record taking `arity` type
    /// arguments.
    fn declares(&self, name: &str, arity: usize) -> bool {
        let owners = self.ctors.values().filter(|ctor| ctor.owner == name);
        owners
            .into_iter()
            .any(|ctor| ctor.type_params.len() == arity)
    }
}
