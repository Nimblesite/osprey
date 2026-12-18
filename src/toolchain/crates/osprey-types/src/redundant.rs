//! Redundant type-annotation detection.
//!
//! Implements [TYPE-ANNOTATION-REDUNDANT]. An annotation is redundant exactly
//! when erasing it leaves the solved program unchanged, which is a property of
//! inference and not of the annotation's spelling: the same
//! `string -> int -> string` is redundant on one function and load-bearing on
//! the next. The rule is therefore decided by re-running the inferrer over an
//! erased copy of the program and comparing what it published.

use std::collections::{BTreeMap, HashMap, HashSet};

use osprey_ast::{Position, Program};

use crate::check::{infer_annotation_candidate, infer_annotation_trial};
use crate::redundant_sites::{erase, sites, Site, Slot};
use crate::ty::{Type, VarId};

#[path = "redundant_blame.rs"]
mod blame;
#[cfg(test)]
#[path = "redundant_cost_tests.rs"]
mod cost_tests;
#[cfg(test)]
#[path = "redundant_perf_tests.rs"]
mod perf_tests;
#[path = "redundant_proofs.rs"]
mod proofs;
use proofs::Proofs;
// Logical batching must not change with the host's available worker count.
const ANNOTATION_SEARCH_WINDOW: usize = 16;
/// The window search that selects one jointly removable annotation set
/// ([TYPE-ANNOTATION-REDUNDANT]). Its [`preserves`] oracle stays here beside
/// the diagnostics it serves.
#[path = "redundant_search.rs"]
mod search;

#[cfg(test)]
pub(crate) use search::{accumulate, accumulate_candidates, individually_removable};

/// The rule identifier this diagnostic is reported under, and the name a
/// per-rule severity setting will address it by ([TYPE-ANNOTATION-REDUNDANT]).
pub const REDUNDANT_ANNOTATION: &str = "redundant-annotation";

/// A diagnostic that is true of the program but is not a reason to reject it.
///
/// Warnings are reported alongside [`TypeError`](crate::TypeError)s and change
/// no exit code and no generated code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeWarning {
    /// Human-readable text, already naming the offending declaration.
    pub message: String,
    /// Where the annotated declaration was written, when recorded.
    pub position: Option<Position>,
    /// The rule that raised it.
    pub rule: &'static str,
}

/// The source construct whose redundant annotation can be removed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RedundantTarget {
    /// One standalone written type signature.
    Signature,
    /// An inline parameter annotation.
    Parameter {
        /// Source spelling of the parameter.
        name: String,
        /// Zero-based slot in the canonical parameter list.
        index: usize,
    },
    /// An inline return type annotation.
    Return,
    /// A value binding annotation.
    Binding,
}

/// A warning together with source identity for precise editor edits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RedundantAnnotation {
    /// The existing public diagnostic, unchanged by source edit support.
    pub warning: TypeWarning,
    /// Original annotation position, when the frontend recorded it.
    pub annotation_position: Option<Position>,
    /// The annotation's slot when only a declaration position is available.
    pub target: RedundantTarget,
}

/// Every type the inferrer publishes, under a stable label.
///
/// Function signatures are keyed by name; bindings, lambdas and list literals
/// are keyed by source position, which an erasure never moves. Comparing the
/// whole map is what makes the rule honest: an annotation that changed only a
/// `let`'s type is still an annotation that changed something.
type Published = BTreeMap<String, Type>;

/// Equal signatures alone do not prove that dotted calls choose the same
/// implementation. Preserve dispatch choices alongside the inferred types.
pub(crate) struct Snapshot {
    pub(crate) types: Published,
    methods: crate::methods::Targets,
}

/// One search trial: the solved types, before any effect proof.
struct Tried {
    snapshot: Snapshot,
    /// Handler arguments only the effect proof could still refine.
    open_handlers: bool,
}

/// Every redundant annotation in `program`, in source order.
///
/// An ill-typed program yields none: its inferred types are the checker's
/// best effort at a program that does not typecheck, so no conclusion drawn
/// from comparing them would be trustworthy.
#[must_use]
pub fn redundant_annotations(program: &Program) -> Vec<TypeWarning> {
    redundant_annotations_where(program, |_| true)
}

/// Select one jointly removable set for the entire program, then report the
/// requested source annotations. Reports for separate files share that set.
#[must_use]
pub(crate) fn redundant_annotations_where(
    program: &Program,
    include: impl Fn(Option<Position>) -> bool,
) -> Vec<TypeWarning> {
    redundant_annotation_sites_where(program, include)
        .into_iter()
        .map(|site| site.warning)
        .collect()
}

