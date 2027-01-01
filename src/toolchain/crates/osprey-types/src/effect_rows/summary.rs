//! Effect row summary.
use super::{
    map_parameter_use_values_if, widen_value_budget, CallArguments, HashSet, ParameterUse,
    Projection, Requirement, Scope, Summary, MASK_LIMIT, MAX_PROVENANCE_DEPTH,
    MAX_PROVENANCE_NODES,
};
use std::collections::{BTreeMap, BTreeSet};

impl Requirement {
    /// A requirement keyed by effect identity: the base name plus the
    /// resolved arguments, so the written spelling `Stash<int>` and `Stash`
    /// name one effect. Implements [EFFECTS-GENERIC-INSTANTIATION].
    pub(super) fn new(effect: &str, operation: &str, arguments: Vec<String>) -> Self {
        Self {
            effect: osprey_ast::effect_name::base(effect).to_owned(),
            operation: operation.to_owned(),
            arguments,
            masked: 0,
        }
    }

    /// The same request with no mask over it — the identity a handler answers.
    pub(super) fn unmasked(&self) -> Self {
        Self {
            masked: 0,
            ..self.clone()
        }
    }

    /// Pass `handlers` answering activations: discharged once they outnumber
    /// the masks over it. A saturated request is never discharged.
    fn passed(self, handlers: u32) -> Option<Self> {
        if self.masked >= MASK_LIMIT {
            return Some(self);
        }
        self.masked
            .checked_sub(handlers)
            .map(|masked| Self { masked, ..self })
    }
}

impl ParameterUse {
    /// Record one more enclosing layer, merging adjacent handlers. A sealed
    /// [`Scope::FieldRow`] blocks outer handlers, masks, and outer field rows.
    pub(super) fn under(&mut self, scope: Scope) {
        if self.is_field_row_check() {
            return;
        }
        // Entering the same fiber or `handle` again, as a recursive function does,
        // adds nothing.
        if matches!(scope, Scope::Crossed(..) | Scope::Arms(_)) && self.scopes.contains(&scope) {
            return;
        }
        match (self.scopes.last_mut(), scope) {
            (Some(Scope::Handled(inner)), Scope::Handled(outer)) => {
                for (requirement, count) in outer {
                    let slot = inner.entry(requirement).or_default();
                    *slot = slot.saturating_add(count).min(MASK_LIMIT);
                }
            }
            (_, scope) => self.scopes.push(scope),
        }
    }
}

/// Whether `open` is `resolved` with some arguments left to inference: the same
/// arity, each argument equal or an inference variable.
pub(super) fn instantiates(open: &[String], resolved: &[String]) -> bool {
    open.len() == resolved.len()
        && open
            .iter()
            .zip(resolved)
            .all(|(request, answer)| request == answer || is_inference_variable(request))
}

/// An inference variable renders as `t` plus digits (`Type::Var`).
fn is_inference_variable(argument: &str) -> bool {
    argument
        .strip_prefix('t')
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
}

fn has_inference_variable(arguments: &[String]) -> bool {
    arguments
        .iter()
        .any(|argument| is_inference_variable(argument))
}

/// The exclusion a compile-time handler records for a callback: it answers
/// the operation at any instantiation still left to inference, exactly as
/// [`Summary::without_operations`] does for a lexical request.
const OPEN_INSTANTIATION: &str = "<open>";

fn open(requirement: &Requirement) -> Requirement {
    Requirement {
        arguments: vec![OPEN_INSTANTIATION.to_owned()],
        ..requirement.clone()
    }
}

impl CallArguments {
    /// Function-value slots have no parameter names. Do this at the call site,
    /// before substitution reveals a callback's declaration and its names.
    pub(super) fn in_written_order(mut self) -> Self {
        self.positional
            .extend(self.named.drain(..).map(|(_, value)| value));
        self
    }
}

// Move the larger tree intact. Rebuilding it one key at a time dominates
// browser compilation when an outer expression inherits a large callback row.
fn merge_set<T: Ord>(target: &mut BTreeSet<T>, mut source: BTreeSet<T>) {
    if target.len() < source.len() {
        std::mem::swap(target, &mut source);
    }
    target.extend(source);
}

