//! What a handler arm still needs when a spawned fiber performs its operation.
//!
//! A value operation crosses `spawn`, so its arm can run on a fiber that the
//! `handle` was not entered on. A control operation that leaves such an arm has
//! no handler to reach: the one it names belongs to another fiber
//! ([ERR-FIBER]). [`Summary::spawned`] holds the requests a row makes from a
//! fiber or a C callback; a `handle` that answers one hands its arm's own
//! requests on as spawned ones and records the crossing.
use super::{
    summary::instantiates, Analyzer, HandlerArm, Requirement, Scope, SharedSet, Summary, TypeError,
    Value,
};
use crate::multiplicity::OperationAxis;

/// The arm that answers `operation`, and where it is written.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct ArmSite {
    position: Option<(u32, u32)>,
    pub(super) operation: Requirement,
}

/// An arm that needs something from outside its `handle`. Its row is the
/// `deferred` work of a value, so a call site resolves the callbacks in it as it
/// does those of the use it lies over.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct ArmNeeds {
    pub(super) site: ArmSite,
    pub(super) row: Value,
}

/// An arm that ran on another fiber, and what it needed there. `None` is a
/// function whose effects are not known.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct ArmOnFiber {
    pub(super) site: ArmSite,
    pub(super) need: Option<Requirement>,
}

impl ArmNeeds {
    /// `None` when the arm needs nothing, so it may run on any fiber.
    fn new(site: ArmSite, row: &Summary) -> Option<Self> {
        let known = !row.unresolved_dynamic_call && row.parameter_uses.is_empty();
        (!known || !row.required.is_empty()).then(|| Self {
            site,
            row: Value {
                deferred: row.clone().without_nested_arms(),
                ..Value::default()
            },
        })
    }
}

impl ArmSite {
    fn answers(&self, request: &Requirement) -> bool {
        request.masked == 0
            && request.effect == self.operation.effect
            && request.operation == self.operation.operation
            && instantiates(&request.arguments, &self.operation.arguments)
    }
}

impl Summary {
    /// This row as a new fiber or a C callback runs it. `arm` is the arm whose
    /// row it is, when a fiber reached it through an operation.
    pub(super) fn on_fiber(mut self, arm: Option<&ArmSite>) -> Self {
        self.spawned.merge(self.required.clone());
        if let Some(site) = arm {
            self.cross(site);
        }
        self.under(&Scope::Fiber(arm.cloned().map(Box::new)))
    }

    /// This row of a callback in `slot` of the builtin `name`: C calls some of
    /// them from a thread of its own.
    pub(super) fn called_from(self, name: &str, slot: usize) -> Self {
        if crate::builtins::is_c_callback_slot(name, slot) {
            self.on_fiber(None)
        } else {
            self
        }
    }

    fn cross(&mut self, site: &ArmSite) {
        let unseen = self.unresolved_dynamic_call.then_some(None);
        let crossed: Vec<_> = self
            .required
            .iter()
            .cloned()
            .map(Some)
            .chain(unseen)
            .map(|need| ArmOnFiber {
                site: site.clone(),
                need,
            })
            .collect();
        self.arms_on_fibers.extend(crossed);
    }

    /// This row with no arm inside an arm: a handler whose arm calls the function
    /// that holds it would otherwise grow a row on every pass. The call it drops
    /// counts as one Osprey cannot see into.
    fn without_nested_arms(mut self) -> Self {
        let before = self.parameter_uses.len();
        self.parameter_uses
            .retain(|use_| !use_.scopes.iter().any(|s| matches!(s, Scope::Arms(_))));
        self.unresolved_dynamic_call |= self.parameter_uses.len() != before;
        self
    }

    /// Pass this row out through a `handle` whose `arms` need something: each
    /// arm that a spawned request reaches runs on that fiber.
    pub(super) fn reaching(mut self, arms: &[ArmNeeds]) -> Self {
        for ArmNeeds { site, row } in arms {
            if self.spawned.iter().any(|request| site.answers(request)) {
                self.union(row.deferred.clone().on_fiber(Some(site)));
            }
        }
        self.under_arms(arms.to_vec())
    }

    /// Record `arms` over every symbolic callback use, for a later call site.
    fn under_arms(self, arms: Vec<ArmNeeds>) -> Self {
        if arms.is_empty() {
            return self;
        }
        self.under(&Scope::Arms(arms))
    }
}

impl Analyzer<'_> {
    /// The row of a `handle` with the rows of its `arms` over `body`, before the
    /// handler discharges anything: an arm that a fiber reaches directly keeps
    /// its symbolic callbacks, so a call site can still resolve them.
    pub(super) fn arms_over(
        body: Summary,
        effect: &str,
        arguments: &[String],
        arms: &[(&HandlerArm, Summary)],
    ) -> (Summary, Summary) {
        let mut outside = Summary::default();
        let mut needs = Vec::new();
        for (arm, row) in arms {
            let site = ArmSite {
                operation: Requirement::new(effect, &arm.operation, arguments.to_vec()),
                position: arm.position.map(|at| (at.line, at.column)),
            };
            let reached = body.spawned.iter().any(|request| site.answers(request));
            outside.union(if reached {
                row.clone().on_fiber(Some(&site))
            } else {
                row.clone()
            });
            needs.extend(ArmNeeds::new(site, row));
        }
        (body.under_arms(needs), outside)
    }
}

/// A control operation that leaves an arm on another fiber, or a call there
/// that Osprey cannot see into ([ERR-FIBER]).
pub(super) fn arm_errors(crossed: &SharedSet<ArmOnFiber>, axis: &OperationAxis) -> Vec<TypeError> {
    crossed
        .iter()
        .filter(|arm| {
            let need = arm.need.as_ref();
            need.is_none_or(|need| axis.is_control(&need.effect, &need.operation))
        })
        .map(ArmOnFiber::to_type_error)
        .collect()
}

impl ArmOnFiber {
    fn to_type_error(&self) -> TypeError {
        let Requirement {
            effect, operation, ..
        } = &self.site.operation;
        let message = self.need.as_ref().map_or_else(
            || format!("The handler arm `{effect}.{operation}` calls a function whose effects Osprey cannot see, and a spawned fiber performs `{effect}.{operation}`, so a control operation could cross between fibers. Call a named function in the arm, or perform `{effect}.{operation}` outside the fiber."),
            |need| format!("The handler arm `{effect}.{operation}` performs `{}.{}`, a control operation, but a spawned fiber performs `{effect}.{operation}`, and no handler crosses into that fiber. Handle `{}` inside the arm, or perform `{effect}.{operation}` outside the fiber.", need.effect, need.operation, need.effect),
        );
        let position = self
            .site
            .position
            .map(|(line, column)| super::Position { line, column });
        TypeError::new(message).with_pos(position)
    }
}
