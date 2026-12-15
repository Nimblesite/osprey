//! The condition of an `if`, a ternary or a filter: the Boolean match every
//! flavor lowers it to ([FLAVOR-ML-IF], [GRAMMAR-IF-ELSE]).

use crate::check::Checker;
use crate::env::TypeEnv;
use crate::error::TypeError;
use crate::numeric::Numeric;
use crate::ty::{names, Type};
use crate::unify::unify;
use osprey_ast::{Expr, MatchArm, Pattern, Position};

/// A parameter whose use as a condition fixed its type to `bool`: its index,
/// its name and where the condition is.
pub(crate) type ConditionParameter = (usize, String, Position);

/// The source condition and its position when a match was lowered from a
/// conditional form. A written `match` on a plain value carries no position.
fn written_condition<'e>(value: &'e Expr, arms: &[MatchArm]) -> Option<(&'e Expr, Position)> {
    let literal = |arm: &MatchArm, wanted| matches!(&arm.pattern, Pattern::Literal(l) if **l == Expr::Bool(wanted));
    let [yes, no] = arms else { return None };
    if !literal(yes, true) || !literal(no, false) {
        return None;
    }
    match value {
        Expr::Block {
            statements,
            value: Some(condition),
            position: Some(position),
        } if statements.is_empty() => Some((condition, *position)),
        Expr::Binary {
            position: Some(position),
            ..
        } => Some((value, *position)),
        _ => None,
    }
}

/// How to turn a value of `ty` into a condition.
fn remedy(condition: &Expr, ty: &Type) -> String {
    let wrapper = [names::RESULT, names::OPTION]
        .into_iter()
        .find(|wrapper| ty.is_named(wrapper));
    if let Some(wrapper) = wrapper {
        return format!("Decode the `{wrapper}` with `match` first.");
    }
    match condition {
        Expr::Identifier(name) if Numeric::of_type(ty).is_some() => {
            format!("Compare it, for example `{name} != 0`.")
        }
        _ => "Write a comparison that gives `true` or `false`.".to_owned(),
    }
}

impl Checker {
    /// Hold a condition's type to `bool`, naming the condition where it is
    /// written ([TYPE-ERROR-LOCATED]), and answer the type its arms match. A
    /// refused condition reads as `bool`, so one mistake is one error.
    pub(super) fn condition_type(&mut self, value: &Expr, arms: &[MatchArm], ty: Type) -> Type {
        let Some((condition, position)) = written_condition(value, arms) else {
            return ty;
        };
        let known = self.ctx.apply(&ty);
        if matches!(known, Type::Var(_)) {
            self.record_condition_parameter(condition, &known, position);
        }
        if unify(&mut self.ctx, &ty, &Type::bool()).is_ok() {
            return ty;
        }
        let subject = match condition {
            Expr::Identifier(name) => format!("The condition `{name}`"),
            _ => "This condition".to_owned(),
        };
        let message = format!(
            "{subject} has type `{known}`, but it must be `bool`. {}",
            remedy(condition, &known)
        );
        self.errors.push(TypeError::at(message, position));
        Type::bool()
    }

    /// Remember that this condition fixes a parameter of the function being
    /// checked, so a call passing another type can say why it is refused.
    fn record_condition_parameter(&mut self, condition: &Expr, ty: &Type, position: Position) {
        let (Expr::Identifier(name), Some(function)) = (condition, self.current_fn.clone()) else {
            return;
        };
        let parameters = self.signature_parameters(&function);
        let Some(index) = parameters.iter().position(|p| self.ctx.apply(p) == *ty) else {
            return;
        };
        self.condition_params
            .entry(function)
            .or_default()
            .push((index, name.clone(), position));
    }

    /// Refuse a call's arguments that reach a parameter only a condition made
    /// `bool`. Each one refused reads as `bool` from here on.
    pub(crate) fn refuse_condition_arguments(
        &mut self,
        name: &str,
        function: &Type,
        arguments: &mut [Type],
        env: &TypeEnv,
    ) {
        let Some(conditions) = self.condition_params.get(name).cloned() else {
            return;
        };
        let Type::Fun { params, .. } = self.ctx.expose(function) else {
            return;
        };
        if env.is_builtin(name) || params.len() != arguments.len() {
            return;
        }
        for (index, parameter, at) in conditions {
            let (Some(param), Some(argument)) = (params.get(index), arguments.get_mut(index))
            else {
                continue;
            };
            let passed = self.ctx.apply(argument);
            if !self.ctx.expose(param).is_named(names::BOOL)
                || unify(&mut self.ctx, &passed, &Type::bool()).is_ok()
            {
                continue;
            }
            let message = format!(
                "This call passes `{passed}` for `{parameter}`, but `{name}` uses `{parameter}` as a condition on line {}, so it must be `bool`. Pass a `bool`, or compare `{parameter}` in that condition.",
                at.line
            );
            self.errors
                .push(TypeError::new(message).with_pos(self.expr_position));
            *argument = Type::bool();
        }
    }
}
