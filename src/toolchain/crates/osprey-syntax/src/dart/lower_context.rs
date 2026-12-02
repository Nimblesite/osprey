//! Declared Dart types used to resolve contextual enum shorthand.
use super::ast::{DartExpr, DartField, DartParam, DartType};
use super::lower::{enum_variant_name, Lowerer};
use osprey_ast::Expr;
use std::collections::BTreeMap;

impl Lowerer<'_> {
    pub(super) fn install_field_types(
        &mut self,
        fields: &[DartField],
    ) -> BTreeMap<String, DartType> {
        let types = fields
            .iter()
            .filter(|field| !field.is_static)
            .filter_map(|field| Some((field.name.clone(), field.ty.clone()?)))
            .collect();
        std::mem::replace(&mut self.field_types, types)
    }

    pub(super) fn install_parameter_types(
        &mut self,
        params: &[DartParam],
    ) -> BTreeMap<String, Option<DartType>> {
        let previous = self.bindings.clone();
        self.bindings.extend(
            params
                .iter()
                .map(|param| (param.name.clone(), param.ty.clone())),
        );
        previous
    }

    pub(super) fn enum_context(&self, expr: &DartExpr) -> Option<String> {
        let DartType::Named { name, .. } = self.declared_expression_type(expr)? else {
            return None;
        };
        Some(name.clone())
    }

    pub(super) fn declared_expression_type<'b>(
        &'b self,
        expr: &'b DartExpr,
    ) -> Option<&'b DartType> {
        match expr {
            DartExpr::Ident(name) => match self.bindings.get(name) {
                Some(ty) => ty.as_ref(),
                None => self.field_types.get(name),
            },
            DartExpr::Field { target, field } if matches!(target.as_ref(), DartExpr::Ident(name) if name == "this") => {
                self.field_types.get(field)
            }
            DartExpr::List(_, _, ty) => ty.as_ref(),
            DartExpr::CascadeReceiver(_) => {
                self.bindings.get(self.cascade_receiver.as_ref()?)?.as_ref()
            }
            DartExpr::Index { target, .. } => self.list_element_type(target),
            _ => None,
        }
    }

    pub(super) fn list_element_type<'b>(
        &'b self,
        expression: &'b DartExpr,
    ) -> Option<&'b DartType> {
        let DartType::Named { name, args, .. } = self.declared_expression_type(expression)? else {
            return None;
        };
        (name == "List").then_some(args.first()).flatten()
    }

    pub(super) fn enum_has_member(&self, class: &str, member: &str) -> bool {
        self.project
            .and_then(|index| index.enum_members.get(class))
            .is_some_and(|members| members.contains(member))
    }

    pub(super) fn lower_typed_value(&mut self, value: &DartExpr, ty: Option<&DartType>) -> Expr {
        if let Some(expr) = ty.and_then(|ty| self.contextual_witness_constructor(value, ty)) {
            return expr;
        }
        if let (DartExpr::DotShorthand { member, .. }, Some(DartType::Named { name, .. })) =
            (value, ty)
        {
            if self.enum_has_member(name, member) {
                return Expr::Identifier(enum_variant_name(name, member));
            }
        }
        self.lower_expr(value)
    }
}
