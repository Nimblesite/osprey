//! Static algebraic-effect discharge.
//!
//! Value inference predates effect rows and deliberately keeps their runtime
//! instantiation machinery separate. This pass computes the latent operation
//! requirements of function bodies, propagates them through calls, discharges
//! only the operations supplied by a handler, and proves the selected program
//! entry is pure. Operation-level requirements are essential: handlers are
//! partial, so an inner arm for `Policy.score` must not swallow a
//! `Policy.label` that belongs to an outer handler.

mod analyze;
mod assignment_flow;
mod expr_args;
mod expr_model;
pub(crate) use expr_args::ExprArgs;
mod call_values;
mod calls;
mod capabilities;
mod environment;
mod fiber_arms;
mod field_row_checks;
mod field_row_returns;
mod field_rows;
mod handlers;
#[cfg(test)]
mod identity_tests;
mod index;
#[cfg(test)]
mod mask_tests;
mod methods;
mod model_values;
mod names;
mod projections;
mod sealed_types;
mod shared_set;
use shared_set::SharedSet;
mod shared_tree;
use shared_tree::{Shared, SharedMap};
#[cfg(test)]
mod shared_tree_tests;
mod statements;
mod substitute;
mod summary;
#[cfg(test)]
mod summary_tests;
mod tree_guards;
mod value_flow;
mod values;
use names::{
    eager_callback_slots, expression_name, expression_site, requirement_name, site_arguments,
    source_named_callee, statically_named_callee, type_can_call,
};
mod value_shapes;
use value_shapes::{
    builtin_callable_value, builtin_return_shape, method_thunk, project_callable, project_deep,
    project_element, project_fiber_value, project_field, project_success_value,
    stabilize_merged_callables,
};
mod provenance;
use provenance::{
    merge_callable, merge_optional_value, ordered_values, shift_summary_levels, shift_value_levels,
    widen_value, widen_value_budget,
};
use substitute::{map_parameter_use_values_if, map_projection_values_if};
mod patterns;
use patterns::bind_pattern;
mod solver;
use solver::{converge, file_scope_env, full_application};
mod specialize;
use specialize::{specialize_argument, specialize_summary, specialize_value};
mod check;
pub(crate) use check::check;
mod reports;
pub use reports::LibraryExports;
mod validate;
use validate::{entry_errors, validate_arithmetic_initializers, validate_statement_handlers};
mod gpu;
use gpu::{gpu_kernel_slot, validate_gpu_kernel};
mod validate_handlers;
use validate_handlers::{anchor_since, validate_handler_arms};
mod data_shapes;
mod reachability;
pub(crate) use data_shapes::data_types;
mod bounded;
mod invocation_depth;
mod knots;
mod pipelines;
mod positivity;
mod recursion;
mod scope_values;
mod termination;
mod worklist;
use reachability::walk_children;

use crate::error::TypeError;
use osprey_ast::{
    Expr, FieldAssignment, HandlerArm, InterpolatedPart, ModuleItem, NamedArgument, Pattern,
    Position, Program, Stmt,
};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const DIV: &str = "div";

type HandlerCandidates = HashMap<(u32, u32), BTreeSet<Vec<String>>>;

