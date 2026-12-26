//! Resolved type information published for the code generator. Type inference
//! runs to completion; the resulting concrete signatures, record layouts and
//! union tags are then frozen into the plain, substitution-free tables below
//! so the backend can drive codegen off real types instead of guessing `i64`.

use crate::ty::{names, Type, VarId};
use std::collections::HashMap;
use std::sync::Arc;

mod constraints;
mod shared;

pub use shared::{Named, Table, Typed};

/// Closed-program requirements on full application, separate from written row bounds.
/// Unknown callback effects are never represented as an empty proven row.
/// Implements [LSP-EFFECT-REQUIREMENTS].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EffectRequirements {
    /// Sorted operation identities, including generic effect instances.
    pub operations: Vec<String>,
    /// Host operations tracked separately from algebraic operations.
    pub runtime_builtins: Vec<String>,
    /// Symbolic callback uses or unresolved dynamic calls remain in the summary.
    pub unresolved_callbacks: bool,
    /// Some operation instances retain unsolved type arguments.
    pub unresolved_instances: bool,
}

/// The declared shape of a record/variant constructor: ordered `(field, type)`
/// pairs written as type names (`int`, `string`, `Point`, …) plus its owning
/// type. Field type strings are kept verbatim so the backend maps them to its
/// own LLVM type lattice.
#[derive(Debug, Clone)]
pub struct CtorLayout {
    /// The type this constructor builds (`Point` for a record, `Shape` for a
    /// union variant).
    pub owner: String,
    /// Whether the owner is a single-variant record (vs. a union variant).
    pub owner_is_record: bool,
    /// The owner's declared type parameters (`["T"]` for `Generic<T>`), so the
    /// backend can tell a generic field (`data: T`) — whose concrete LLVM type
    /// is fixed per construction — from a nominal one (`origin: Point`).
    pub type_params: Vec<String>,
    /// Ordered `(field name, resolved field type)` — a generic field
    /// (`data: T`) resolves to a [`Type::Var`], which the backend lowers to its
    /// uniform boxed representation.
    pub fields: Vec<(String, Type)>,
}

impl CtorLayout {
    /// Whether the field types retain every declared argument, including arguments in nested types.
    #[must_use]
    pub fn carries_all_parameters(&self) -> bool {
        fields_carry_parameters(self.fields.iter().map(|(_, ty)| ty), self.type_params.len())
    }
}

pub(crate) fn fields_carry_parameters<'a>(
    fields: impl Iterator<Item = &'a Type>,
    count: usize,
) -> bool {
    let mut used = std::collections::BTreeSet::new();
    for ty in fields {
        drop(crate::ty::map_type_vars(ty, &mut |var| {
            let _ = used.insert(var);
            Type::Var(var)
        }));
    }
    used.len() == count
}

/// One effect operation's resolved signature.
#[derive(Debug, Clone, PartialEq)]
pub struct OpType {
    /// Parameter types, in declaration order.
    pub params: Vec<Type>,
    /// The operation's return type.
    pub ret: Type,
    /// The DECLARED mode. A value operation's arm returns `ret`; a `control`
    /// operation's arm returns the handler's answer and owns the continuation.
    /// Carried on the resolved signature so the checker and the backend read
    /// one source of truth. Implements [EFFECTS-HANDLER-ARMS].
    pub mode: osprey_ast::OperationMode,
}

/// Key for a file-scope `let` binding: linkage name paired with its source
/// `(line, column)` when known.
pub(crate) type TopLevelLetKey = (String, Option<(u32, u32)>);