/// Source identities for the same jointly removable set as the warning API.
#[must_use]
pub fn redundant_annotation_sites(program: &Program) -> Vec<RedundantAnnotation> {
    redundant_annotation_sites_where(program, |_| true)
}

/// Select source identities without changing the redundancy oracle or its set.
#[must_use]
pub(crate) fn redundant_annotation_sites_where(
    program: &Program,
    include: impl Fn(Option<Position>) -> bool,
) -> Vec<RedundantAnnotation> {
    redundant_annotation_sites_for(program, include, &|_| false)
}

/// [`redundant_annotation_sites_where`], holding the signatures of the
/// functions `contract` names fixed. An exported module member's signature is
/// its API: whether another project still needs it is not a question one
/// program can answer, so it is never reported and never erased while the
/// rest is judged. Annotations inside its body are judged as usual.
#[must_use]
pub fn redundant_annotation_sites_for(
    program: &Program,
    include: impl Fn(Option<Position>) -> bool,
    contract: &dyn Fn(&str) -> bool,
) -> Vec<RedundantAnnotation> {
    redundant_annotation_sites_with_types(program, include, contract, None)
}

pub(crate) fn redundant_annotation_sites_with_types(
    program: &Program,
    include: impl Fn(Option<Position>) -> bool,
    contract: &dyn Fn(&str) -> bool,
    baseline_types: Option<&crate::info::ProgramTypes>,
) -> Vec<RedundantAnnotation> {
    redundant_annotation_sites_scoped(program, |_| true, include, contract, baseline_types)
}

pub(crate) fn redundant_annotation_sites_owned(
    program: &Program,
    owned: impl Fn(Option<Position>) -> bool,
    contract: &dyn Fn(&str) -> bool,
    baseline_types: Option<&crate::info::ProgramTypes>,
) -> Vec<RedundantAnnotation> {
    redundant_annotation_sites_scoped(program, owned, |_| true, contract, baseline_types)
}

fn redundant_annotation_sites_scoped(
    program: &Program,
    judge: impl Fn(Option<Position>) -> bool,
    include: impl Fn(Option<Position>) -> bool,
    contract: &dyn Fn(&str) -> bool,
    baseline_types: Option<&crate::info::ProgramTypes>,
) -> Vec<RedundantAnnotation> {
    let written: Vec<Site> = sites(program)
        .into_iter()
        .filter(|site| !site.slot.signs(contract) && judge(site.position))
        .collect();
    if !written.iter().any(|site| include(site.position)) {
        return Vec::new();
    }
    let proofs = match baseline_types {
        Some(types) => Proofs::with_baseline(program, snapshot_ref(types)),
        None => Proofs::deferred(program),
    };
    let removable = blame::directed(&proofs, &written).unwrap_or_else(|| {
        if proofs.baseline().is_none() {
            return Vec::new();
        }
        let all: Vec<usize> = (0..written.len()).collect();
        search::accumulate_with(&proofs, &written, &all, ANNOTATION_SEARCH_WINDOW)
    });
    removable
        .iter()
        .filter_map(|index| written.get(*index))
        .filter(|site| include(site.position))
        .map(annotation)
        .collect()
}

fn annotation(site: &Site) -> RedundantAnnotation {
    let target = match &site.slot {
        Slot::Signature { .. } => RedundantTarget::Signature,
        Slot::Param {
            parameter, index, ..
        } => RedundantTarget::Parameter {
            name: parameter.clone(),
            index: *index,
        },
        Slot::Return { .. } => RedundantTarget::Return,
        Slot::Binding { .. } => RedundantTarget::Binding,
    };
    RedundantAnnotation {
        warning: warn(site),
        annotation_position: site.source,
        target,
    }
}

/// Whether erasing every annotation in `chosen` — all of them at once — leaves
/// `program` typechecking and publishing the same types, up to renaming of
/// type variables.
///
/// One checked solve both validates the candidate and publishes its types.
fn preserves(proofs: &Proofs<'_>, baseline: &Snapshot, members: &[usize]) -> bool {
    let erasing: HashSet<usize> = members.iter().copied().collect();
    let candidate = erase(proofs.program(), &mut |slot| !erasing.contains(&slot));
    let same = |base: &Snapshot, candidate: &Program| {
        published(candidate).is_some_and(|candidate| {
            base.methods == candidate.methods && same_types(&base.types, &candidate.types)
        })
    };
    match proofs.sliced(members, &candidate) {
        Some((base, part)) => base
            .get()
            .and_then(Option::as_ref)
            .is_some_and(|base| same(base, &part)),
        None => same(baseline, &candidate),
    }
}

