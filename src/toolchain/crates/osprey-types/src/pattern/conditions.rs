//! The condition of an `if`, a ternary or a filter: the Boolean match every
//! flavor lowers it to ([FLAVOR-ML-IF], [GRAMMAR-IF-ELSE]).

use crate::check::Checker;
use crate::env::{instantiate, TypeEnv};
use crate::error::TypeError;
use crate::numeric::Numeric;
use crate::ty::{names, Type};
use crate::unify::unify;
use osprey_ast::{Expr, MatchArm, NamedArgument, Pattern, Position};

/// What holds a parameter to `bool`.
#[derive(Clone, Copy)]
enum Held {
    /// The condition of an `if`, a ternary or a filter.
    Condition,
    /// A written `match` with a `true` or `false` pattern.
    Match,
}

impl Held {
    /// What the function does with `subject`, and where.
    fn phrase(self, subject: &str, line: u32) -> String {
        match self {
            Held::Condition => format!("uses {subject} as a condition on line {line}"),
            Held::Match => {
                format!("matches {subject} against `true` or `false` at or after line {line}")
            }
        }
    }

    /// The place a comparison would go.
    fn place(self) -> &'static str {
        match self {
            Held::Condition => "condition",
            Held::Match => "`match`",
        }
    }
}

/// Where a parameter is held to `bool`, and by what. A written `match` has no
/// position of its own, so its line is that of the code around it.
#[derive(Clone, Copy)]
struct Site {
    at: Position,
    held: Held,
}

/// How a parameter reaches a condition that is not in its own function.
#[derive(Clone)]
struct Passed {
    /// The function it is handed to.
    to: String,
    /// The function whose condition it reaches in the end.
    holder: String,
}

impl Passed {
    /// Where the parameter goes: to the holder, or on to it through `to`.
    fn route(&self) -> String {
        let Passed { to, holder } = self;
        if to == holder {
            format!("to `{to}`")
        } else {
            format!("on to `{holder}` (through `{to}`)")
        }
    }
}

/// A parameter whose use as a condition fixed its type to `bool`.
#[derive(Clone)]
pub(crate) struct ConditionParameter {
    /// Its index among the function's parameters.
    index: usize,
    /// Its name.
    name: String,
    /// Where it is held to `bool`.
    site: Site,
    /// How it gets there, when the condition is in another function.
    through: Option<Passed>,
}

impl ConditionParameter {
    /// Why `function` holds this parameter to `bool`.
    fn reason(&self, function: &str) -> String {
        let (name, Site { at, held }) = (&self.name, self.site);
        match &self.through {
            Some(passed) => format!("`{function}` passes `{name}` {}, which {}, so it must be `bool`. Pass a `bool`, or give `{}` a comparison of `{name}`.", passed.route(), held.phrase("it", at.line), passed.to),
            None => format!("`{function}` {}, so it must be `bool`. Pass a `bool`, or compare `{name}` in that {}.", held.phrase(&format!("`{name}`"), at.line), held.place()),
        }
    }

    /// How a parameter handed to `function` for this one reaches the condition.
    fn passed_to(&self, function: &str) -> Passed {
        let holder = self.through.as_ref().map_or(function, |far| &far.holder);
        Passed {
            to: function.to_owned(),
            holder: holder.to_owned(),
        }
    }

    /// The argument a call gives this parameter, by position or by name.
    fn argument<'e>(&self, arguments: &'e [Expr], named: &'e [NamedArgument]) -> Option<&'e Expr> {
        let by_name = || named.iter().find(|argument| argument.name == self.name);
        arguments
            .get(self.index)
            .or_else(|| by_name().map(|argument| &argument.value))
    }
}

