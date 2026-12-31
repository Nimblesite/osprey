//! The type checker driver: a two-pass walk over a [`Program`]. Pass one
//! collects every top-level declaration (types + their constructors, effects,
//! externs, function signatures) so forward references and recursion resolve.
//! Pass two infers each function body and top-level statement, unifying against
//! the declared signatures, then resolves everything against the final
//! substitution.

mod binding_order;
mod bindings;
mod collect;
mod declarations;
mod functions;
mod initialize;
mod obligations;
mod signatures;
mod statements;
use bindings::returns_expansive_handler_value;
mod driver;
mod validation;
pub use driver::check_and_publish;
pub use driver::check_program;
#[cfg(test)]
#[cfg(test)]
pub(crate) use driver::check_program_exports;
pub use driver::effect_check_count;
pub use driver::infer_program;
pub use driver::CheckedProgram;
pub(crate) use driver::{infer_annotation_candidate, infer_annotation_trial};
pub(crate) use driver::{infer_checked, infer_proved, prove_residual};
pub use functions::Stop;
pub(crate) use functions::Trial;
#[cfg(test)]
pub(crate) use functions::LATE_TRIAL_BODY_CHECKS;
mod publish;
use publish::publish_program;
mod instances;
use instances::effect_instances;
mod effect_keys;
use effect_keys::display_effect_arguments;
use effect_keys::effect_keys;
use effect_keys::effect_type_key;
use effect_keys::resolved_binders;
use effect_keys::resolved_declared_rows;
use effect_keys::resolved_effect_keys;
mod refine;
use refine::{has_open_handlers, refine_handler_arguments};
mod sites;
use sites::collect_site_candidates;
use sites::dedupe_sites;

/// Where a position-keyed type was recorded: the enclosing top-level function
/// (`None` at file scope) and the source position ([`crate::info::SiteTable`]).
pub(crate) type Site = (Option<String>, Position);
use sites::erased_type_params;
use sites::open_lambda_vars;
use sites::push_site_candidate;
use sites::resolve_aliases;
use sites::resolve_op;
use sites::type_is_resolved;
use sites::{resolve_named_positioned, resolve_positioned};
#[cfg(test)]
mod tests;

use crate::builtins::base_env;
use crate::convert::{parse_fn_sig, type_expr_to_type, type_name_to_type};
use crate::ctx::InferCtx;
use crate::env::{generalize, TypeEnv};
use crate::error::TypeError;
use crate::ty::{names, Scheme, Type};
use crate::unify::{unify, unify_assignable};
use crate::VarId;
use osprey_ast::{
    EffectOperation, EffectRef, Expr, ExternParameter, Parameter, Position, Program, Stmt,
    TypeExpr, TypeParam, TypeVariant, Variance,
};
use std::collections::BTreeSet;
use std::collections::{HashMap, HashSet};

/// The shared `name` accessor of the two AST parameter node types, so
/// [`Checker::record_fn_params`] handles both without duplication.
trait ParamName {
    fn param_name(&self) -> &str;
}

impl ParamName for Parameter {
    fn param_name(&self) -> &str {
        &self.name
    }
}

impl ParamName for ExternParameter {
    fn param_name(&self) -> &str {
        &self.name
    }
}

/// A constructor (record builder, union variant, or built-in `Success`/`Error`).
pub(crate) struct CtorInfo {
    pub owner: String,
    pub owner_is_record: bool,
    pub type_params: Vec<String>,
    /// (field name, field type as written).
    pub fields: Vec<(String, String)>,
}

/// Built-in obligations split by whether they rest on a scheme's quantified
/// variables: `(deferred to each instantiation, checked here)`.
type SplitObligations = (Vec<(String, Type)>, Vec<(String, Type)>);

/// A constructor instantiated against fresh type arguments:
/// (owner type arguments, instantiated `(field, type)` pairs, owner name,
/// whether the owner is a record).
pub(crate) type CtorInstance = (Vec<Type>, Vec<(String, Type)>, String, bool);

/// One in-scope effect instantiation: the effect's name, its resolved type
/// arguments, and the operations instantiated at them.
pub(crate) struct EffectScope {
    pub name: String,
    pub args: Vec<Type>,
    pub ops: HashMap<String, crate::info::OpType>,
}