impl Summary {
    // Union monotone requirements, but re-derive the dynamic verdict each pass.
    // Acyclic functions also recompute callback uses: retaining superseded
    // argument shapes makes their shared provenance budget oscillate forever.
    // `merge` keeps a recursive function's uses, and joins a row whose
    // recomputed part was seen to cycle ([`super::solver::ReturnHistory`]).
    // Converge supplies an equal immutable row; a different caller retains its
    // own snapshot so changed flags never depend on an unrelated row.
    pub(super) fn merge_inferred_row(
        &mut self,
        actual: Self,
        previous: Option<&Self>,
        merge: super::solver::Merge,
    ) -> bool {
        let before = match previous.filter(|row| *row == self) {
            Some(row) => std::borrow::Cow::Borrowed(row),
            None => std::borrow::Cow::Owned(self.clone()),
        };
        let joined = matches!(
            merge,
            super::solver::Merge::Join | super::solver::Merge::Terminal
        );
        if merge == super::solver::Merge::Recompute {
            self.parameter_uses.clear();
            self.field_row_violations.clear();
            self.crossed_arms.clear();
        }
        if !joined {
            self.unresolved_dynamic_call = false;
        }
        self.union(actual);
        if merge == super::solver::Merge::Terminal {
            for dropped in std::mem::take(&mut self.parameter_uses) {
                super::field_row_checks::fail_dropped_check(&dropped, self);
            }
            self.unresolved_dynamic_call = true;
        } else {
            self.widen();
        }
        *self != *before
    }

    /// Every set of requests that a handler, a mask or an instantiation changes.
    pub(super) const fn requests(&mut self) -> [&mut super::Requirements; 3] {
        [&mut self.required, &mut self.spawned, &mut self.cleaned]
    }

    pub(super) fn merge_requests(&mut self, other: &Self) {
        self.required.merge(other.required.clone());
        self.spawned.merge(other.spawned.clone());
        self.cleaned.merge(other.cleaned.clone());
    }

    pub(super) fn union(&mut self, other: Self) {
        self.merge_requests(&other);
        self.crossed_arms.merge(other.crossed_arms);
        self.diverges |= other.diverges;
        self.runtime_builtins.merge(other.runtime_builtins);
        self.field_row_violations.merge(other.field_row_violations);
        if self.parameter_uses.len() + other.parameter_uses.len() <= MAX_PROVENANCE_NODES {
            merge_set(&mut self.parameter_uses, other.parameter_uses);
        } else {
            let room = MAX_PROVENANCE_NODES.saturating_sub(self.parameter_uses.len());
            let mut incoming = other.parameter_uses.into_iter();
            self.parameter_uses.extend(incoming.by_ref().take(room));
            for dropped in incoming {
                super::field_row_checks::fail_dropped_check(&dropped, self);
            }
            self.unresolved_dynamic_call = true;
        }
        self.unresolved_dynamic_call |= other.unresolved_dynamic_call;
    }

    /// Remove the operations a handler at `arguments` discharges. A static
    /// handler also answers a request whose instantiation is still an
    /// inference variable: discharge rewrites that request into the arm body,
    /// and the residual program's type check then proves the instantiation
    /// agreed ([EFFECTS-GENERIC-INSTANTIATION], [STAGE-LOWER-ORDER-PHASE]). A
    /// runtime handler needs the resolved identity ([EFFECTS-GENERIC-RUNTIME]).
    pub(super) fn without_operations(
        self,
        effect: &str,
        arguments: &[String],
        operations: &HashSet<String>,
        compile_time: bool,
    ) -> Self {
        let answers = |r: &Requirement| {
            u32::from(
                r.effect == effect
                    && operations.contains(&r.operation)
                    && (r.arguments == arguments
                        || (compile_time && instantiates(&r.arguments, arguments))),
            )
        };
        let summary = self.discharged(answers);
        if operations.is_empty() {
            return summary;
        }
        // A callback requirement is not concrete until its call site. Record
        // every operation this handler can discharge.
        let answered = operations.iter().flat_map(|operation| {
            let answered = Requirement::new(effect, operation, arguments.to_vec());
            compile_time
                .then(|| open(&answered))
                .into_iter()
                .chain(std::iter::once(answered))
        });
        summary.under(&Scope::Handled(answered.map(|r| (r, 1)).collect()))
    }

    /// Pass every requirement `answers` matches through one answering
    /// activation: it is discharged unless a mask still skips it.
    fn discharged(mut self, answers: impl Fn(&Requirement) -> u32) -> Self {
        for requests in self.requests() {
            if requests.iter().any(|r| answers(r) > 0) {
                *requests = std::mem::take(requests)
                    .into_iter()
                    .filter_map(|r| match answers(&r) {
                        0 => Some(r),
                        handlers => r.passed(handlers),
                    })
                    .collect();
            }
        }
        self
    }