/// Whether a written `match` tests its value against `true` or `false`.
fn tests_bool(arms: &[MatchArm]) -> bool {
    arms.iter()
        .any(|arm| matches!(&arm.pattern, Pattern::Literal(l) if matches!(**l, Expr::Bool(_))))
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
            self.record_matched_parameter(value, arms, &ty);
            return ty;
        };
        let known = self.ctx.apply(&ty);
        let site = Site {
            at: position,
            held: Held::Condition,
        };
        self.record_condition_parameter(condition, &known, site);
        if unify(&mut self.ctx, &ty, &Type::bool()).is_ok() {
            return ty;
        }
        let subject = match condition {
            Expr::Identifier(name) => format!("The condition `{name}`"),
            _ => "This condition".to_owned(),
        };
        let shown = self.ctx.displayed(&known);
        let message = format!(
            "{subject} has type `{shown}`, but it must be `bool`. {}",
            remedy(condition, &known)
        );
        self.errors.push(TypeError::at(message, position));
        Type::bool()
    }

    /// Remember that a written `match` on a parameter of the function being
    /// checked tests it against `true` or `false`: its patterns fix the
    /// parameter as a condition would.
    fn record_matched_parameter(&mut self, value: &Expr, arms: &[MatchArm], ty: &Type) {
        let (true, Some(at)) = (tests_bool(arms), self.expr_position) else {
            return;
        };
        let known = self.ctx.apply(ty);
        let held = Held::Match;
        self.record_condition_parameter(value, &known, Site { at, held });
    }

    /// Remember that this condition fixes a parameter of the function being
    /// checked, so a call passing another type can say why it is refused.
    fn record_condition_parameter(&mut self, condition: &Expr, ty: &Type, site: Site) {
        if let (Expr::Identifier(name), Type::Var(_)) = (condition, ty) {
            self.record_fixed_parameter(name, ty, site, None);
        }
    }

    /// Remember that the parameter `written` names in the function being
    /// checked, its type still `ty`, is about to be fixed to `bool` at `site`,
    /// here or in the function `through` leads to.
    fn record_fixed_parameter(
        &mut self,
        written: &str,
        ty: &Type,
        site: Site,
        through: Option<Passed>,
    ) {
        let Some(function) = self.current_fn.clone() else {
            return;
        };
        let Some(index) = self.open_parameter(&function, written, ty) else {
            return;
        };
        let names = self.fn_params.get(&function);
        let Some(name) = names.and_then(|names| names.get(index)).cloned() else {
            return;
        };
        let fixed = ConditionParameter {
            index,
            name,
            site,
            through,
        };
        let known = self.condition_params.entry(function).or_default();
        known.push(fixed);
    }

    /// The parameter of `function` whose type is still `ty`: the one `written`
    /// names, else, where `written` is a local that stands for one, the first.
    fn open_parameter(&self, function: &str, written: &str, ty: &Type) -> Option<usize> {
        let parameters = self.signature_parameters(function);
        let open = |index: &usize| {
            let parameter = parameters.get(*index);
            parameter.is_some_and(|parameter| self.ctx.apply(parameter) == *ty)
        };
        let names = self.fn_params.get(function);
        let own = names.and_then(|names| names.iter().position(|name| name == written));
        own.filter(open)
            .or_else(|| (0..parameters.len()).find(open))
    }

    /// The parameters of `name` that conditions fixed; none for a built-in.
    fn conditions_of(&self, name: &str, env: &TypeEnv) -> Vec<ConditionParameter> {
        if env.is_builtin(name) {
            return Vec::new();
        }
        self.condition_params.get(name).cloned().unwrap_or_default()
    }

    /// Before a call's arguments are typed: an unannotated parameter of the
    /// function being checked, passed by position or by name where `name`
    /// wants a condition, is fixed by that condition too, so its own callers
    /// hear the whole path.
    pub(crate) fn note_passed_conditions(
        &mut self,
        name: &str,
        arguments: &[Expr],
        named: &[NamedArgument],
        env: &TypeEnv,
    ) {
        for condition in self.conditions_of(name, env) {
            let Some(Expr::Identifier(argument)) = condition.argument(arguments, named) else {
                continue;
            };
            let Some(scheme) = env.get(argument).cloned() else {
                continue;
            };
            let passed = instantiate(&mut self.ctx, &scheme);
            let open = self.ctx.apply(&passed);
            if matches!(open, Type::Var(_)) {
                let through = Some(condition.passed_to(name));
                self.record_fixed_parameter(argument, &open, condition.site, through);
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
        let conditions = self.conditions_of(name, env);
        if conditions.is_empty() {
            return;
        }
        match self.ctx.expose(function) {
            Type::Fun { params, .. } if params.len() == arguments.len() => {
                self.refuse_each(name, &conditions, &params, arguments);
            }
            _ => {}
        }
    }

    /// Hold each argument to the parameter a condition of `name` fixed.
    fn refuse_each(
        &mut self,
        name: &str,
        conditions: &[ConditionParameter],
        params: &[Type],
        arguments: &mut [Type],
    ) {
        for condition in conditions {
            let slot = params.get(condition.index);
            let Some((param, argument)) = slot.zip(arguments.get_mut(condition.index)) else {
                continue;
            };
            if !self.fits_condition(param, argument) {
                self.refuse_argument(name, condition, argument);
            }
        }
    }

    /// Whether `argument` may fill `param`: nothing holds the parameter to
    /// `bool` after all, or the argument is one.
    fn fits_condition(&mut self, param: &Type, argument: &Type) -> bool {
        let passed = self.ctx.apply(argument);
        !self.ctx.expose(param).is_named(names::BOOL)
            || unify(&mut self.ctx, &passed, &Type::bool()).is_ok()
    }

    /// Report `argument` as refused by `condition` of `name`. A literal reads
    /// as the type it would have; the argument reads as `bool` from here on.
    fn refuse_argument(&mut self, name: &str, condition: &ConditionParameter, argument: &mut Type) {
        let message = format!(
            "This call passes `{}` for `{}`, but {}",
            self.ctx.displayed(argument),
            condition.name,
            condition.reason(name)
        );
        self.errors
            .push(TypeError::new(message).with_pos(self.expr_position));
        *argument = Type::bool();
    }
}