#[derive(Clone, Default)]
pub(crate) struct Instances {
    #[cfg(test)]
    pub(crate) owner_substitutions: std::cell::Cell<usize>,
    pub(crate) signatures: HashMap<String, (Vec<crate::ty::Type>, crate::ty::Type)>,
    pub(crate) signal_queries: RefCell<HashMap<usize, crate::EffectRequirements>>,
    pub(crate) expression_types: RefCell<osprey_ast::fast_hash::FastMap<usize, crate::ty::Type>>,
    /// Declared types no value of which can hold a function, with their field
    /// names ([`data_shapes::data_types`]).
    pub(crate) data_types: data_shapes::DataTypes,
    pub(crate) methods: crate::methods::Targets,
    /// A type error already proved a call target is not callable. It cannot
    /// also be an effectful dynamic callable in the accepted-program proof.
    pub(crate) non_callable_call_error: bool,
    /// A source position can identify more than one interpolation fragment.
    /// Preserve every independently inferred candidate instead of letting the
    /// final fragment overwrite the others.
    pub(crate) performs: HashMap<(u32, u32), Vec<Vec<String>>>,
    pub(crate) handlers: HashMap<(u32, u32), Vec<String>>,
    /// Capability sites: position → the effect the named capability performs
    /// ([EFFECTS-INSTANCE]).
    pub(crate) capabilities: HashMap<(u32, u32), String>,
    /// Explicit function-row arguments in source order, canonicalized by the
    /// type checker so a nominal record and its inferred row share an identity.
    pub(crate) declared_rows: HashMap<(u32, u32), Vec<Option<Vec<String>>>>,
    /// Substituted operation arguments available to refine a handler.
    pub(crate) argument_types: HashMap<Vec<String>, Vec<crate::ty::Type>>,
    /// Display arguments replace inference variables structurally with holes.
    pub(crate) display_arguments: HashMap<Vec<String>, Vec<String>>,
    /// Candidate instantiations required by each handler's body after calls
    /// and callbacks have propagated through the closed-program summary.
    pub(crate) handler_inference: RefCell<HandlerCandidates>,
    pub(crate) instantiations: osprey_ast::fast_hash::FastMap<usize, HashMap<String, String>>,
    pub(crate) instantiation_types: HashMap<usize, HashMap<crate::ty::VarId, crate::ty::Type>>,
    pub(crate) binders: HashMap<String, HashMap<String, String>>,
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct Requirement {
    effect: String,
    operation: String,
    arguments: Vec<String>,
    /// How many more activations answering this operation a `mask` still
    /// skips: a handler discharges the requirement only at zero, and
    /// otherwise lets it pass with one fewer ([EFFECTS-MASK]).
    masked: u32,
}

type Requirements = SharedSet<Requirement>;

/// Mask levels and handler counts saturate here, so recursion under `mask`
/// still reaches a fixed point. A request masked this deep is never proven
/// discharged: the proof stays sound by rejecting it ([EFFECTS-MASK]).
const MASK_LIMIT: u32 = 8;

/// Provenance is an abstract value, not a runtime value tree. Recursive
/// closures and aggregates grow across fixed-point iterations. Bound both
/// path depth and branching size; lost nested projections stay unknown.
/// Implements [EFFECTS-PROVENANCE].
const MAX_PROVENANCE_DEPTH: usize = 32;
const MAX_PROVENANCE_NODES: usize = 256;

/// One invocation of a function parameter, possibly below one or more
/// handlers. Keeping the exclusion set symbolic lets `apply(callback)` carry
/// the callback's effects to each call site without making ordinary value HM
/// inference effect-aware.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct ParameterUse {
    /// Zero is the callable being invoked; larger values are successively
    /// enclosing callable scopes captured by a returned closure.
    level: usize,
    index: usize,
    projection: Vec<Projection>,
    arguments: CallArguments,
    /// The handlers and masks between the invocation and the function
    /// boundary, innermost first; applied in order once the callback's own
    /// requirements are known.
    scopes: Vec<Scope>,
}

impl ParameterUse {
    fn direct(index: usize) -> Self {
        Self {
            level: 0,
            index,
            projection: Vec::new(),
            arguments: CallArguments::default(),
            scopes: Vec::new(),
        }
    }

    pub(super) fn is_field_row_check(&self) -> bool {
        matches!(self.scopes.last(), Some(Scope::FieldRow(_)))
    }
}

/// One layer a callback invocation sits under.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum Scope {
    /// Handlers answering these requirements: how many answering activations
    /// each passes, saturating at [`MASK_LIMIT`].
    Handled(BTreeMap<Requirement, u32>),
    /// A `mask` of one effect identity ([EFFECTS-MASK]).
    Masked {
        effect: String,
        arguments: Vec<String>,
    },
    /// Storing a symbolic callback into a row-declared record field
    /// ([EFFECTS-FIELD-ROWS]): checks the resolved callback against the field's
    /// written row instead of letting enclosing handlers discharge it.
    FieldRow(Box<field_row_checks::FieldRowCheck>),
    /// A new fiber or a C callback ([ERR-FIBER]), or a `finally`
    /// ([EFFECTS-FINALLY-TOTAL]); the arm reached from there, when the use is
    /// inside one.
    Crossed(fiber_arms::Place, Option<Box<fiber_arms::ArmSite>>),
    /// The arms of a `handle` that need something from outside it.
    Arms(Vec<fiber_arms::ArmNeeds>),
}

