//! `e is T` over an erased `Object`/`Object?` value for the scalar types
//! ([FLAVOR-DART-RUNTIME-TYPE]). `Object` lowers to `any`, so the test is a
//! checked scalar arm ([TYPE-ANY-SCALAR-ARMS]): the box's descriptor decides
//! it, and a `Object?` value is first unwrapped from its `Success`. An `if`
//! whose condition tests a local promotes that local to `T` in the branch the
//! test guards, as Dart's flow analysis does.

use super::ast::{DartExpr, DartStmt, DartType};
use super::lower::Lowerer;
use osprey_ast::{Expr, MatchArm, Pattern, Position, Stmt, TypeExpr};

/// The binder a promoted value is matched into before it shadows the local.
const PROMOTED: &str = "__dart#promoted";

/// A scalar test on an erased value.
#[derive(Clone, Copy)]
pub(super) struct ErasedTest {
    /// The Osprey scalar the descriptor is tested for.
    scalar: &'static str,
    /// Whether the value is `Object?`, held in a `Result`.
    nullable: bool,
}

impl Lowerer<'_> {
    /// The scalar test `expr is ty` is, when `expr` is statically
    /// `Object`/`dynamic` (nullable or not) and `ty` a non-nullable scalar.
    pub(super) fn erased_scalar_test(&self, expr: &DartExpr, ty: &DartType) -> Option<ErasedTest> {
        let scalar = scalar_name(ty)?;
        let nullable = match self.expression_type_hint(expr)? {
            DartType::Nullable(inner) if is_erased(&inner) => true,
            source if is_erased(&source) => false,
            _ => return None,
        };
        Some(ErasedTest { scalar, nullable })
    }

    /// `expr is ty` / `expr is! ty` as a checked scalar match.
    pub(super) fn lower_erased_scalar_test(
        &mut self,
        expr: &DartExpr,
        negated: bool,
        ty: &DartType,
    ) -> Option<Expr> {
        let test = self.erased_scalar_test(expr, ty)?;
        let value = self.lower_expr(expr);
        Some(scalar_match(
            value,
            test,
            PROMOTED,
            Expr::Bool(!negated),
            Expr::Bool(negated),
        ))
    }

    /// `if (x is T) … else …` / `if (x is! T) … else …` over a local `x`:
    /// the branch the test guards sees `x` promoted to `T`, unless it assigns
    /// `x`. `lower_branch` lowers one branch as the enclosing statement form
    /// does.
    pub(super) fn lower_promoting_if(
        &mut self,
        cond: &DartExpr,
        then_branch: &[DartStmt],
        else_branch: &[DartStmt],
        pos: Position,
        mut lower_branch: impl FnMut(&mut Self, &[DartStmt]) -> Expr,
    ) -> Option<Expr> {
        let DartExpr::Is {
            expr, ty, negated, ..
        } = cond
        else {
            return None;
        };
        let DartExpr::Ident(name) = expr.as_ref() else {
            return None;
        };
        let test = self.erased_scalar_test(expr, ty)?;
        let (guarded, unguarded) = if *negated {
            (else_branch, then_branch)
        } else {
            (then_branch, else_branch)
        };
        if super::imperative::assigns(guarded, name) {
            return None;
        }
        let promoted = self.with_promoted(name, ty, |this| lower_branch(this, guarded));
        let otherwise = lower_branch(self, unguarded);
        let shadow = Stmt::Let {
            name: name.clone(),
            mutable: false,
            ty: None,
            value: Expr::Identifier(PROMOTED.to_owned()),
            doc: None,
            position: Some(pos),
        };
        let promoted = Expr::Block {
            statements: vec![shadow],
            value: Some(Box::new(promoted)),
            position: Some(pos),
        };
        let value = self.lower_expr(expr);
        Some(scalar_match(value, test, PROMOTED, promoted, otherwise))
    }

    /// Run `lower` with the local `name` typed as `ty`.
    fn with_promoted<T>(
        &mut self,
        name: &str,
        ty: &DartType,
        lower: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let previous = self.bindings.insert(name.to_owned(), Some(ty.clone()));
        let lowered = lower(self);
        let _ = match previous {
            Some(previous) => self.bindings.insert(name.to_owned(), previous),
            None => self.bindings.remove(name),
        };
        lowered
    }
}

/// `match value { binder: scalar => matched, _ => otherwise }`, reaching the
/// payload of a `Success` first when the value is nullable.
fn scalar_match(
    value: Expr,
    test: ErasedTest,
    binder: &str,
    matched: Expr,
    otherwise: Expr,
) -> Expr {
    let typed = Pattern::TypeAnnotated {
        name: binder.to_owned(),
        ty: TypeExpr::named(test.scalar),
    };
    let pattern = if test.nullable {
        Pattern::Constructor {
            name: "Success".to_owned(),
            fields: vec!["value".to_owned()],
            sub_patterns: vec![typed],
        }
    } else {
        typed
    };
    Expr::Match {
        value: Box::new(value),
        arms: vec![
            MatchArm {
                pattern,
                body: matched,
            },
            MatchArm {
                pattern: Pattern::Wildcard,
                body: otherwise,
            },
        ],
    }
}

fn is_erased(ty: &DartType) -> bool {
    matches!(ty, DartType::Named { name, args, .. }
        if args.is_empty() && matches!(name.as_str(), "Object" | "dynamic"))
}

fn scalar_name(ty: &DartType) -> Option<&'static str> {
    let DartType::Named { name, args, .. } = ty else {
        return None;
    };
    if !args.is_empty() {
        return None;
    }
    Some(match name.as_str() {
        "String" | "string" => "string",
        "int" => "int",
        "double" | "float" => "float",
        "bool" => "bool",
        _ => return None,
    })
}
