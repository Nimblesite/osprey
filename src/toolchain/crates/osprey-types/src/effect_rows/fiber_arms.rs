//! What a handler arm still needs when a spawned fiber or a `finally` performs
//! its operation.
//!
//! A value operation crosses `spawn`, so its arm can run on a fiber that the
//! `handle` was not entered on. A control operation that leaves such an arm has
//! no handler to reach: the one it names belongs to another fiber
//! ([ERR-FIBER]). One that leaves an arm inside a `finally` would stop the
//! cleanup early ([EFFECTS-FINALLY-TOTAL]). [`Summary::asked_at`] holds the
//! requests a row makes from such a place; a `handle` that answers one hands its
//! arm's own requests on as made there and records the crossing.
use super::{
    summary::instantiates, Analyzer, HandlerArm, Requirement, Requirements, Scope, SharedSet,
    Summary, TypeError, Value,
};
use crate::multiplicity::OperationAxis;

/// Where no control operation of an arm may leave it.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) enum Place {
    /// A fiber of its own, or a C callback.
    Fiber,
    /// A `finally` clause.
    Cleanup,
}

const PLACES: [Place; 2] = [Place::Fiber, Place::Cleanup];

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

/// An arm that ran in such a place, and what it needed there. `None` is a
/// function whose effects are not known.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub(super) struct CrossedArm {
    place: Place,
    pub(super) site: ArmSite,
    pub(super) need: Option<Requirement>,
}

impl ArmNeeds {
    /// `None` when the arm needs nothing, so it may run anywhere.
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

    /// The places from which `row` asks for this arm.
    fn reached_from(&self, row: &Summary) -> Vec<Place> {
        PLACES
            .into_iter()
            .filter(|place| row.asked_at(*place).iter().any(|ask| self.answers(ask)))
            .collect()
    }
}

impl Summary {
    fn asked_at(&self, place: Place) -> &Requirements {
        match place {
            Place::Fiber => &self.spawned,
            Place::Cleanup => &self.cleaned,
        }
    }

    /// This row as `place` runs it. `arm` is the arm whose row it is, when it was
    /// reached from there through an operation.
    pub(super) fn at(mut self, place: Place, arm: Option<&ArmSite>) -> Self {
        let asked = match place {
            Place::Fiber => &mut self.spawned,
            Place::Cleanup => &mut self.cleaned,
        };
        asked.merge(self.required.clone());
        if let Some(site) = arm {
            self.cross(place, site);
        }
        self.under(&Scope::Crossed(place, arm.cloned().map(Box::new)))
    }

    /// This row of a callback in `slot` of the builtin `name`: C calls some of
    /// them from a thread of its own.
    pub(super) fn called_from(self, name: &str, slot: usize) -> Self {
        if crate::builtins::is_c_callback_slot(name, slot) {
            self.at(Place::Fiber, None)
        } else {
            self
        }
    }

    fn cross(&mut self, place: Place, site: &ArmSite) {
        let unseen = self.unresolved_dynamic_call.then_some(None);
        let crossed: Vec<_> = self
            .required
            .iter()
            .cloned()
            .map(Some)
            .chain(unseen)
            .map(|need| CrossedArm {
                place,
                site: site.clone(),
                need,
            })
            .collect();
        self.crossed_arms.extend(crossed);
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
    /// arm that a request from a [`Place`] reaches runs there.
    pub(super) fn reaching(mut self, arms: &[ArmNeeds]) -> Self {
        for ArmNeeds { site, row } in arms {
            for place in site.reached_from(&self) {
                self.union(row.deferred.clone().at(place, Some(site)));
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
    /// handler discharges anything: an arm reached from a [`Place`] directly keeps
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
            outside.union(row.clone());
            for place in site.reached_from(&body) {
                outside.union(row.clone().at(place, Some(&site)));
            }
            needs.extend(ArmNeeds::new(site, row));
        }
        (body.under_arms(needs), outside)
    }
}

/// A control operation that leaves an arm on another fiber or in a `finally`, or
/// a call there that Osprey cannot see into ([ERR-FIBER], [EFFECTS-FINALLY-TOTAL]).
pub(super) fn arm_errors(crossed: &SharedSet<CrossedArm>, axis: &OperationAxis) -> Vec<TypeError> {
    crossed
        .iter()
        .filter(|arm| {
            let need = arm.need.as_ref();
            need.is_none_or(|need| axis.is_control(&need.effect, &need.operation))
        })
        .map(CrossedArm::to_type_error)
        .collect()
}

impl Place {
    /// Who asks from here, what a control operation would do, and where to ask
    /// instead.
    const fn phrases(self) -> [&'static str; 4] {
        match self {
            Place::Fiber => [
                "a spawned fiber",
                "and no handler crosses into that fiber",
                "could cross between fibers",
                "the fiber",
            ],
            Place::Cleanup => [
                "a `finally` clause",
                "so cleanup could stop early or suspend",
                "could stop the cleanup early",
                "the `finally`",
            ],
        }
    }
}

fn request_name(request: &Requirement) -> String {
    format!("{}.{}", request.effect, request.operation)
}

impl CrossedArm {
    fn refusal(&self) -> String {
        let [who, harm, risk, there] = self.place.phrases();
        let asked = request_name(&self.site.operation);
        self.need.as_ref().map_or_else(
            || format!("The handler arm `{asked}` calls a function whose effects Osprey cannot see, and {who} performs `{asked}`, so a control operation {risk}. Call a named function in the arm, or perform `{asked}` outside {there}."),
            |need| format!("The handler arm `{asked}` performs `{}`, a control operation, but {who} performs `{asked}`, {harm}. Handle `{}` inside the arm, or perform `{asked}` outside {there}.", request_name(need), need.effect),
        )
    }

    fn to_type_error(&self) -> TypeError {
        let position = self
            .site
            .position
            .map(|(line, column)| super::Position { line, column });
        TypeError::new(self.refusal()).with_pos(position)
    }
}