/// Everything the code generator needs from inference: per-function signatures
/// (fully resolved against the final substitution), constructor layouts and
/// union memberships.
#[derive(Debug, Clone, Default)]
pub struct ProgramTypes {
    /// Arms that catch a failure without naming it ([ERR-MATCH]).
    pub(crate) implicit_failures: Arc<[crate::TypeWarning]>,
    pub(crate) failure_binders: Arc<std::collections::HashSet<((u32, u32), String)>>,
    /// Checked signal metadata at source callee identities, before discharge.
    pub(crate) signal_queries: Arc<HashMap<usize, EffectRequirements>>,
    /// Function/extern name → (resolved parameter types, resolved return type).
    pub functions: Named<(Vec<Type>, Type)>,
    /// Qualified function name → the same requirements used by entry checking.
    pub function_effects: Arc<HashMap<String, EffectRequirements>>,
    /// Constructor name → its record/variant layout.
    pub ctors: Arc<HashMap<String, CtorLayout>>,
    /// Union type name → ordered variant constructor names (tag order).
    pub unions: Arc<HashMap<String, Vec<String>>>,
    /// Effect name → operation name → resolved signature.
    pub effects: Arc<HashMap<String, HashMap<String, OpType>>>,
    /// Lambda source position → its resolved function type, so the backend
    /// lowers every lambda from inferred types, not guesses.
    pub(crate) lambdas: SiteTable,
    /// `let` binding source position → its resolved runtime representation.
    pub(crate) lets: SiteTable,
    /// File-scope `let` binding `(name, position)` → its resolved runtime
    /// representation (#509), distinguishing both cross-file constants sharing
    /// a line/column and sibling file-scope lambdas sharing a local name.
    pub(crate) top_level_lets: Arc<HashMap<TopLevelLetKey, Type>>,
    /// Original binding types, shared unchanged by backend specialization and layout conversion.
    pub(crate) source_lets: Arc<SiteTable>,
    /// Pattern binder and lambda parameter types. Implements [LSP-HOVER-BINDERS].
    pub(crate) binders: Arc<crate::binders::Binders>,
    /// Each list literal's resolved `List<T>`, keyed by its source position.
    /// The backend reads it when the literal itself cannot supply an element
    /// representation — i.e. when it is empty.
    pub(crate) lists: SiteTable,
    /// A type arm that names a type parameter → the type it tests, keyed by
    /// its annotation. Specializing a generic call makes it complete
    /// ([TYPE-ANY-REIFIED]).
    pub(crate) arms: SiteTable,
    /// `perform` site position `(line, column)` → the operation signature and
    /// effect type arguments instantiated at that site, so the backend can
    /// box/unbox erased generic operation slots against the site's concrete
    /// types and key the runtime handler lookup by instantiation. Implements
    /// [EFFECTS-GENERIC-INSTANTIATION].
    pub performs: Arc<HashMap<(u32, u32), PerformSite>>,
    /// `handle` site position `(line, column)` → the effect type arguments
    /// and each operation's signature instantiated at that site (the
    /// handler-arm view of the same instantiation data). Implements
    /// [EFFECTS-GENERIC-INSTANTIATION].
    pub handler_ops: Arc<HashMap<(u32, u32), HandlerSite>>,
    /// `perform`/`handler`/`mask` sites naming a capability: position → the
    /// capability's effect. The capability's runtime identity is the value
    /// bound to the written name. Implements [EFFECTS-INSTANCE].
    pub capabilities: Arc<HashMap<(u32, u32), String>>,
    /// Explicit call substitutions, applied while specializing generic bodies.
    pub applications: crate::SiteApplications,
    /// Binder identity is part of the contract even when its spelling is omitted.
    pub(crate) declared_params: Named<HashMap<String, Type>>,
    pub(crate) call_bindings: Arc<HashMap<usize, HashMap<VarId, Type>>>,
    pub(crate) methods: Arc<crate::methods::Targets>,
    pub(crate) resolved_deferred_methods: Arc<HashMap<usize, bool>>,
    /// Generalized source-binding constraints compared by annotation diagnostics.
    pub(crate) obligations: Arc<HashMap<String, Vec<(String, Type)>>>,
}

/// One `perform` site's resolved instantiation.
#[derive(Debug, Clone, PartialEq)]
pub struct PerformSite {
    /// The performed operation's instantiated signature.
    pub op: OpType,
    /// The effect's resolved type arguments at this site.
    pub effect_args: Vec<Type>,
}

/// One `handle` site's resolved instantiation.
#[derive(Debug, Clone, PartialEq)]
pub struct HandlerSite {
    /// Checked value of the handled body before any return clause, absent for a mask.
    pub body: Option<Type>,
    /// Checked answer shared by the return clause and control arms, absent for a mask.
    pub answer: Option<Type>,
    /// The effect's resolved type arguments at this site.
    pub effect_args: Vec<Type>,
    /// Operation name → its instantiated signature.
    pub ops: HashMap<String, OpType>,
}