/// A callable can be stored below a record field or collection element. Keep
/// that access path symbolic while the aggregate itself is a function
/// parameter, then resolve it against the concrete argument at the call site.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum Projection {
    Field(std::sync::Arc<str>),
    Method(Shared<MethodProjection>),
    Returned(Shared<CallArguments>),
    /// Resolve a callback's operation result after that callback is invoked
    /// inside a handler. The callback was constructed outside this scope, so
    /// its result cannot be resolved until its actual call is projected.
    Handled(SharedMap<Requirement, Shared<Value>>),
    StaticEscape(Box<validate_handlers::StaticEscape>),
    Element,
    SuccessValue,
    FiberValue,
    /// The run of a `map`/`filter` pipeline, as a callable: its consumer calls
    /// it, and the pipeline's own callbacks perform their effects then.
    /// Implements [BUILTIN-ITER], [EFFECTS-PROVENANCE].
    Pipeline,
    /// Every callable stored anywhere below the parameter: the finite summary
    /// of a recursive aggregate whose field/element structure repeats. A path
    /// that repeats one structural cycle is replaced by this single step, so
    /// the abstract value of the aggregate stays finite. Resolving it walks
    /// the concrete argument and stays fail-closed at the provenance budget.
    /// Implements [EFFECTS-PROVENANCE].
    Deep,
}

impl Projection {
    /// Structural steps traverse stored data, so repeating one describes a
    /// recursive aggregate. The call-shaped steps can repeat without the
    /// value itself being recursive, and a cycle through them is not sound to
    /// summarise: invoking a stored closure is not storing one.
    fn is_structural(&self) -> bool {
        matches!(
            self,
            Projection::Field(_)
                | Projection::Element
                | Projection::SuccessValue
                | Projection::FiberValue
        )
    }
}

/// A method on a symbolic receiver cannot select its UFCS fallback until the
/// receiver is substituted. The fallback is a zero-argument closure so its
/// effects and returned value keep the same lexical scope as the field call.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct MethodProjection {
    field: String,
    arguments: Vec<Option<Value>>,
    named: Vec<(String, Option<Value>)>,
    fallback: Value,
}

/// Arguments belong to the caller until a symbolic callee is substituted.
/// Keep their provenance so a callback returning an argument or captured value
/// resolves to that value, rather than to the callback itself.
#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct CallArguments {
    positional: Vec<Option<Value>>,
    named: Vec<(String, Option<Value>)>,
}

#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct Summary {
    required: Requirements,
    /// The requests of `required` made on a fiber of their own ([ERR-FIBER]).
    spawned: Requirements,
    /// The requests of `required` made by a `finally` ([EFFECTS-FINALLY-TOTAL]).
    cleaned: Requirements,
    crossed_arms: SharedSet<fiber_arms::CrossedArm>,
    diverges: bool,
    runtime_builtins: SharedSet<String>,
    parameter_uses: BTreeSet<ParameterUse>,
    unresolved_dynamic_call: bool,
    field_row_violations: SharedSet<field_row_checks::FieldRowFailure>,
}

#[derive(Clone)]
struct DeclaredEffect {
    name: String,
    /// `None` is an uninstantiated/wildcard row entry; `Some` is an exact
    /// generic instance contract.
    arguments: Option<Vec<String>>,
}

#[derive(Clone)]
struct Function<'a> {
    name: String,
    qualified: String,
    scope: Vec<String>,
    parameters: Vec<String>,
    declared_effects: Vec<DeclaredEffect>,
    effect_tail: Option<String>,
    effect_row_present: bool,
    body: &'a Expr,
    position: Option<Position>,
}

#[derive(Default)]
struct Index<'a> {
    operations: osprey_ast::OperationTable,
    functions: Vec<Function<'a>>,
    qualified: HashMap<String, IndexedCallable>,
    bare: HashMap<String, Vec<IndexedCallable>>,
    effects: HashMap<String, usize>,
    /// Each declared effect's operation names, for a whole-effect row entry.
    effect_operations: HashMap<String, Vec<String>>,
    constructors: HashMap<String, Vec<String>>,
    field_rows: field_rows::FieldRows<'a>,
    deferred_gpu_kernel: std::cell::Cell<bool>,
    deferred_errors: RefCell<BTreeMap<(u32, u32, String), TypeError>>,
    /// Recursive functions whose termination is unproved: they carry `div`.
    diverging: BTreeSet<usize>,
    /// `mut` cells some assignment gives a lambda: Landin's knot ([`knots`]).
    knot_cells: BTreeSet<String>,
    /// `mut` cells some assignment gives a function the checker cannot follow
    /// back to the cell: a call through a read of one carries `div` ([`knots`]).
    opaque_cells: BTreeSet<String>,
    /// Declared types followed through their fields, for knots through data.
    positivity: positivity::Positivity,
    /// Declared types whose fields say all that their functions perform.
    sealed: sealed_types::SealedTypes,
    /// File- and module-scope `let` bindings (qualified), so top-level bindings
    /// shadowing step builtins (`let wrapAdd = ...`) are never mistaken for builtins.
    bindings: BTreeSet<String>,
}

