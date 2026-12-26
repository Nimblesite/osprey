//! Named arguments run in the order the call writes them
//! ([FLAVOR-DART-IMPERATIVE]). Osprey puts them in the order of the parameters
//! before it runs them, so a call that writes them in another order binds what
//! they answer first.
use super::ast::{DartArg, DartExpr, DartType};
use super::lower::Lowerer;
use super::operand_order::operands_mut;
use osprey_ast::Stmt;

/// The parameters of a function: the name and the type of each.
type Parameters<'s> = Vec<(&'s str, Option<&'s DartType>)>;

/// Where an argument goes: its parameter's place, when that is known.
struct Placed {
    named: bool,
    place: Option<usize>,
    ty: Option<DartType>,
}

impl Placed {
    /// Whether Osprey may run this after `later`, which the call writes after it.
    fn may_run_after(&self, later: &Self) -> bool {
        match (self.place, later.place) {
            (Some(here), Some(there)) => here > there,
            _ => self.named,
        }
    }
}

impl Lowerer<'_> {
    /// The call `expr` over what its arguments answered, when Osprey would run
    /// them in another order than they are written in, and that shows.
    pub(super) fn arguments_in_turn(
        &mut self,
        expr: &DartExpr,
        ran: &mut Vec<Stmt>,
    ) -> Option<DartExpr> {
        let DartExpr::Call { callee, args, .. } = expr else {
            return None;
        };
        let named = args.iter().any(|arg| arg.name.is_some());
        (named && args.len() > 1).then_some(())?;
        let kinds: Vec<_> = args
            .iter()
            .map(|arg| {
                (
                    self.changes_shared(&arg.value),
                    self.reads_shared(&arg.value),
                )
            })
            .collect();
        kinds.iter().any(|(changes, _)| *changes).then_some(())?;
        let placed = self.placed(expr, callee, args)?;
        let last = (1..args.len()).rev().find(|at| {
            let (Some(later), Some((changes, reads))) = (placed.get(*at), kinds.get(*at)) else {
                return false;
            };
            let earlier = placed.iter().zip(&kinds).take(*at);
            earlier.into_iter().any(|(before, (changed, read))| {
                let shows = (*changed && (*changes || *reads)) || (*read && *changes);
                shows && before.may_run_after(later)
            })
        })?;
        let assigned = self.assigned_locals(expr);
        let mut ordered = expr.clone();
        let mut operands = operands_mut(&mut ordered);
        let receiver = operands.len().saturating_sub(args.len());
        for (at, operand) in operands.iter_mut().enumerate().take(receiver + last + 1) {
            if self.tells(operand, &assigned) {
                let own = at.checked_sub(receiver).and_then(|at| placed.get(at));
                let ty = own.and_then(|own| own.ty.clone());
                **operand = self.kept_in_turn(operand, ty, ran);
            }
        }
        Some(ordered)
    }

    /// Where each of `args` goes, or `None` for a constructor that only sets
    /// fields: its arguments run as they are written.
    fn placed(&self, call: &DartExpr, callee: &DartExpr, args: &[DartArg]) -> Option<Vec<Placed>> {
        let made = self.constructor_type(call);
        if let Some(DartType::Named { name, .. }) = &made
            && matches!(callee, DartExpr::Ident(_))
            && !self.building_runs_code(name)
        {
            return None;
        }
        let known = self.parameters_of(callee, made.as_ref());
        let mut positional = 0..;
        let place = |arg: &DartArg| {
            let place = match &arg.name {
                Some(label) => {
                    let mut params = known.iter();
                    params.position(|(name, _)| name == label)
                }
                None => positional.next(),
            };
            let ty = place.and_then(|at| known.get(at)?.1);
            Placed {
                named: arg.name.is_some(),
                place,
                ty: ty.filter(|ty| self.is_concrete(ty)).cloned(),
            }
        };
        Some(args.iter().map(place).collect())
    }

    /// The parameters of the function `callee` names, as far as is known.
    fn parameters_of(&self, callee: &DartExpr, made: Option<&DartType>) -> Parameters<'_> {
        let own = |separator| {
            let class = self.class_scope.map(|class| class.name.as_str());
            move |name: &str| class.map(|class| format!("{class}{separator}{name}"))
        };
        let keys = match callee {
            DartExpr::Ident(name) if made.is_some() => vec![Some(format!("{name}_new"))],
            DartExpr::Ident(name) if self.is_local(name) => Vec::new(),
            DartExpr::Ident(name) => vec![own('#')(name), own('_')(name), Some(name.clone())],
            DartExpr::Field { target, field } => {
                match (target.as_ref(), self.expression_type_hint(target)) {
                    (_, Some(ty)) => match ty.non_nullable() {
                        DartType::Named { name, .. } => vec![Some(format!("{name}#{field}"))],
                        _ => Vec::new(),
                    },
                    (DartExpr::Ident(owner), None) => vec![Some(format!("{owner}_{field}"))],
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        };
        let signatures = self.project.map(|project| &project.static_sigs);
        let found = keys
            .into_iter()
            .flatten()
            .find_map(|key| signatures?.get(&key));
        let params = found.into_iter().flat_map(|found| &found.params);
        params
            .map(|(name, _, _, ty)| (name.as_str(), ty.as_ref()))
            .collect()
    }

    /// Whether `ty` names only types of the program and of Dart's core, so it
    /// means the same where the call stands.
    pub(super) fn is_concrete(&self, ty: &DartType) -> bool {
        let is_known = |name: &str| {
            super::core_refusals::is_known_class(name)
                || matches!(name, "int" | "double" | "num" | "bool" | "String")
                || self
                    .project
                    .is_some_and(|project| project.classes.contains_key(name))
        };
        match ty {
            DartType::Named { name, args, .. } => {
                is_known(name) && args.iter().all(|arg| self.is_concrete(arg))
            }
            DartType::Nullable(inner) => self.is_concrete(inner),
            DartType::Function { .. } => false,
        }
    }
}