impl ProgramTypes {
    /// Classify a named record for C struct-by-value FFI ([FFI-STRUCT-VALUE]).
    ///
    /// # Errors
    /// Returns [`crate::numeric::ffi::FfiRecordError`] when `name` is a record
    /// that cannot cross C FFI by value.
    pub fn ffi_record_fields(
        &self,
        name: &str,
    ) -> Result<
        Option<Vec<(String, crate::numeric::ffi::FfiFieldKind)>>,
        crate::numeric::ffi::FfiRecordError,
    > {
        crate::numeric::ffi::classify_ffi_record(name, &|record| self.ffi_descriptor(record))
    }

    /// Ordered fields for C value and memory declarations after type checking.
    #[must_use]
    pub fn ffi_descriptor(&self, name: &str) -> Option<crate::numeric::ffi::RecordDescriptor> {
        let layout = self.ctors.get(name).filter(|c| c.owner_is_record)?;
        Some(crate::numeric::ffi::RecordDescriptor {
            is_generic: !layout.type_params.is_empty(),
            is_opaque: false,
            fields: layout.fields.clone(),
        })
    }

    /// Instantiate a declared record's layout; nominal arguments remain available on the input type.
    #[must_use]
    pub fn record_fields(&self, ty: &Type) -> Option<std::collections::BTreeMap<String, Type>> {
        let Type::Con { name, .. } = ty else {
            return None;
        };
        let layout = self
            .ctors
            .get(name)
            .filter(|layout| layout.owner_is_record)?;
        layout
            .fields
            .iter()
            .map(|(field, _)| Some((field.clone(), self.field_type(ty, field)?)))
            .collect()
    }

    /// The type a written annotation names, in the one canonical form a
    /// runtime type tag is keyed by ([TYPE-ANY-REIFIED]).
    #[must_use]
    pub fn annotation_type(&self, annotation: &osprey_ast::TypeExpr) -> Type {
        self.canonical_type(Self::written_type(annotation))
    }

    /// The type an annotation names, exactly as it is written: a generic
    /// type keeps the arguments it was given, even none ([TYPE-ANY-FAMILY]).
    #[must_use]
    pub fn written_type(annotation: &osprey_ast::TypeExpr) -> Type {
        crate::convert::type_expr_to_type(annotation, &HashMap::new())
    }

    /// `ty` in the canonical form a runtime type tag is keyed by: every
    /// declared record spelled by its fields, at every depth.
    #[must_use]
    pub fn canonical_type(&self, ty: Type) -> Type {
        self.source_binding_type(ty)
    }

    pub(crate) fn source_binding_type(&self, ty: Type) -> Type {
        let ty = self.source_binding_arguments(ty);
        let fields = match &ty {
            Type::Con { name, .. }
                if self
                    .ctors
                    .get(name)
                    .is_some_and(CtorLayout::carries_all_parameters) =>
            {
                self.record_fields(&ty)
            }
            _ => None,
        };
        match (fields, ty) {
            (Some(fields), Type::Con { name, .. }) => Type::Record { name, fields },
            (_, ty) => ty,
        }
    }

    fn source_binding_arguments(&self, ty: Type) -> Type {
        let nested = |types: Vec<Type>| {
            types
                .into_iter()
                .map(|ty| self.source_binding_type(ty))
                .collect()
        };
        match ty {
            Type::Con { name, args } => Type::con(name, nested(args)),
            Type::Fun { params, ret } => Type::fun(nested(params), self.source_binding_type(*ret)),
            Type::Union { name, variants } => Type::Union {
                name,
                variants: nested(variants),
            },
            ty => ty,
        }
    }

    /// Instantiate a record field against the actual generic type arguments.
    #[must_use]
    pub fn field_type(&self, record: &Type, field: &str) -> Option<Type> {
        match record {
            Type::Record { fields, .. } => fields.get(field).cloned(),
            Type::Con { name, args } => {
                let layout = self.ctors.get(name)?;
                let (_, ty) = layout.fields.iter().find(|(name, _)| name == field)?;
                let bindings = args
                    .iter()
                    .enumerate()
                    .filter_map(|(i, ty)| u32::try_from(i).ok().map(|i| (i, ty.clone())))
                    .collect();
                Some(crate::env::subst_vars(ty, &bindings))
            }
            _ => None,
        }
    }

    /// Resolve a named callee's signature against this application's binders.
    #[must_use]
    pub fn application_type(&self, position: Option<osprey_ast::Position>, ty: &Type) -> Type {
        position
            .and_then(|p| self.applications.get(&(p.line, p.column)))
            .map_or_else(
                || ty.clone(),
                |bindings| crate::env::subst_vars(ty, &bindings),
            )
    }