/// A declared effect, stored generically: its type parameters plus each
/// operation's written signature, instantiated per handle site / effect-row
/// entry. Implements [EFFECTS-GENERIC-DECL].
#[derive(Clone)]
pub(crate) struct EffectInfo {
    /// The effect's declared type parameter names, in order.
    pub type_params: Vec<String>,
    /// Operation name → written signature (`fn(T) -> Unit`) and declared mode,
    /// in declaration order.
    pub ops: Vec<(String, String, osprey_ast::OperationMode)>,
}

/// One value thrown away, banked until the substitution is final.
/// Implements [BLOCK-DISCARD].
struct Discard {
    ty: Type,
    position: Option<Position>,
    /// Written as `let _ = e` rather than left bare in statement position.
    explicit: bool,
}

/// The binding name that means "throw this away": the one spelling that opts
/// an ordinary value out of [BLOCK-DISCARD]. A `Result` is refused either way.
const DISCARD_BINDING: &str = "_";

/// Generated wildcard binders still name the source `_` in diagnostics.
pub(crate) fn annotation_name(name: &str) -> String {
    if name.starts_with("$wild") {
        "_".to_owned()
    } else {
        name.to_owned()
    }
}

/// All cross-cutting declaration tables, plus the inference context.
#[derive(Default)]
pub(crate) struct Checker {
    pub(crate) ctx: InferCtx,
    pub(crate) errors: Vec<TypeError>,
    /// Arms that catch a failure without naming it ([ERR-MATCH]).
    pub(crate) implicit_failures: Vec<crate::TypeWarning>,
    signal_queries: HashMap<usize, crate::info::EffectRequirements>,
    library_exports: crate::effect_rows::LibraryExports,
    deferred_gpu_kernel: bool,
    function_effects: HashMap<String, crate::info::EffectRequirements>,
    pub(crate) ctors: HashMap<String, CtorInfo>,
    /// Effect name -> its generic declaration (type params + raw op sigs).
    pub(crate) effects: HashMap<String, EffectInfo>,
    /// Expression metadata for the effect proof, omitted in provisional trials.
    pub(crate) expression_types: Option<osprey_ast::fast_hash::FastMap<usize, Type>>,
    /// Literals and folded operators awaiting their resolved width
    /// ([`Checker::validate_constants`]).
    pub(crate) constants: Vec<crate::arithmetic::ConstantSite>,
    /// Union/Result type name -> its variant constructor names (exhaustiveness).
    pub(crate) union_variants: HashMap<String, Vec<String>>,
    /// Memoized monomorphic capability-carrier verdict per user type name.
    pub(crate) capability_carriers: std::cell::RefCell<HashMap<String, bool>>,
    /// Function/extern name -> declared parameter names (for named arguments).
    pub(crate) fn_params: HashMap<String, Vec<String>>,
    /// Function name -> its parameters a condition fixed to `bool`.
    pub(crate) condition_params:
        HashMap<String, Vec<crate::pattern::conditions::ConditionParameter>>,
    /// Function name -> the exact (params, ret) types created in pass one, so
    /// body inference reuses the very same variables the signature exported.
    pub(crate) fn_sigs: HashMap<String, (Vec<Type>, Type)>,
    /// Expansive calls returning a handler closure allocate one shared state.
    /// Their result cannot quantify a fresh callable ABI at each use.
    handler_factories: HashSet<String>,
    /// Every lambda's inferred function type, keyed by its source position —
    /// resolved and published to the backend by [`infer_program`].
    pub(crate) lambda_tys: Vec<(Site, Type)>,
    /// Every match-arm pattern binder's and lambda parameter's inferred type.
    /// Implements [LSP-HOVER-BINDERS]
    pub(crate) binder_tys: crate::binders::Binders,
    /// Every `let` binding's inferred type, keyed by source position and name,
    /// so editor hover and codegen never confuse distinct bindings that share a
    /// synthetic position (#662). Implements [LSP-HOVER-VARIABLES]
    let_tys: Vec<(Site, String, Type)>,
    /// File-scope `let` binding types keyed by `(linkage name, source position)`
    /// so multi-file hoisted constants sharing a `(line, column)` (#509) AND
    /// sibling file-scope lambda locals sharing a short name never collide.
    top_level_let_tys: Vec<(crate::info::TopLevelLetKey, Type)>,
    /// Every list literal's inferred `List<T>`, keyed by the literal's source
    /// position. An empty literal carries no element the backend can read a
    /// representation from, so this table is its only source of one. Resolved
    /// and published by [`infer_program`].
    pub(crate) list_tys: Vec<(Site, Type)>,
    /// Each type arm over an erased `any` that names a type parameter, keyed
    /// by its annotation ([TYPE-ANY-REIFIED]).
    pub(crate) arm_tys: Vec<(Site, Type)>,
    /// Fresh substitutions at value uses, retained for the effect proof.
    pub(crate) instantiations: HashMap<usize, HashMap<VarId, Type>>,
    /// The variables that a `let` generalizes, each with the address of its
    /// initializer: the uses of a `let` share one value.
    pub(crate) let_vars: HashMap<VarId, usize>,
    /// Dotted call identity: a field name, or receiver-first function dispatch.
    pub(crate) methods: crate::methods::Targets,
    /// Deferred dotted call sites resolved at one or more instantiations:
    /// `true` if any instantiation used the UFCS fallback function, `false` if all resolved to a field.
    pub(crate) resolved_deferred_methods: HashMap<usize, bool>,
    /// Explicit applications have stable source positions for backend cloning.
    pub(crate) application_tys: Vec<(Position, HashMap<VarId, Type>)>,
    /// Concrete arguments passed to representation-sensitive built-ins. These
    /// are validated after inference so a variable constrained later in the
    /// same body is checked at its final type.
    /// Reordering or removing entries clears `field_uses_prefix`.
    pub(crate) builtin_uses: Vec<(String, Type)>,
    /// Already-ground non-resolvable obligations retired out of `builtin_uses`
    /// so generalization and field resolution never re-scan them ([ANALYZER-PERF-INFER]).
    pub(crate) ground_uses: Vec<(String, Type)>,
    /// Bound slot count and number of pending uses already checked for fields.
    pub(crate) field_uses_prefix: Option<(usize, usize)>,
    /// Leading `builtin_uses` count already indexed into `pending_fields`.
    pub(crate) field_uses_scanned: usize,
    /// Indices into `builtin_uses` of currently unresolved field/method/index relations.
    pub(crate) pending_fields: Vec<usize>,
    /// Declared types whose fields only their own module may read; keyed by
    /// linkage name, so [`osprey_ast::symbol::encloses`] decides membership.
    /// Implements [MODULES-OPAQUE-TYPES].
    pub(crate) opaque_types: HashSet<String>,
    /// Linkage name of the top-level function being checked — the lexical home
    /// a field obligation records, so a generic accessor exported by a module
    /// keeps its access rights when the obligation travels to a client's call.
    /// Empty outside any function (the entry prologue).
    pub(crate) site: String,
    /// The function each located arithmetic obligation was written in. An
    /// obligation is settled long after its function, and whether its operand
    /// may be read through an opaque alias depends on where the operator is.
    pub(crate) use_sites: HashMap<String, String>,
    /// Generalized constraints remain part of each source binding's contract.
    scheme_obligations: HashMap<String, Vec<(String, Type)>>,
    /// Every discarded value, where it was written, and whether the author said
    /// so with `let _ =`. Validated after inference. Implements [BLOCK-DISCARD].
    discards: Vec<Discard>,
    pub(crate) pattern_arm: Option<Position>,
    pub(crate) failure_binders: Vec<(Position, String, Type)>,
    pub(crate) result_patterns: HashSet<usize>,
    /// Pattern nodes bound against an erased `any` scrutinee at any nesting depth.
    pub(crate) erased_patterns: HashSet<usize>,
    /// The built-in function names — user code may not redefine these.
    builtins: HashSet<String>,
    /// Source mutation boundaries were already checked before static discharge.
    /// Rewritten static arms may now be closure bodies; their assignments still
    /// require mutable bindings and matching value types.
    source_contracts_validated: bool,
    /// The enclosing handler arms, innermost last. A control arm binds the
    /// continuation `resume` invokes; a value arm binds none and hides any
    /// outer one. Presence also marks the arm's mutation scope.
    /// Implements [EFFECTS-RESUME].
    pub(crate) resume_ctx: Vec<ResumeSite>,
    /// The capability whose own `handle E as cap` handler is checked next;
    /// any other handle of a capability is refused ([EFFECTS-INSTANCE]).
    pub(crate) sanctioned_region: Option<String>,
    /// Values that must not hold a capability, checked once resolved.
    pub(crate) escapes: Vec<crate::capability_escape::EscapeSite>,
    /// Declared `extern fn` names, used to reject capability-carrying C callbacks.
    pub(crate) extern_fns: HashSet<String>,
    /// Each top-level function's parameters that let a capability escape
    /// its `handle` ([EFFECTS-INSTANCE]).
    pub(crate) escaping_params: crate::capability_escape_params::EscapingParams,
    /// Stack of in-scope effect instantiations — one entry per enclosing
    /// `handle` body or declared effect-row entry — resolved innermost-first
    /// by `perform` sites, matching the runtime's innermost-wins handler
    /// stack. Implements [EFFECTS-GENERIC-INSTANTIATION].
    pub(crate) handler_scopes: Vec<EffectScope>,
    /// Every `perform` site's instantiated operation signature and effect
    /// type arguments, keyed by its source position — resolved and published
    /// for the code generator.
    pub(crate) perform_tys: Vec<(Position, crate::info::OpType, Vec<Type>)>,
    /// A perform site's effect arguments inferred independently from its
    /// declared function row. This keeps a wrong row contract from laundering
    /// the operation's actual instantiation in the static effect proof.
    pub(crate) perform_actual_tys: Vec<(Position, Vec<Type>)>,
    /// Every `handle` site's instantiated effect type arguments and operation
    /// signatures, keyed by its source position — resolved and published for
    /// the code generator.
    pub(crate) handler_tys: Vec<(Position, crate::info::HandlerSite)>,
    /// Every `perform`, `handler` and `mask` site that names a capability
    /// rather than an effect: its position, the capability's effect and its
    /// identity. Implements [EFFECTS-INSTANCE].
    pub(crate) capability_sites: Vec<(Position, String, Type)>,
    /// Function name → its declared type parameters bound to fresh inference
    /// variables (empty for undeclared). Implements [TYPE-GENERICS-FN].
    fn_typarams: HashMap<String, HashMap<String, Type>>,
    /// Explicit function-row arguments after record/alias resolution. The
    /// effect checker compares these with inferred request identities.
    declared_effect_rows: HashMap<(u32, u32), Vec<Option<Vec<Type>>>>,
    /// The type parameters of the function whose body is currently being
    /// inferred, so annotations inside the body (explicit construction-site
    /// type arguments) resolve the binder's variables, not nominal names.
    pub(crate) current_fn_typarams: HashMap<String, Type>,
    /// The top-level function whose body is currently being inferred, so a
    /// position-keyed type is recorded under the copy it belongs to
    /// ([`crate::info::SiteTable`]).
    pub(crate) current_fn: Option<String>,
    /// Whether an arithmetic site with two unconstrained operands may still
    /// leave its overload open ([`Checker::deferred_arith`]). Cleared for the
    /// resolution pass, which re-enters the same selection to settle every
    /// pending site against its operands' final types.
    pub(crate) defer_arith: bool,
    /// The source position of the expression currently being inferred — the
    /// innermost enclosing expression that carries one. Unify failures record
    /// it, so a "do not match" diagnostic names the expression that failed
    /// instead of the file alone.
    pub(crate) expr_position: Option<Position>,
}

/// What `resume` finds in the innermost enclosing handler arm.
#[derive(Clone)]
pub(crate) enum ResumeSite {
    /// A control arm: `resume` delivers the operation's result and the
    /// expression evaluates to the handler's answer.
    Control { op_ret: Type, answer: Type },
    /// A value arm supplies the operation's result by returning it, so it
    /// owns no continuation to invoke.
    Value { effect: String, operation: String },
}

impl ResumeSite {
    /// Why `resume` is refused at this site (`None` when the site is not
    /// an arm at all). Implements [EFFECTS-RESUME].
    pub(crate) fn refusal(site: Option<&Self>) -> String {
        match site {
            Some(Self::Value { effect, operation }) => format!(
                "handler arm `{effect}.{operation}` cannot `resume`: `{operation}` is a value operation, so its arm supplies the operation's result and owns no continuation; `resume` requires the continuation of a control operation arm, so declare `{operation}` `control` to take it"
            ),
            _ => "`resume` works only directly inside a control operation arm, and none is live here. Move it into the arm itself: top-level code, a lambda body and a `spawn` body run elsewhere, so they cannot resume."
                .to_owned(),
        }
    }
}