#[derive(Clone)]
enum IndexedCallable {
    Function(usize),
    Extern {
        parameters: Vec<String>,
        signature: String,
        terminates: bool,
    },
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct KnownCallable {
    parameters: Vec<String>,
    summary: Summary,
    returned: Option<Shared<Value>>,
}

#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum Callable {
    Known(Shared<KnownCallable>),
    Alternatives(Vec<Callable>),
    Unknown,
    Parameter {
        level: usize,
        index: usize,
        projection: Vec<Projection>,
    },
}

#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct CCallbackRegistrar {
    slots: BTreeSet<usize>,
    named: BTreeSet<String>,
}

impl CCallbackRegistrar {
    fn is_empty(&self) -> bool {
        self.slots.is_empty() && self.named.is_empty()
    }
}

/// The callable-bearing portion of a value. This is deliberately a mergeable
/// lattice instead of an enum: a control-flow join may produce a callable in
/// one arm and a record/list in another, and discarding either provenance
/// would make an effect escape possible.
#[derive(Clone, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
struct Value {
    #[cfg(test)]
    clone_probe: provenance::CloneProbe,
    callable: Option<Callable>,
    field_owner: Option<field_rows::FieldInstance>,
    empty_case: Option<EmptyCase>,
    unknown_structure: bool,
    /// The value's static type proves it is not a function, so no call ever
    /// invokes it. Joining it with a value that lacks the proof drops it.
    never_callable: bool,
    /// `deferred` is all that running this value as a pipeline performs: this
    /// pass saw the `range`, `map` or `filter` that made it, or its static type
    /// proves it is no iterator and never runs as one. Joining it with a value
    /// that lacks the proof drops it. Implements [BUILTIN-ITER].
    pipeline: bool,
    /// The result of a perform whose provider is selected only when its
    /// enclosing callback runs. This is value provenance, not a requirement
    /// discharge: the ordinary effect summary still tracks the operation.
    performed: Requirements,
    /// `Some` proves which fields exist, even when their values have no
    /// callable provenance. `None` must never justify choosing a free function.
    field_names: Option<SharedSet<String>>,
    fields: SharedMap<String, Shared<Value>>,
    element: Option<Shared<Value>>,
    result_payload: Option<Shared<Value>>,
    fiber_payload: Option<Shared<Value>>,
    channel_sites: SharedSet<usize>,
    c_registrar: CCallbackRegistrar,
    deferred: Summary,
}

impl Value {
    /// Every value this one carries: its fields, its element, its `Result`
    /// payload and its fiber payload. Walking these is what makes a projection
    /// or a latent effect search complete.
    fn nested(&self) -> impl Iterator<Item = &Value> {
        self.fields
            .values()
            .map(std::ops::Deref::deref)
            .chain(self.element.as_deref())
            .chain(self.result_payload.as_deref())
            .chain(self.fiber_payload.as_deref())
    }
}

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
enum EmptyCase {
    Nullary,
    Error,
    Collection,
}

#[derive(Clone, Default, Eq, PartialEq)]
struct CallableEnv {
    values: scope_values::ScopeValues,
    shadowed: SharedSet<String>,
    channel_payloads: SharedMap<usize, Shared<Value>>,
    /// Results supplied by handlers active while this expression evaluates.
    /// These are dynamic bindings, never captures of a newly created closure.
    handler_returns: SharedMap<Requirement, Shared<Value>>,
    /// `(effect, operation)` pairs an enclosing compile-time handler answers.
    /// Discharge rewrites those requests away before the residual program
    /// exists, so they are never dynamic requirements of the code they sit in.
    static_answers: SharedSet<(String, String)>,
    /// Parameters of a compile-time arm whose operands no lexical perform
    /// supplies. Discharge binds each to the actual operand, so a call or a
    /// kernel through one is judged on the residual program rather than
    /// failing closed here ([STAGE-LOWER-ORDER-PHASE], [GPU-KERNEL-PURE]).
    deferred_arm_parameters: SharedSet<String>,
    /// The value the innermost enclosing arm's `resume` produces: the handled
    /// body's own value with that handler's answers left unknown
    /// ([MULTI-HANDLE-MANY]).
    resume_result: Option<Shared<Value>>,
}

struct Analyzer<'a> {
    index: &'a Index<'a>,
    rows: &'a [Summary],
    returns: &'a [Option<Value>],
    instances: &'a Instances,
    /// Provenance the file-scope statements establish, seeded underneath every
    /// function body. Without it a callee named by a top-level `let` resolves
    /// to nothing and the provenance verdict fails closed — see
    /// [`statically_named_callee`].
    file_scope: CallableEnv,
}
