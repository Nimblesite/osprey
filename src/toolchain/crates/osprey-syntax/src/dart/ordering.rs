//! [FLAVOR-DART-ORDER] `a.compareTo(b)`: below zero, zero or above zero, by
//! the static type of `a`. A class's own `compareTo` is an ordinary method.
use super::ast::{DartArg, DartExpr, DartType};
use super::lower::Lowerer;
use super::lower_forms::positional_call;
use osprey_ast::{Expr, Position};

const COMPARE_TO: &str = "compareTo";

/// The core function that orders two values of the built-in type `ty`.
fn built_in_order(ty: &DartType) -> Option<&'static str> {
    let DartType::Named { name, .. } = ty.non_nullable() else {
        return None;
    };
    match name.as_str() {
        "int" => Some("dartCompareInts"),
        "double" | "num" => Some("dartCompareFloats"),
        "String" | "string" => Some("dartCompareStrings"),
        _ => None,
    }
}

impl Lowerer<'_> {
    /// Whether `a.compareTo(b)` orders two values of type `ty`.
    pub(super) fn compares_to(&self, ty: &DartType) -> bool {
        built_in_order(ty).is_some() || self.declares_order(ty)
    }

    fn declares_order(&self, ty: &DartType) -> bool {
        let DartType::Named { name, .. } = ty.non_nullable() else {
            return false;
        };
        self.project.is_some_and(|project| {
            let methods = project.inherited_methods(name);
            methods.iter().any(|method| method.name == COMPARE_TO)
        })
    }

    pub(super) fn lower_compare_to(
        &mut self,
        target: &DartExpr,
        args: &[DartArg],
        pos: Position,
    ) -> Option<Expr> {
        let [DartArg { name: None, value }] = args else {
            return None;
        };
        let ty = self.expression_type_hint(target);
        if ty.as_ref().is_some_and(|ty| self.declares_order(ty)) {
            return None;
        }
        let other = self.expression_type_hint(value);
        let Some(order) = ty.as_ref().and_then(built_in_order) else {
            return Some(self.unlowered("`compareTo` on a value of this type", pos));
        };
        let floats = "dartCompareFloats";
        if order != floats && other.as_ref().and_then(built_in_order) != Some(floats) {
            let sides = [target, value].map(|side| self.lower_expr(side));
            return Some(positional_call(order, sides.into()));
        }
        let sides = [target, value].map(|side| self.lower_numeric_arg(side, true));
        Some(positional_call(floats, sides.into()))
    }
}