    /// Attach inferred applications to a backend copy of the source program.
    /// The source AST and its diagnostic positions remain unchanged.
    pub fn elaborate_calls(&mut self, program: &osprey_ast::Program) -> osprey_ast::Program {
        crate::applications::elaborate(program, self)
    }

    /// Specialize one callee's metadata without fixing other generic bodies.
    /// Expanded call bindings can mention their variables too, but each body
    /// needs its own instantiation. Implements [TYPE-GENERICS-APPLY].
    #[must_use]
    pub fn specialized(&self, bindings: &HashMap<VarId, Type>, function: Option<&str>) -> Self {
        let mut result = self.clone();
        match function {
            Some(name) => result.functions.specialize_one(name, bindings),
            None => result.functions.specialize(bindings),
        }
        for table in [&mut result.lambdas, &mut result.lets, &mut result.lists] {
            table.specialize(function, bindings);
        }
        result.arms.specialize(function, bindings);
        shared::specialize_sites(&mut result.performs, bindings);
        shared::specialize_sites(&mut result.handler_ops, bindings);
        result.applications = self.applications.specialized(bindings);
        result.declared_params.specialize(bindings);
        result
    }

    /// The resolved return type of a named function, if known.
    #[must_use]
    pub fn return_type(&self, name: &str) -> Option<&Type> {
        self.functions.get(name).map(|(_, ret)| ret)
    }

    /// The resolved parameter types of a named function, if known.
    #[must_use]
    pub fn param_types(&self, name: &str) -> Option<&[Type]> {
        self.functions.get(name).map(|(p, _)| p.as_slice())
    }

    /// The resolved function type of the lambda written at `position` inside
    /// top-level function `function` (`None` at file scope or when unknown).
    #[must_use]
    pub fn lambda_type(
        &self,
        function: Option<&str>,
        position: Option<osprey_ast::Position>,
    ) -> Option<&Type> {
        self.lambdas.get(function, position)
    }

    /// The runtime representation of a `let` binding inside top-level `function`.
    /// Reader views use [`Self::source_let_type`] to retain nominal arguments.
    #[must_use]
    pub fn let_type(
        &self,
        function: Option<&str>,
        position: Option<osprey_ast::Position>,
    ) -> Option<&Type> {
        self.lets.get(function, position)
    }

    /// Like [`Self::let_type`], preferring `(name, position)` at file scope
    /// (`function.is_none()`) and matching the binding's name within a function
    /// so synthetic desugared bindings sharing a source position (#662) and
    /// cross-file hoisted constants (#509) never overwrite each other.
    #[must_use]
    pub fn let_type_named(
        &self,
        function: Option<&str>,
        name: &str,
        position: Option<osprey_ast::Position>,
    ) -> Option<&Type> {
        if function.is_none() {
            let pos_key = position.map(|p| (p.line, p.column));
            if let Some(ty) = self
                .top_level_lets
                .get(&(name.to_owned(), pos_key))
                .or_else(|| self.top_level_lets.get(&(name.to_owned(), None)))
            {
                return Some(ty);
            }
        }
        self.lets.get_named(function, name, position)
    }

    /// A binding's original inferred type, unchanged by backend specialization or layout conversion.
    /// Implements [LSP-HOVER-VARIABLES].
    #[must_use]
    pub fn source_let_type(
        &self,
        function: Option<&str>,
        position: Option<osprey_ast::Position>,
    ) -> Option<&Type> {
        self.source_lets.get(function, position)
    }

    /// The resolved element type of the list literal written at `position`
    /// inside top-level function `function`, when inference pinned it to
    /// something concrete. This is how an EMPTY literal still reaches the
    /// backend with an element representation ([GPU-BUFFER-ELEM]).
    #[must_use]
    pub fn list_elem_type(
        &self,
        function: Option<&str>,
        position: Option<osprey_ast::Position>,
    ) -> Option<&Type> {
        self.lists.get(function, position).and_then(|ty| match ty {
            Type::Con { name, args } if name == names::LIST => args.first(),
            _ => None,
        })
    }
}

