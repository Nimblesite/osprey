//! `super.name` constructor parameters ([FLAVOR-DART-SUBCLASS]): each passes
//! its argument to the superclass constructor's parameter of the same name.
use super::ast::{DartClass, DartExpr, DartParam, DartType, ParamFormal};
use super::hierarchy::ProjectIndex;

impl ProjectIndex {
    /// `class`'s named constructor parameter that ends up initializing
    /// `field`, through `this.field` here or `super.field` above.
    pub(super) fn field_param(&self, class: &str, field: &str) -> Option<&DartParam> {
        let (_, own) = self.classes.get(class)?;
        let param = own
            .unnamed_constructor()?
            .params
            .iter()
            .find(|p| p.name == field && p.is_named)?;
        if param.initializes_field() {
            return Some(param);
        }
        (param.formal == ParamFormal::Super && self.field_param(superclass(own)?, field).is_some())
            .then_some(param)
    }

    /// `defaults` plus, for each `super.name` parameter without a default of
    /// its own, the default the superclass constructor gives `name`.
    pub(super) fn with_super_param_defaults(
        &self,
        class: &DartClass,
        mut defaults: Vec<(String, DartExpr)>,
    ) -> Vec<(String, DartExpr)> {
        let Some(ctor) = class.unnamed_constructor() else {
            return defaults;
        };
        for param in ctor
            .params
            .iter()
            .filter(|p| p.formal == ParamFormal::Super)
        {
            if defaults.iter().any(|(name, _)| *name == param.name) {
                continue;
            }
            if let Some(default) = self.super_default(class, &param.name) {
                defaults.push((param.name.clone(), default));
            }
        }
        defaults
    }

    fn super_default(&self, class: &DartClass, name: &str) -> Option<DartExpr> {
        let (_, parent) = self.classes.get(superclass(class)?)?;
        let param = parent
            .unnamed_constructor()?
            .params
            .iter()
            .find(|p| p.name == name)?;
        match &param.default {
            Some(default) => Some(default.clone()),
            None if param.formal == ParamFormal::Super => self.super_default(parent, name),
            None => None,
        }
    }
}

fn superclass(class: &DartClass) -> Option<&str> {
    match class.superclass.as_ref()? {
        DartType::Named { name, .. } => Some(name),
        _ => None,
    }
}