/// Whether every type `part` publishes is the one `whole` publishes under the
/// same label, up to one renaming of inference variables: the cut program
/// infers its declarations exactly as the whole program does.
fn agrees(part: &Published, whole: &Published) -> bool {
    let mut renaming = Renaming::default();
    part.iter().all(|(label, ty)| {
        whole
            .get(label)
            .is_some_and(|other| equivalent(ty, other, &mut renaming))
    })
}

/// One judge per core the host offers.
fn judges() -> usize {
    std::thread::available_parallelism().map_or(1, std::num::NonZeroUsize::get)
}

/// Everything the inferrer resolved, labelled so two runs compare entry by
/// entry.
pub(crate) fn published(program: &Program) -> Option<Snapshot> {
    #[cfg(test)]
    let _proof = cost_tests::record(program);
    infer_annotation_candidate(program)
        .ok()
        .as_ref()
        .map(snapshot_ref)
}

/// The solved types without the effect proof, or the errors that stopped them.
fn tried(
    program: &Program,
    probe: Option<(&str, &Type)>,
) -> Result<Option<Tried>, Vec<crate::TypeError>> {
    #[cfg(test)]
    let _proof = cost_tests::record(program);
    Ok(
        infer_annotation_trial(program, probe)?.map(|(types, open_handlers)| Tried {
            snapshot: snapshot_ref(&types),
            open_handlers,
        }),
    )
}

pub(crate) fn snapshot_ref(types: &crate::info::ProgramTypes) -> Snapshot {
    let functions = types.functions.iter().map(|(name, (params, ret))| {
        let signature = Type::Fun {
            params: params.clone(),
            ret: Box::new(ret.clone()),
        };
        (format!("fn {name}"), signature)
    });
    let mut published: Published = functions
        .chain(
            sited("let", &types.source_lets)
                .map(|(label, ty)| (label, types.source_binding_type(ty))),
        )
        .chain(sited("lambda", &types.lambdas))
        .chain(sited("list", &types.lists))
        .collect();
    for (function, binders) in &types.declared_params {
        for (name, ty) in binders {
            drop(published.insert(format!("binder {function} {name}"), ty.clone()));
        }
    }
    for (owner, obligations) in types.obligations.iter() {
        for (index, (name, ty)) in obligations
            .iter()
            .filter(|(name, ty)| {
                !name.starts_with(crate::builtin_constraints::NUMERIC_OPERAND_PREFIX)
                    || !crate::builtin_constraints::is_numeric_scalar(ty)
            })
            .enumerate()
        {
            drop(published.insert(format!("constraint {owner} {index} {name}"), ty.clone()));
        }
    }
    for (position, site) in types.performs.iter() {
        publish_operation(
            &mut published,
            &format!("perform {}:{}", position.0, position.1),
            &site.op,
            &site.effect_args,
        );
    }
    for (position, site) in types.handler_ops.iter() {
        for (operation, op) in &site.ops {
            publish_operation(
                &mut published,
                &format!("handler {}:{} {operation}", position.0, position.1),
                op,
                &site.effect_args,
            );
        }
    }
    Snapshot {
        types: published,
        methods: types.methods.as_ref().clone(),
    }
}

/// A callback rewrite deletes only its wrapper lambdas. Other inferred sites,
/// method choices and entry effect requirements must remain valid unchanged.
pub(crate) fn preserves_callbacks(
    baseline: &Snapshot,
    candidate: &Program,
    removed: &[Position],
) -> bool {
    let Some(candidate) = published(candidate) else {
        return false;
    };
    let mut types = baseline.types.clone();
    for position in removed {
        drop(types.remove(&format!("lambda {}:{}", position.line, position.column)));
    }
    ordered_methods(&baseline.methods) == ordered_methods(&candidate.methods)
        && same_types(&types, &candidate.types)
}

fn ordered_methods(methods: &crate::methods::Targets) -> Vec<&crate::methods::Target> {
    let ordered: BTreeMap<_, _> = methods.iter().collect();
    ordered.into_values().collect()
}

fn publish_operation(
    published: &mut Published,
    label: &str,
    operation: &crate::info::OpType,
    arguments: &[Type],
) {
    drop(published.insert(
        label.to_owned(),
        Type::fun(operation.params.clone(), operation.ret.clone()),
    ));
    for (index, argument) in arguments.iter().enumerate() {
        drop(published.insert(format!("{label} argument {index}"), argument.clone()));
    }
}