/// Inferred types keyed by source position, one entry per enclosing top-level
/// function. Static discharge copies a function body once per handler region
/// ([STAGE-POLY]), so two copies share every position and only the function
/// each landed in tells a `List<float>` binding from a `GpuBuffer<float>` one.
/// A lookup names the function being lowered; a position recorded under no
/// matching function (an inlined generic body) answers with the last entry,
/// which is what a flat position map always did.
#[derive(Debug, Clone, Default)]
pub(crate) struct SiteTable {
    entries: Table<(u32, u32), Recorded>,
}

/// One recorded entry: enclosing function, optional binding name, resolved type.
type Entry = (Option<String>, Option<String>, Type);

/// Every entry recorded at one position.
pub(crate) type Recorded = Arc<[Entry]>;

impl SiteTable {
    fn specialize(&mut self, function: Option<&str>, bindings: &HashMap<VarId, Type>) {
        let bound = |var| bindings.contains_key(&var);
        let moves = |(owner, _, ty): &Entry| {
            function.is_none_or(|f| owner.as_deref() == Some(f))
                && crate::ty::any_type_var(ty, &bound)
        };
        self.entries.specialize_with(bindings, |recorded| {
            let mut copy = recorded.iter().any(moves).then(|| Arc::clone(recorded))?;
            for entry in Arc::make_mut(&mut copy)
                .iter_mut()
                .filter(|entry| moves(entry))
            {
                entry.2 = crate::env::subst_vars(&entry.2, bindings);
            }
            Some(copy)
        });
    }

    pub(crate) fn insert(&mut self, function: Option<&str>, position: (u32, u32), ty: Type) {
        self.insert_named(function, None, position, ty);
    }

    pub(crate) fn insert_named(
        &mut self,
        function: Option<&str>,
        name: Option<&str>,
        position: (u32, u32),
        ty: Type,
    ) {
        let recorded = self.entries.entries_mut().entry(position).or_default();
        if let Some(slot) = Arc::make_mut(recorded)
            .iter_mut()
            .find(|(owner, binding, _)| owner.as_deref() == function && binding.as_deref() == name)
        {
            slot.2 = ty;
        } else {
            *recorded = recorded
                .iter()
                .cloned()
                .chain([(function.map(str::to_owned), name.map(str::to_owned), ty)])
                .collect();
        }
    }

    /// The type recorded at `position` for `function`, else the last one
    /// recorded there.
    #[must_use]
    pub(crate) fn get(
        &self,
        function: Option<&str>,
        position: Option<osprey_ast::Position>,
    ) -> Option<&Type> {
        let recorded = self.entries.get(&(position?.line, position?.column))?;
        recorded
            .iter()
            .find(|(owner, _, _)| owner.as_deref() == function)
            .or_else(|| recorded.last())
            .map(|(_, _, ty)| ty)
    }

    /// Like [`Self::get`], matching the binding's name before falling back so
    /// distinct bindings that share a synthetic position never alias (#662).
    #[must_use]
    pub(crate) fn get_named(
        &self,
        function: Option<&str>,
        name: &str,
        position: Option<osprey_ast::Position>,
    ) -> Option<&Type> {
        let recorded = self.entries.get(&(position?.line, position?.column))?;
        recorded
            .iter()
            .find(|(owner, binding, _)| {
                owner.as_deref() == function && binding.as_deref() == Some(name)
            })
            .or_else(|| {
                recorded
                    .iter()
                    .find(|(_, binding, _)| binding.as_deref() == Some(name))
            })
            .or_else(|| {
                recorded
                    .iter()
                    .find(|(owner, _, _)| owner.as_deref() == function)
            })
            .or_else(|| recorded.last())
            .map(|(_, _, ty)| ty)
    }

    /// Whether nothing was recorded.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.entries.iter().next().is_none()
    }

    /// Every recorded type, in no particular order.
    #[cfg(test)]
    pub(crate) fn values(&self) -> impl Iterator<Item = &Type> {
        self.iter().map(|(_, ty)| ty)
    }

    pub(crate) fn values_mut(&mut self) -> impl Iterator<Item = &mut Type> {
        self.entries
            .entries_mut()
            .values_mut()
            .flat_map(|recorded| Arc::make_mut(recorded).iter_mut())
            .map(|(_, _, ty)| ty)
    }

    /// Every entry as its position and type; a position copied into several
    /// functions appears once per copy.
    pub(crate) fn iter(&self) -> impl Iterator<Item = (&(u32, u32), &Type)> {
        self.entries
            .iter()
            .flat_map(|(position, recorded)| recorded.iter().map(move |(_, _, ty)| (position, ty)))
    }
}

