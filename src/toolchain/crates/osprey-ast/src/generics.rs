//! Generic-declaration nodes shared by every statement form that binds type
//! parameters: variance-annotated parameters and effect references carrying
//! type arguments. Implements [TYPE-GENERICS-DECL] and [EFFECTS-GENERIC-ROWS].

use crate::{EffectRef, TypeParam, Variance};

impl TypeParam {
    /// An unannotated (invariant) type parameter.
    pub fn invariant(name: impl Into<String>) -> TypeParam {
        TypeParam {
            name: name.into(),
            variance: Variance::Invariant,
        }
    }
}

impl EffectRef {
    /// A bare, un-instantiated effect reference.
    pub fn named(name: impl Into<String>) -> EffectRef {
        EffectRef {
            name: name.into(),
            type_args: Vec::new(),
            position: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TypeExpr;

    #[test]
    fn defaults_are_invariant_and_bare() {
        assert_eq!(TypeParam::invariant("T").variance, Variance::Invariant);
        assert_eq!(Variance::default(), Variance::Invariant);
        let e = EffectRef::named("Logger");
        assert_eq!(e.type_args, Vec::<TypeExpr>::new());
        assert_eq!(e.name, "Logger");
    }
}
