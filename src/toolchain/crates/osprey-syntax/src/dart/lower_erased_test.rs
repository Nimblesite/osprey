//! `e is T` over an erased `Object`/`Object?` value
//! ([FLAVOR-DART-RUNTIME-TYPE]). `Object` lowers to `any`, so the test is a
//! type arm: an exact one for a scalar and a collection of scalars
//! ([TYPE-ANY-REIFIED]), a family one for `List`, `Map` and `Function`
//! ([TYPE-ANY-FAMILY]). An `Object?` value is first unwrapped from its
//! `Success`. An `if`
//! whose condition tests a local promotes that local to `T` in the branch the
//! test guards, as Dart's flow analysis does.

use super::ast::{DartExpr, DartStmt, DartType};
use super::lower::Lowerer;
use osprey_ast::{Expr, MatchArm, Pattern, Position, Stmt, TypeExpr};

/// The binder a promoted value is matched into before it shadows the local.
const PROMOTED: &str = "__dart#promoted";

/// How a test on an erased or nullable value promotes the tested local.
enum Promotion {
    Scalar(ErasedTest),
    Tagged(super::runtime_tag::TaggedRecovery),
    /// A vtable family value narrowed to one of its members: the value is
    /// already the family record, so only its static type changes
    /// ([FLAVOR-DART-MEMBER-SLOTS]).
    Family,
    /// A nullable local narrowed to non-nullable by `x != null` / `x == null`.
    NonNull,
}

/// A type test on an erased value.
#[derive(Clone)]
pub(super) struct ErasedTest {
    /// The Osprey type the arm tests for.
    tested: TypeExpr,
    /// Whether the value is `Object?`, held in a `Result`.
    nullable: bool,
    /// Whether the arm proves the whole type, so the tested local can be
    /// read at it. A family arm proves no type argument.
    promotes: bool,
}