#[cfg(test)]
mod site_table_tests {
    use super::{SiteTable, Type};
    use osprey_ast::Position;

    const SHARED: (u32, u32) = (7, 4);

    fn at(position: (u32, u32)) -> Position {
        Position {
            line: position.0,
            column: position.1,
        }
    }

    /// Two specializations of one function share every source position; each
    /// reads back its own type, and a reader naming neither gets the last one.
    #[test]
    fn one_position_holds_one_type_per_enclosing_function() {
        let mut table = SiteTable::default();
        table.insert(Some("run__stage1"), SHARED, Type::list(Type::float()));
        table.insert(Some("run__stage5"), SHARED, Type::prim("GpuBuffer"));
        assert_eq!(
            table.get(Some("run__stage1"), Some(at(SHARED))),
            Some(&Type::list(Type::float()))
        );
        assert_eq!(
            table.get(Some("run__stage5"), Some(at(SHARED))),
            Some(&Type::prim("GpuBuffer"))
        );
        assert_eq!(
            table.get(None, Some(at(SHARED))),
            Some(&Type::prim("GpuBuffer"))
        );
        assert_eq!(
            table.get(Some("other"), Some(at(SHARED))),
            Some(&Type::prim("GpuBuffer"))
        );
        assert_eq!(table.get(Some("run__stage1"), Some(at((1, 1)))), None);
        assert_eq!(table.get(Some("run__stage1"), None), None);
        assert_eq!(table.iter().count(), 2);
    }

    /// Re-recording a site for the same function replaces its type instead of
    /// adding a second entry.
    #[test]
    fn re_recording_a_site_replaces_its_type() {
        let mut table = SiteTable::default();
        table.insert(None, SHARED, Type::int());
        table.insert(None, SHARED, Type::float());
        assert_eq!(table.get(None, Some(at(SHARED))), Some(&Type::float()));
        assert_eq!(table.values().count(), 1);
        assert!(!table.is_empty());
    }

    /// `let_type_named` disambiguates both cross-file hoisted constants sharing
    /// a position (#509) and sibling file-scope bindings sharing a short name.
    #[test]
    fn top_level_let_lookup_distinguishes_name_and_position() {
        let mut map = super::HashMap::new();
        drop(map.insert(("M1::c".to_owned(), Some((1, 0))), Type::int()));
        drop(map.insert(("M2::c".to_owned(), Some((1, 0))), Type::string()));
        drop(map.insert(("a".to_owned(), Some((10, 4))), Type::list(Type::int())));
        drop(map.insert(("a".to_owned(), Some((20, 4))), Type::prim("any")));
        let info = super::ProgramTypes {
            top_level_lets: map.into(),
            ..super::ProgramTypes::default()
        };
        assert_eq!(
            info.let_type_named(None, "M1::c", Some(at((1, 0)))),
            Some(&Type::int())
        );
        assert_eq!(
            info.let_type_named(None, "M2::c", Some(at((1, 0)))),
            Some(&Type::string())
        );
        assert_eq!(
            info.let_type_named(None, "a", Some(at((10, 4)))),
            Some(&Type::list(Type::int()))
        );
        assert_eq!(
            info.let_type_named(None, "a", Some(at((20, 4)))),
            Some(&Type::prim("any"))
        );
    }

    /// Two synthetic `let` bindings inside the same function sharing a source
    /// position keep their own types under `let_type_named` (#662).
    #[test]
    fn function_let_lookup_distinguishes_name_at_shared_position() {
        let mut lets = SiteTable::default();
        lets.insert_named(
            Some("Store_run"),
            Some("__store"),
            SHARED,
            Type::list(Type::int()),
        );
        lets.insert_named(Some("Store_run"), Some("__id"), SHARED, Type::int());
        let info = super::ProgramTypes {
            lets,
            ..super::ProgramTypes::default()
        };
        assert_eq!(
            info.let_type_named(Some("Store_run"), "__store", Some(at(SHARED))),
            Some(&Type::list(Type::int()))
        );
        assert_eq!(
            info.let_type_named(Some("Store_run"), "__id", Some(at(SHARED))),
            Some(&Type::int())
        );
    }
}