/// Label one position-keyed table so its entries join the same flat map.
fn sited<'a>(
    kind: &'a str,
    table: &'a crate::info::SiteTable,
) -> impl Iterator<Item = (String, Type)> + 'a {
    table
        .iter()
        .map(move |((line, column), ty)| (format!("{kind} {line}:{column}"), ty.clone()))
}

/// The diagnostic for one redundant annotation.
///
/// The reported type is the written one: redundancy *means* inference derives
/// exactly that, so printing it tells the reader the deletion is a no-op.
fn warn(site: &Site) -> TypeWarning {
    let written = &site.written;
    let message = match &site.slot {
        Slot::Signature { owner } => format!(
            "The type signature on `{owner}` is not needed because Osprey already infers `{written}`. Remove it."
        ),
        Slot::Param {
            owner, parameter, ..
        } => format!(
            "The type `{written}` on parameter `{parameter}` of `{owner}` is not needed because Osprey already infers it. Remove it."
        ),
        Slot::Return { owner } => format!(
            "The return type `{written}` on `{owner}` is not needed because Osprey already infers it. Remove it."
        ),
        Slot::Binding { name } => format!(
            "The type `{written}` on `{name}` is not needed because Osprey already infers it. Remove it."
        ),
    };
    TypeWarning {
        message: osprey_ast::symbol::demangle_message(&message).into_owned(),
        position: site.position,
        rule: REDUNDANT_ANNOTATION,
    }
}

/// Whether two runs published the same types up to a consistent renaming of
/// inference variables.
///
/// The renaming is global rather than per entry: a shared variable is real
/// sharing between two signatures, and an erasure that breaks it changed the
/// program's types even though each signature alone still looks the same.
fn same_types(left: &Published, right: &Published) -> bool {
    let mut renaming = Renaming::default();
    left.len() == right.len()
        && left
            .iter()
            .zip(right.iter())
            .all(|((left_label, left_ty), (right_label, right_ty))| {
                left_label == right_label && equivalent(left_ty, right_ty, &mut renaming)
            })
}

/// A partial bijection between the two runs' inference variables.
#[derive(Default)]
struct Renaming {
    /// Left variable → the right variable it was first paired with.
    forward: HashMap<VarId, VarId>,
    /// Right variable → the left variable it was first paired with.
    backward: HashMap<VarId, VarId>,
}

impl Renaming {
    /// Pair `left` with `right`, failing if either is already paired elsewhere.
    fn pair(&mut self, left: VarId, right: VarId) -> bool {
        matches(&mut self.forward, left, right) && matches(&mut self.backward, right, left)
    }
}

/// Whether `key` already maps to `value` in `map`, recording it if it is new.
fn matches(map: &mut HashMap<VarId, VarId>, key: VarId, value: VarId) -> bool {
    match map.insert(key, value) {
        Some(existing) => existing == value,
        None => true,
    }
}

/// Whether two types are equal up to the variable renaming built so far.
fn equivalent(left: &Type, right: &Type, renaming: &mut Renaming) -> bool {
    match (left, right) {
        (Type::Var(l), Type::Var(r)) => renaming.pair(*l, *r),
        (Type::Con { name: l, args: la }, Type::Con { name: r, args: ra })
        | (
            Type::Union {
                name: l,
                variants: la,
            },
            Type::Union {
                name: r,
                variants: ra,
            },
        ) => l == r && all_equivalent(la, ra, renaming),
        (
            Type::Fun {
                params: lp,
                ret: lr,
            },
            Type::Fun {
                params: rp,
                ret: rr,
            },
        ) => all_equivalent(lp, rp, renaming) && equivalent(lr, rr, renaming),
        (
            Type::Record {
                name: l,
                fields: lf,
            },
            Type::Record {
                name: r,
                fields: rf,
            },
        ) => l == r && lf.keys().eq(rf.keys()) && all_equivalent_values(lf, rf, renaming),
        _ => false,
    }
}

/// Whether two type sequences are pairwise equivalent under one renaming.
fn all_equivalent(left: &[Type], right: &[Type], renaming: &mut Renaming) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right.iter())
            .all(|(l, r)| equivalent(l, r, renaming))
}

/// Whether two records' field types are pairwise equivalent. Fields are keyed
/// in a `BTreeMap`, so iteration already aligns them by name.
fn all_equivalent_values(
    left: &BTreeMap<String, Type>,
    right: &BTreeMap<String, Type>,
    renaming: &mut Renaming,
) -> bool {
    left.values()
        .zip(right.values())
        .all(|(l, r)| equivalent(l, r, renaming))
}