impl Lowerer<'_> {
    /// The scalar test `expr is ty` is, when `expr` is statically
    /// `Object`/`dynamic` (nullable or not) and `ty` a non-nullable scalar.
    pub(super) fn erased_scalar_test(&self, expr: &DartExpr, ty: &DartType) -> Option<ErasedTest> {
        let (tested, promotes) = self.tested_type(ty)?;
        let nullable = self.erased_source(expr)?;
        Some(ErasedTest {
            tested,
            nullable,
            promotes,
        })
    }

    /// The Osprey type `is ty` tests an erased value for, and whether the
    /// test proves all of it. Dart's `List` is a list of any element, which
    /// is the list family; `List<int>` has no subtype but itself, so it is
    /// exact. A collection of a type that has subtypes is left to the other
    /// lowerings.
    fn tested_type(&self, ty: &DartType) -> Option<(TypeExpr, bool)> {
        if let Some(scalar) = scalar_name(ty) {
            return Some((TypeExpr::named(scalar), true));
        }
        let DartType::Named { name, args, .. } = ty else {
            return None;
        };
        let scalars = |args: &[DartType]| args.iter().all(|arg| scalar_name(arg).is_some());
        if args.is_empty() && self.type_scope.contains(name) {
            return Some((TypeExpr::named(name.clone()), true));
        }
        let list_any = || {
            let mut te = TypeExpr::named("List");
            te.generic_params = vec![TypeExpr::named("any")];
            te
        };
        let map_any = || {
            let mut te = TypeExpr::named("Map");
            te.generic_params = vec![TypeExpr::named("string"), TypeExpr::named("any")];
            te
        };
        match (name.as_str(), args.as_slice()) {
            ("Function", []) => Some((TypeExpr::named(name.clone()), false)),
            ("List" | "Iterable" | "Set", []) => Some((list_any(), true)),
            ("Map", []) => Some((map_any(), true)),
            ("List", [_]) | ("Map", [_, _]) if scalars(args) => Some((self.lower_type(ty), true)),
            ("List" | "Iterable" | "Set", [_]) => Some((list_any(), true)),
            ("Map", [_, _]) => Some((map_any(), true)),
            _ => None,
        }
    }

    /// Whether `expr` is statically `Object?`/`dynamic?` (`Some(true)`) or
    /// `Object`/`dynamic` (`Some(false)`).
    pub(super) fn erased_source(&self, expr: &DartExpr) -> Option<bool> {
        match self.expression_type_hint(expr)? {
            DartType::Nullable(inner) if is_erased(&inner) => Some(true),
            source if is_erased(&source) => Some(false),
            _ => None,
        }
    }

    /// Type-arm target for promoting an erased `Object`/`Object?` local in `x is T && rhs`.
    /// Returns `(arm_type, src_nullable, optional_vtable_tag_members)`.
    pub(super) fn erased_and_promotion(
        &self,
        expr: &DartExpr,
        ty: &DartType,
    ) -> Option<(TypeExpr, bool, Option<Vec<String>>)> {
        let src_nullable = self.erased_source(expr)?;
        if let Some((tested, true)) = self.tested_type(ty) {
            return Some((tested, src_nullable, None));
        }
        let target = DartType::non_nullable(ty);
        let DartType::Named { name, args, .. } = target else {
            return None;
        };
        if let Some(project) = self.project {
            if let Some(root) = project.vtable_family(name)
                && let Some((_, root_cls)) = project.classes.get(&root)
                && root_cls.type_params.is_empty()
            {
                let members = project.nominal_runtime_members(target);
                return Some((TypeExpr::named(root), src_nullable, members));
            }
            if let Some((_, cls)) = project.classes.get(name)
                && !cls.is_abstract
                && args.len() == cls.type_params.len()
            {
                return Some((self.lower_type(target), src_nullable, None));
            }
        }
        if args.is_empty()
            && matches!(
                name.as_str(),
                "Uri" | "RegExp" | "DateTime" | "StringBuffer"
            )
        {
            return Some((self.lower_type(target), src_nullable, None));
        }
        None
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
        lower_branch: impl FnMut(&mut Self, &[DartStmt]) -> Expr,
    ) -> Option<Expr> {
        let branches = [then_branch, else_branch];
        self.lower_promoting(
            cond,
            branches,
            pos,
            super::imperative::assigns,
            lower_branch,
        )
    }

    /// `x is T ? a : b` / `x is! T ? a : b` over a local `x`, promoting `x`
    /// in the guarded branch as [`Self::lower_promoting_if`] does.
    pub(super) fn lower_promoting_ternary(
        &mut self,
        cond: &DartExpr,
        then_expr: &DartExpr,
        else_expr: &DartExpr,
        mut lower_branch: impl FnMut(&mut Self, &DartExpr) -> Expr,
    ) -> Option<Expr> {
        let pos = match cond {
            DartExpr::Is { pos, .. } => *pos,
            DartExpr::Binary { op, .. } if op == "!=" || op == "==" => Position::default(),
            _ => return None,
        };
        let assigns = |expr: &DartExpr, name: &str| {
            super::imperative::assigns(&[DartStmt::Expr(expr.clone(), Position::default())], name)
        };
        self.lower_promoting(cond, [then_expr, else_expr], pos, assigns, |this, expr| {
            lower_branch(this, expr)
        })
    }

    fn lower_promoting<B: ?Sized>(
        &mut self,
        cond: &DartExpr,
        [then_branch, else_branch]: [&B; 2],
        pos: Position,
        assigns: impl Fn(&B, &str) -> bool,
        mut lower_branch: impl FnMut(&mut Self, &B) -> Expr,
    ) -> Option<Expr> {
        if let Some(or_null) =
            self.lower_or_null_promotion(cond, then_branch, else_branch, pos, &assigns, &mut lower_branch)
        {
            return Some(or_null);
        }
        let (name, expr, ty, negated, promotion) = self.promotion_target(cond)?;
        let (guarded, unguarded) = if negated {
            (else_branch, then_branch)
        } else {
            (then_branch, else_branch)
        };
        if !matches!(promotion, Promotion::Family) && assigns(guarded, &name) {
            return None;
        }
        let promoted = self.with_promoted(&name, &ty, |this| lower_branch(this, guarded));
        let otherwise = lower_branch(self, unguarded);
        if matches!(promotion, Promotion::Family) {
            let test = self.lower_expr(cond);
            let (then, other) = if negated {
                (otherwise, promoted)
            } else {
                (promoted, otherwise)
            };
            return Some(crate::desugar::bool_match(test, then, other));
        }
        let shadow = Stmt::Let {
            name,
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
        Some(match promotion {
            Promotion::Scalar(test) => scalar_match(value, test, PROMOTED, promoted, otherwise),
            Promotion::Tagged(recovery) => recovery.build(value, PROMOTED, promoted, otherwise),
            Promotion::NonNull => non_null_match(value, PROMOTED, promoted, otherwise),
            Promotion::Family => return None,
        })
    }

    fn lower_or_null_promotion<B: ?Sized>(
        &mut self,
        cond: &DartExpr,
        then_branch: &B,
        else_branch: &B,
        pos: Position,
        assigns: &impl Fn(&B, &str) -> bool,
        lower_branch: &mut impl FnMut(&mut Self, &B) -> Expr,
    ) -> Option<Expr> {
        let DartExpr::Binary {
            op, left, right, ..
        } = cond
        else {
            return None;
        };
        if op != "||" {
            return None;
        }
        let (name_a, expr_a, true) = null_check_ident(left)? else {
            return None;
        };
        let Some(Some(DartType::Nullable(inner_a))) = self.bindings.get(name_a).cloned() else {
            return None;
        };
        if let Some((name_b, expr_b, true)) = null_check_ident(right) {
            if name_a == name_b || assigns(else_branch, name_a) || assigns(else_branch, name_b) {
                return None;
            }
            let Some(Some(DartType::Nullable(inner_b))) = self.bindings.get(name_b).cloned() else {
                return None;
            };
            let binder_a = "__dart#promotedA";
            let binder_b = "__dart#promotedB";
            let promoted_body = self.with_promoted(name_a, &inner_a, |this| {
                this.with_promoted(name_b, &inner_b, |this| lower_branch(this, else_branch))
            });
            let promoted = Expr::Block {
                statements: vec![
                    Stmt::Let {
                        name: name_a.to_owned(),
                        mutable: false,
                        ty: None,
                        value: Expr::Identifier(binder_a.to_owned()),
                        doc: None,
                        position: Some(pos),
                    },
                    Stmt::Let {
                        name: name_b.to_owned(),
                        mutable: false,
                        ty: None,
                        value: Expr::Identifier(binder_b.to_owned()),
                        doc: None,
                        position: Some(pos),
                    },
                ],
                value: Some(Box::new(promoted_body)),
                position: Some(pos),
            };
            let otherwise = lower_branch(self, then_branch);
            let val_a = self.lower_expr(expr_a);
            let val_b = self.lower_expr(expr_b);
            let check_b = non_null_match(val_b, binder_b, promoted, otherwise.clone());
            return Some(non_null_match(val_a, binder_a, check_b, otherwise));
        }
        if assigns(else_branch, name_a) {
            return None;
        }
        let binder_a = "__dart#promotedA";
        let rhs_cond = self.with_promoted(name_a, &inner_a, |this| this.lower_expr(right));
        let promoted_else = self.with_promoted(name_a, &inner_a, |this| {
            lower_branch(this, else_branch)
        });
        let otherwise = lower_branch(self, then_branch);
        let check_rhs = Expr::Block {
            statements: vec![Stmt::Let {
                name: name_a.to_owned(),
                mutable: false,
                ty: None,
                value: Expr::Identifier(binder_a.to_owned()),
                doc: None,
                position: Some(pos),
            }],
            value: Some(Box::new(crate::desugar::bool_match(
                rhs_cond,
                super::nullable::null_expr(),
                super::imperative::returned(Expr::Identifier(binder_a.to_owned())),
            ))),
            position: Some(pos),
        };
        let promoted = Expr::Block {
            statements: vec![Stmt::Let {
                name: name_a.to_owned(),
                mutable: false,
                ty: None,
                value: Expr::Identifier(binder_a.to_owned()),
                doc: None,
                position: Some(pos),
            }],
            value: Some(Box::new(promoted_else)),
            position: Some(pos),
        };
        let val_a = self.lower_expr(expr_a);
        let kept = non_null_match(val_a, binder_a, check_rhs, super::nullable::null_expr());
        Some(non_null_match(kept, binder_a, promoted, otherwise))
    }

    fn promotion_target<'a>(
        &self,
        cond: &'a DartExpr,
    ) -> Option<(String, &'a DartExpr, DartType, bool, Promotion)> {
        if let DartExpr::Binary { op, left, .. } = cond
            && op == "&&"
            && let DartExpr::Is {
                expr,
                ty,
                negated: false,
                ..
            } = left.as_ref()
            && let DartExpr::Ident(name) = expr.as_ref()
            && self.narrows_within_family(expr, ty)
        {
            return Some((name.clone(), expr, ty.clone(), false, Promotion::Family));
        }
        if let DartExpr::Is {
            expr, ty, negated, ..
        } = cond
        {
            let DartExpr::Ident(name) = expr.as_ref() else {
                return None;
            };
            let promotion = self.promotion(expr, ty)?;
            return Some((name.clone(), expr, ty.clone(), *negated, promotion));
        }
        let (name, expr, negated) = null_check_ident(cond)?;
        let Some(Some(DartType::Nullable(inner))) = self.bindings.get(name) else {
            return None;
        };
        Some((
            name.to_owned(),
            expr,
            (**inner).clone(),
            negated,
            Promotion::NonNull,
        ))
    }

    fn promotion(&self, expr: &DartExpr, ty: &DartType) -> Option<Promotion> {
        if let Some(test) = self.erased_scalar_test(expr, ty) {
            return test.promotes.then_some(Promotion::Scalar(test));
        }
        if let Some(recovery) = self.tagged_recovery(expr, ty) {
            return Some(Promotion::Tagged(recovery));
        }
        self.narrows_within_family(expr, ty)
            .then_some(Promotion::Family)
    }

    /// Run `lower` with the local `name` typed as `ty`.
    pub(super) fn with_promoted<T>(
        &mut self,
        name: &str,
        ty: &DartType,
        lower: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let previous = self.bindings.insert(name.to_owned(), Some(ty.clone()));
        let lowered = lower(self);
        drop(match previous {
            Some(previous) => self.bindings.insert(name.to_owned(), previous),
            None => self.bindings.remove(name),
        });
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
        ty: test.tested,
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

fn null_check_ident(cond: &DartExpr) -> Option<(&str, &DartExpr, bool)> {
    let DartExpr::Binary {
        left, op, right, ..
    } = cond
    else {
        return None;
    };
    let negated = match op.as_str() {
        "!=" => false,
        "==" => true,
        _ => return None,
    };
    match (left.as_ref(), right.as_ref()) {
        (DartExpr::Ident(name), DartExpr::Null) => Some((name.as_str(), left, negated)),
        (DartExpr::Null, DartExpr::Ident(name)) => Some((name.as_str(), right, negated)),
        _ => None,
    }
}

fn non_null_match(value: Expr, binder: &str, matched: Expr, otherwise: Expr) -> Expr {
    Expr::Match {
        value: Box::new(value),
        arms: vec![
            MatchArm {
                pattern: Pattern::Constructor {
                    name: "Success".to_owned(),
                    fields: vec![binder.to_owned()],
                    sub_patterns: Vec::new(),
                },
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

pub(super) fn scalar_name(ty: &DartType) -> Option<&'static str> {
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
