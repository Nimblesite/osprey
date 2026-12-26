//! [FLAVOR-DART-ARITH] `a ?? 1` with a `double?` `a`. Dart reads the whole
//! number by the type the place wants: a double where a `double` is wanted or
//! nothing says what is, as in `final x = a ?? 1`, and an `int` where any
//! object may stand, as in `print(a ?? 1)`. A `num` here holds only doubles, so
//! a place that wants one is refused rather than given `1.0`.
use super::ast::{DartExpr, DartType};
use super::collection_maps::as_any;
use super::lower::Lowerer;
use super::lower_expr::is_double_type;
use super::lower_forms::positional_call;
use super::numbers::as_double;
use osprey_ast::{Expr, Position};

/// Why such a fallback is refused where its place does not decide its type.
pub(super) const UNPLACED: &str = "whether the whole number after `??` is a `double` here is not \
     known. Write it as a double, such as `1.0`";

const GIVEN: &str = "__dart#given";

/// What a place makes of the whole number.
#[derive(Clone, Copy)]
pub(super) enum Wanted {
    /// A double.
    Double,
    /// The `int` it is, held as an `any` beside the double.
    Object,
    /// The text of either.
    Text,
}

impl Wanted {
    /// What a place of type `ty` wants, unless it is a type that says
    /// nothing certain.
    fn of(ty: &DartType) -> Option<Self> {
        match ty.non_nullable() {
            DartType::Named { name, .. } => match name.as_str() {
                "double" | "dynamic" => Some(Self::Double),
                "Object" => Some(Self::Object),
                _ => None,
            },
            _ => None,
        }
    }
}

impl Lowerer<'_> {
    /// `value` with its whole numbers read as doubles, when it is a fallback
    /// whose type its place decides.
    pub(super) fn widened_fallback(&self, value: &DartExpr) -> Option<DartExpr> {
        let (left, right, pos) = self.open_sides(value)?;
        let right = as_double(right).or_else(|| self.widened_fallback(right))?;
        Some(DartExpr::Binary {
            op: "??".to_owned(),
            left: Box::new(left.clone()),
            right: Box::new(right),
            pos,
        })
    }

    /// `value` where a `ty` is wanted, when it is such a fallback and `ty`
    /// says what it is.
    pub(super) fn lower_fallback_at(
        &mut self,
        value: &DartExpr,
        ty: Option<&DartType>,
    ) -> Option<Expr> {
        self.lower_open_fallback(value, Wanted::of(ty?)?)
    }

    /// `value` where nothing says what type is wanted.
    pub(super) fn lower_unplaced(&mut self, value: &DartExpr) -> Expr {
        self.lower_open_fallback(value, Wanted::Double)
            .unwrap_or_else(|| self.lower_expr(value))
    }

    /// `value` as `wanted` makes of it, when its place decides its type.
    pub(super) fn lower_open_fallback(&mut self, value: &DartExpr, wanted: Wanted) -> Option<Expr> {
        let widened = self.widened_fallback(value)?;
        if matches!(wanted, Wanted::Double) {
            return Some(self.lower_expr(&widened));
        }
        let (left, right, pos) = self.open_sides(value)?;
        let given = Expr::Identifier(GIVEN.to_owned());
        let given = match wanted {
            Wanted::Text => positional_call("dartDoubleText", vec![given]),
            _ => as_any(given, pos),
        };
        let left = self.lower_expr(left);
        let right = match (self.lower_open_fallback(right, wanted), wanted) {
            (Some(nested), _) => nested,
            (None, Wanted::Text) => positional_call("toString", vec![self.lower_expr(right)]),
            (None, _) => as_any(self.lower_expr(right), pos),
        };
        Some(super::nullable::match_some(left, GIVEN, given, right))
    }

    /// The sides of `a ?? b` when `a` is a `double?` and `b` a whole number.
    fn open_sides<'e>(
        &self,
        value: &'e DartExpr,
    ) -> Option<(&'e DartExpr, &'e DartExpr, Position)> {
        match value {
            DartExpr::Binary {
                op,
                left,
                right,
                pos,
            } if op == "??" => self
                .is_open_fallback(left, right)
                .then_some((left, right, *pos)),
            _ => None,
        }
    }

    /// Whether `left ?? right` is a `double?` and a whole number.
    pub(super) fn is_open_fallback(&self, left: &DartExpr, right: &DartExpr) -> bool {
        let kept = self.expression_type_hint(left);
        matches!(kept, Some(DartType::Nullable(_)))
            && is_double_type(kept.as_ref())
            && (as_double(right).is_some() || self.open_sides(right).is_some())
    }
}