    /// `mask` over this summary: each request of the masked identity skips one
    /// more answering activation ([EFFECTS-MASK]).
    pub(super) fn masked(mut self, effect: &str, arguments: &[String]) -> Self {
        let skips = |r: &Requirement| r.effect == effect && r.arguments == arguments;
        for requests in self.requests() {
            if requests.iter().any(skips) {
                *requests = std::mem::take(requests)
                    .into_iter()
                    .map(|mut r| {
                        if skips(&r) {
                            r.masked = (r.masked + 1).min(MASK_LIMIT);
                        }
                        r
                    })
                    .collect();
            }
        }
        let scope = Scope::Masked {
            effect: effect.to_owned(),
            arguments: arguments.to_vec(),
        };
        self.under(&scope)
    }

    /// Record `scope` as one more layer over every symbolic callback use.
    pub(super) fn under(mut self, scope: &Scope) -> Self {
        self.parameter_uses = std::mem::take(&mut self.parameter_uses)
            .into_iter()
            .map(|mut use_| {
                use_.under(scope.clone());
                use_
            })
            .collect();
        self
    }

    #[cfg(test)]
    pub(super) fn within(self, scopes: &[Scope]) -> Self {
        scopes.iter().fold(self, |summary, scope| match scope {
            Scope::Handled(excluded) => summary.excluding(excluded),
            Scope::Masked { effect, arguments } => summary.masked(effect, arguments),
            Scope::Crossed(place, arm) => summary.at(*place, arm.as_deref()),
            Scope::Arms(arms) => summary.reaching(arms),
            Scope::FieldRow(_) => summary,
        })
    }

    pub(super) fn excluding(self, excluded: &BTreeMap<Requirement, u32>) -> Self {
        let answers = |r: &Requirement| {
            let request = r.unmasked();
            let opened = has_inference_variable(&r.arguments)
                .then(|| excluded.get(&open(&request)).copied())
                .flatten();
            excluded.get(&request).copied().max(opened).unwrap_or(0)
        };
        self.discharged(answers)
            .under(&Scope::Handled(excluded.clone()))
    }

    pub(super) fn widen(&mut self) {
        self.widen_at(0);
    }

    pub(super) fn widen_at(&mut self, depth: usize) {
        self.widen_at_budget(depth, MAX_PROVENANCE_NODES);
    }

    pub(super) fn widen_at_budget(&mut self, depth: usize, budget: usize) {
        if super::tree_guards::summary_within_budget(self, depth, budget) {
            return;
        }
        let before = self.parameter_uses.len();
        let mut kept = BTreeSet::new();
        for use_ in std::mem::take(&mut self.parameter_uses) {
            if bounded_parameter_use(&use_, depth) && kept.len() < MAX_PROVENANCE_NODES {
                let _ = kept.insert(use_);
            } else {
                super::field_row_checks::fail_dropped_check(&use_, self);
            }
        }
        if kept.len() != before {
            self.unresolved_dynamic_call = true;
        }
        self.parameter_uses = shared_widening(kept, depth, budget);
    }
}

/// Widens every value `uses` carry from one shared `budget`, as a value's own children share
/// theirs: each use taking all of it let a summary of many calls hold thousands of nested
/// values, gigabytes across a program of long driven tests ([EFFECTS-PROVENANCE]).
fn shared_widening(
    uses: BTreeSet<ParameterUse>,
    depth: usize,
    budget: usize,
) -> BTreeSet<ParameterUse> {
    let mut values = 0_usize;
    for use_ in &uses {
        super::tree_guards::visit_parameter_use_values(use_, &mut |_| values += 1);
    }
    let share = budget / values.max(1);
    let needs = |v: &super::Value| !super::tree_guards::value_within_budget(v, depth + 1, share);
    uses.into_iter()
        .map(|mut use_| {
            map_parameter_use_values_if(&mut use_, needs, |v| {
                widen_value_budget(v, depth + 1, share);
            });
            use_
        })
        .collect()
}

pub(super) fn bounded_parameter_use(use_: &ParameterUse, depth: usize) -> bool {
    use_.level < MAX_PROVENANCE_DEPTH
        && use_.projection.len() < MAX_PROVENANCE_DEPTH
        && (depth < MAX_PROVENANCE_DEPTH
            || (use_.arguments.positional.is_empty()
                && use_.arguments.named.is_empty()
                && !use_.projection.iter().any(|part| {
                    matches!(
                        part,
                        Projection::Method(_)
                            | Projection::Returned(_)
                            | Projection::Handled(_)
                            | Projection::StaticEscape(_)
                    )
                })))
}
