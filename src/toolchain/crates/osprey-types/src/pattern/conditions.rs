//! The condition of an `if`, a ternary or a filter: the Boolean match every
//! flavor lowers it to ([FLAVOR-ML-IF], [GRAMMAR-IF-ELSE]).

use crate::check::Checker;
use crate::env::{instantiate, TypeEnv};
use crate::error::TypeError;
use crate::numeric::Numeric;
use crate::ty::{names, Type};
use crate::unify::unify;
use osprey_ast::{Expr, MatchArm, Pattern, Position};

/// A parameter whose use as a condition fixed its type to `bool`.
#[derive(Clone)]
pub(crate) struct ConditionParameter {
    /// Its index among the function's parameters.
    index: usize,
    /// Its name.
    name: String,
    /// Where the condition is.
    at: Position,
    /// The function it is passed on to, when the condition is not here.
    through: Option<String>,
}

impl ConditionParameter {
    /// Why `function` holds this parameter to `bool`.
    fn reason(&self, function: &str) -> String {
        let (name, line) = (&self.name, self.at.line);
        match &self.through {
            Some(callee) => format!("`{function}` passes `{name}` to `{callee}`, which uses it as a condition on line {line}, so it must be `bool`. Pass a `bool`, or give `{callee}` a comparison of `{name}`."),
            None => format!("`{function}` uses `{name}` as a condition on line {line}, so it must be `bool`. Pass a `bool`, or compare `{name}` in that condition."),
        }
    }
}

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
        if let Expr::Identifier(_) = condition {
            self.record_fixed_parameter(ty, position, None);
        }
    }

    /// Remember that the parameter of the function being checked whose type
    /// is still `ty` is about to be fixed to `bool` by the condition at `at`,
    /// here or in the function `through` that it is passed on to.
    fn record_fixed_parameter(&mut self, ty: &Type, at: Position, through: Option<&str>) {
        let Some(function) = self.current_fn.clone() else {
            return;
        };
        let parameters = self.signature_parameters(&function);
        let Some(index) = parameters.iter().position(|p| self.ctx.apply(p) == *ty) else {
            return;
        };
        let Some(name) = self.fn_params.get(&function).and_then(|names| names.get(index)) else {
            return;
        };
        let fixed = ConditionParameter {
            index,
            name: name.clone(),
            at,
            through: through.map(str::to_owned),
        };
        self.condition_params.entry(function).or_default().push(fixed);
    }

    /// Before a call's arguments are typed: an unannotated parameter of the
    /// function being checked, passed where `name` wants a condition, is fixed
    /// by that condition too, so its own callers hear the whole path.
    pub(crate) fn note_passed_conditions(&mut self, name: &str, arguments: &[Expr], env: &TypeEnv) {
        let Some(conditions) = self.condition_params.get(name).cloned() else {
            return;
        };
        if env.is_builtin(name) {
            return;
        }
        for condition in conditions {
            let passed = match arguments.get(condition.index) {
                Some(Expr::Identifier(argument)) => env.get(argument).cloned(),
                _ => None,
            };
            let Some(passed) = passed.map(|scheme| instantiate(&mut self.ctx, &scheme)) else {
                continue;
            };
            let open = self.ctx.apply(&passed);
            if matches!(open, Type::Var(_)) {
                self.record_fixed_parameter(&open, condition.at, Some(name));
            }
        }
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
        for condition in conditions {
            let (Some(param), Some(argument)) =
                (params.get(condition.index), arguments.get_mut(condition.index))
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
                "This call passes `{passed}` for `{}`, but {}",
                condition.name,
                condition.reason(name)
            );
            self.errors
                .push(TypeError::new(message).with_pos(self.expr_position));
            *argument = Type::bool();
        }
    }
}
