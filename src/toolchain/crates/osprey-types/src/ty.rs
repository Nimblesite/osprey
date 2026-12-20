//! The Osprey type language — the representation every stage of the checker
//! operates on.
//!
//! A single `Type` enum models every type. Following the standard
//! Hindley-Milner representation, primitives, nullary nominals and generics
//! collapse into one *type-constructor application* (`Con`) — smaller than a
//! per-category split, and exactly what unification operates on — while
//! exhaustive matches over the enum give compiler-enforced totality. Rendered
//! spellings are the language's canonical ones, so inferred types print
//! exactly as they appear in source and diagnostics.

use std::collections::{BTreeMap, HashMap};
use std::fmt;

/// Identifier for an inference type variable.
pub type VarId = u32;

/// The language's canonical type-constructor names. The type checker, builtins
/// table, and codegen all agree on these exact strings.
pub mod names {
    /// The 64-bit integer primitive.
    pub const INT: &str = "int";
    /// The floating-point primitive.
    pub const FLOAT: &str = "float";
    /// The string primitive.
    pub const STRING: &str = "string";
    /// The boolean primitive.
    pub const BOOL: &str = "bool";
    /// The erased compatibility type that unifies with every value [TYPE-ANY].
    pub const ANY: &str = "any";
    /// The name an arm over `any` tests for a function of any signature
    /// ([TYPE-ANY-FAMILY]). A declared type of the same name takes it.
    pub const FUNCTION: &str = "Function";
    /// The unit type, returned by expressions with no meaningful value.
    pub const UNIT: &str = "Unit";
    /// The bottom type of expressions that cannot return a value.
    pub const NEVER: &str = "never";
    /// The `Option<value>` sum type ([ERR-RESULT]).
    pub(crate) const OPTION: &str = "Option";
    /// `Option`'s present-variant constructor (`Some { value }`).
    pub const SOME: &str = "Some";
    /// `Option`'s absent-variant constructor (`None`).
    pub const NONE: &str = "None";
    /// The `Result<ok, err>` sum type.
    pub const RESULT: &str = "Result";
    /// `Result`'s ok-variant constructor (`Success { value }`).
    pub(crate) const SUCCESS: &str = "Success";
    /// `Result`'s error-variant constructor (`Error { message: error }`).
    pub const ERROR: &str = "Error";
    /// The record a failed list read holds: `{ index, length }`
    /// ([BUILTIN-LIST-GET]).
    pub const INDEX_OUT_OF_BOUNDS: &str = "IndexOutOfBounds";
    /// Which arithmetic operation faulted (`Overflow | DivideByZero | RemainderByZero`)
    /// ([ARITH-EFFECT-OPS]).
    pub const ARITH_KIND: &str = "ArithKind";
    /// The record a checked arithmetic or `try` failure holds: `{ kind: ArithKind }`
    /// ([ARITH-EFFECT-OPS]).
    pub const ARITH_FAULT: &str = "ArithFault";
    /// The `Overflow` case of [`ARITH_KIND`] ([ARITH-EFFECT-OPS]).
    pub const ARITH_OVERFLOW: &str = "Overflow";
    /// The `DivideByZero` case of [`ARITH_KIND`] ([ARITH-EFFECT-OPS]).
    pub const ARITH_DIVIDE_BY_ZERO: &str = "DivideByZero";
    /// The `RemainderByZero` case of [`ARITH_KIND`] ([ARITH-EFFECT-OPS]).
    pub const ARITH_REMAINDER_BY_ZERO: &str = "RemainderByZero";
    /// The `List<elem>` collection type.
    pub const LIST: &str = "List";
    /// The `Map<key, value>` collection type.
    pub const MAP: &str = "Map";
    /// The written name of a signal snapshot's structural record
    /// ([STAGE-SIGNALS-CACHE]).
    pub(crate) const SIGNAL_SNAPSHOT: &str = "SignalSnapshot";
    /// A fused range pipeline, materialized only while lowering iterator calls.
    pub const ITERATOR: &str = "Iterator";
    /// The lightweight concurrent execution context type.
    pub const FIBER: &str = "Fiber";
    /// The typed failure of a timed fiber ([ERR-DEADLINE]).
    pub const DEADLINE_EXCEEDED: &str = "DeadlineExceeded";
    /// The opaque authority `main(daemon: DaemonToken)` receives to start an
    /// untimed worker with `spawnDaemon(token)` ([ERR-MODEL-GAPS-DAEMON]).
    pub const DAEMON_TOKEN: &str = "DaemonToken";
    /// The inter-fiber message-passing channel type.
    pub const CHANNEL: &str = "Channel";
    /// The opaque foreign pointer type used for C interop.
    pub const PTR: &str = "Ptr";
    /// The dense scalar buffer for GPU computation [GPU-BUFFER]
    /// (docs/specs/runtime/0034-GPUComputation.md).
    pub const GPU_BUFFER: &str = "GpuBuffer";
    /// The GPU backend abort effect ([GPU-KERNEL-FAILURE]).
    pub const GPU_BACKEND: &str = "GpuBackend";
    /// The abort operation of [`GPU_BACKEND`] ([GPU-KERNEL-FAILURE]).
    pub const GPU_BACKEND_FAIL: &str = "fail";
    /// The typed failure record carried by [`GPU_BACKEND`] ([GPU-KERNEL-FAILURE]).
    pub const GPU_BACKEND_FAULT: &str = "GpuBackendFault";
    /// A capability identity created by `instance E`: `Capability<E, #site>`
    /// ([EFFECTS-INSTANCE]).
    pub const CAPABILITY: &str = "Capability";
}

/// A type in the Osprey type system.
#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    /// An inference variable, rendered `t<id>`.
    Var(VarId),
    /// A named constructor applied to zero+ arguments. Zero args ⇒ a
    /// primitive/nullary type (`int`, `Unit`); arguments make it generic
    /// (`List<t>`, `Result<t, e>`).
    Con {
        /// The constructor's name.
        name: String,
        /// The type arguments applied to the constructor.
        args: Vec<Type>,
    },
    /// A function `(p0, p1, ...) -> ret`.
    Fun {
        /// The parameter types, in order.
        params: Vec<Type>,
        /// The return type.
        ret: Box<Type>,
    },
    /// A structural record — equality is by field name+type, never field order:
    /// HM unification must accept two spellings of the same record regardless
    /// of the order their fields were written in.
    Record {
        /// The record's name.
        name: String,
        /// The record's fields, keyed by field name (order-independent).
        fields: BTreeMap<String, Type>,
    },
    /// A nominal sum type whose variants are nullary `Con`s or `Record`s.
    Union {
        /// The union's name.
        name: String,
        /// The union's variant types.
        variants: Vec<Type>,
    },
}

/// The nullary type constructors (`int`, `Unit`, …). Each is the same body
/// over a different name in [`names`], so they are enumerated as rows rather
/// than written out one identical function at a time.
macro_rules! prim_types {
    ($($(#[$doc:meta])* $vis:vis $name:ident = $konst:ident;)*) => {
        $(
            $(#[$doc])*
            #[must_use]
            $vis fn $name() -> Type {
                Type::prim(names::$konst)
            }
        )*
    };
}

/// The applied type constructors (`List<e>`, `Map<k, v>`, …): one row per
/// constructor, listing its argument names in order.
macro_rules! applied_types {
    ($($(#[$doc:meta])* $vis:vis $name:ident = $konst:ident($($arg:ident),+);)*) => {
        $(
            $(#[$doc])*
            #[must_use]
            $vis fn $name($($arg: Type),+) -> Type {
                Type::con(names::$konst, vec![$($arg),+])
            }
        )*
    };
}

impl Type {
    /// A constructor application, e.g. `Type::con("List", vec![Type::int()])`.
    pub fn con(name: impl Into<String>, args: Vec<Type>) -> Type {
        Type::Con {
            name: name.into(),
            args,
        }
    }
    /// A nullary named type (`int`, `Unit`, a bare user type).
    pub(crate) fn prim(name: impl Into<String>) -> Type {
        Type::con(name, Vec::new())
    }

    /// A worker running `value`, with a typed expiry result when timed.
    #[must_use]
    pub fn fiber(value: Type, timed: bool) -> Type {
        let element = if timed {
            Type::result(value, Type::prim(names::DEADLINE_EXCEEDED))
        } else {
            value
        };
        Type::con(names::FIBER, vec![element])
    }
    prim_types! {
        /// The `int` primitive type.
        pub(crate) int = INT;
        /// The `float` primitive type.
        pub(crate) float = FLOAT;
        /// The `string` primitive type.
        pub string = STRING;
        /// The `bool` primitive type.
        pub(crate) bool = BOOL;
        /// The `Unit` primitive type.
        pub unit = UNIT;
        /// The `any` top type.
        pub(crate) any = ANY;
        /// The opaque foreign-pointer type [FFI-PTR].
        #[cfg(test)]
        pub(crate) ptr = PTR;
    }

    /// A function type from the given parameters to the given return type.
    #[must_use]
    pub fn fun(params: Vec<Type>, ret: Type) -> Type {
        Type::Fun {
            params,
            ret: Box::new(ret),
        }
    }

    /// The record `signalSnapshot` and `signalRefresh` build:
    /// `{ dependencies: List<string>, revision: int, value }`. It is
    /// structural, so a record literal with these fields is one, and it is
    /// spelled `SignalSnapshot<T>` in a signature.
    #[must_use]
    pub(crate) fn signal_snapshot(value: Type) -> Type {
        Type::Record {
            name: String::new(),
            fields: BTreeMap::from([
                ("dependencies".to_owned(), Type::list(Type::string())),
                ("value".to_owned(), value),
                ("revision".to_owned(), Type::int()),
            ]),
        }
    }

    applied_types! {
        /// `Option<value>`.
        pub option = OPTION(value);
        /// `Result<ok, err>`.
        pub(crate) result = RESULT(ok, err);
        /// `List<elem>`.
        pub(crate) list = LIST(elem);
        /// `Map<key, value>`.
        pub(crate) map = MAP(key, value);
        /// `Iterator<elem>` used by range/map/filter/fold pipelines.
        pub(crate) iterator = ITERATOR(elem);
        /// `GpuBuffer<elem>` — the dense scalar buffer [GPU-BUFFER].
        pub(crate) gpu_buffer = GPU_BUFFER(elem);
    }

    /// True if this is a nullary-or-applied constructor with the given name.
    #[must_use]
    pub fn is_named(&self, n: &str) -> bool {
        matches!(self, Type::Con { name, .. } if name == n)
    }
}

/// Rebuild a type while rewriting each inference variable exactly once.
pub(crate) fn map_type_vars(ty: &Type, f: &mut impl FnMut(VarId) -> Type) -> Type {
    match ty {
        Type::Var(v) => f(*v),
        Type::Con { name, args } => Type::con(name.clone(), map_type_list(args, f)),
        Type::Fun { params, ret } => Type::fun(map_type_list(params, f), map_type_vars(ret, f)),
        Type::Record { name, fields } => Type::Record {
            name: name.clone(),
            fields: map_type_fields(fields, f),
        },
        Type::Union { name, variants } => Type::Union {
            name: name.clone(),
            variants: map_type_list(variants, f),
        },
    }
}

fn map_type_list(types: &[Type], f: &mut impl FnMut(VarId) -> Type) -> Vec<Type> {
    types.iter().map(|ty| map_type_vars(ty, f)).collect()
}

fn map_type_fields(
    fields: &BTreeMap<String, Type>,
    f: &mut impl FnMut(VarId) -> Type,
) -> BTreeMap<String, Type> {
    fields
        .iter()
        .map(|(name, ty)| (name.clone(), map_type_vars(ty, f)))
        .collect()
}

/// Whether a (fully substituted) type still mentions a type variable — the
/// mark of a polymorphic signature that must be specialised per use.
#[must_use]
pub fn has_type_var(ty: &Type) -> bool {
    any_type_var(ty, &|_| true)
}

/// Whether `ty` mentions a type variable that `found` accepts.
pub fn any_type_var(ty: &Type, found: &impl Fn(VarId) -> bool) -> bool {
    let any = |types: &[Type]| types.iter().any(|ty| any_type_var(ty, found));
    match ty {
        Type::Var(var) => found(*var),
        Type::Con { args, .. } => any(args),
        Type::Fun { params, ret } => any(params) || any_type_var(ret, found),
        Type::Record { fields, .. } => fields.values().any(|ty| any_type_var(ty, found)),
        Type::Union { variants, .. } => any(variants),
    }
}

/// The spelling of a slot the checker proved nothing about.
///
/// This is a DISPLAY spelling and **not valid Osprey source**: the parser reads
/// `_` as an ordinary nominal type name, so `fn f(x: int) -> _ = x` fails with
/// *cannot unify `_` with int*, exactly as a typo would. A rendered type
/// carrying a hole is therefore a description of what is known, never a
/// paste-back annotation ([TYPE-RENDER-HOLES] records the caveat).
pub(crate) const HOLE: &str = "_";

/// Render a type for a READER: every unsolved variable spelled [`HOLE`], and
/// every DECLARED record spelled by its name AND its row.
///
/// [`Display`] is the faithful rendering and must stay that way — the checker
/// keys effect-row sites off it — so both of those reader courtesies live here
/// instead. A variable Displays as `t5`, the checker's private name: unstable
/// across edits and meaningless outside the run that produced it. The
/// alternative tooling used was to give up and print `Unit`, which is worse —
/// a hole admits ignorance, `Unit` asserts a return type the checker refutes.
/// This keeps every proven part (`Result<int, _>` still says the payload is
/// `int`). Use it for anything a person reads and never to build source.
/// Implements [TYPE-RENDER-HOLES].
#[must_use]
pub fn render_with_holes(ty: &Type) -> String {
    for_reader(ty).to_string()
}

/// `ty` with each constrained variable spelled as its constraint, so a reader
/// sees `List<printable>` where the checker holds `List<t3>`. An
/// unconstrained variable stays a hole [TYPE-CONSTRAINTS].
#[must_use]
pub fn with_constraints<S: std::hash::BuildHasher>(
    ty: &Type,
    constraints: &HashMap<VarId, &'static str, S>,
) -> Type {
    let over = |ts: &[Type]| {
        ts.iter()
            .map(|t| with_constraints(t, constraints))
            .collect()
    };
    match ty {
        Type::Var(var) => constraints
            .get(var)
            .map_or_else(|| ty.clone(), |constraint| Type::prim(*constraint)),
        Type::Con { name, args } => Type::con(name.clone(), over(args)),
        Type::Fun { params, ret } => Type::fun(over(params), with_constraints(ret, constraints)),
        Type::Record { name, fields } => Type::Record {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), with_constraints(v, constraints)))
                .collect(),
        },
        Type::Union { name, variants } => Type::Union {
            name: name.clone(),
            variants: over(variants),
        },
    }
}

/// Every type variable in `ty`, in first-seen order.
pub(crate) fn vars_of(ty: &Type) -> Vec<VarId> {
    let mut found = Vec::new();
    let mut pending = vec![ty];
    while let Some(ty) = pending.pop() {
        match ty {
            Type::Var(var) if !found.contains(var) => found.push(*var),
            Type::Var(_) => {}
            Type::Con { args, .. } => pending.extend(args),
            Type::Fun { params, ret } => {
                pending.extend(params);
                pending.push(ret);
            }
            Type::Record { fields, .. } => pending.extend(fields.values()),
            Type::Union { variants, .. } => pending.extend(variants),
        }
    }
    found
}

/// Canonical effect identity shared by inference and field contracts.
/// Canonical effect-instantiation type key shared between the effect-row proof
/// and runtime codegen ([EFFECTS-GENERIC-INSTANTIATION], [EFFECTS-GENERIC-RUNTIME]).
pub fn effect_instance_key(ty: &Type, nullary_record: &impl Fn(&str) -> bool) -> String {
    let keys = |types: &[Type]| {
        types
            .iter()
            .map(|ty| effect_instance_key(ty, nullary_record))
            .collect::<Vec<_>>()
            .join(", ")
    };
    match ty {
        Type::Record { name, .. } if !name.is_empty() && nullary_record(name) => name.clone(),
        Type::Record { fields, .. } => format!(
            "{{ {} }}",
            fields
                .iter()
                .map(|(name, ty)| format!("{name}: {}", effect_instance_key(ty, nullary_record)))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        Type::Con { name, args } if !args.is_empty() => format!("{name}<{}>", keys(args)),
        Type::Fun { params, ret } => format!(
            "({}) -> {}",
            keys(params),
            effect_instance_key(ret, nullary_record)
        ),
        _ => ty.to_string(),
    }
}

/// Rewrite a type into the shape a reader should see, then let [`Display`]
/// spell it — one rendering engine, not two.
fn for_reader(ty: &Type) -> Type {
    let over = |ts: &[Type]| ts.iter().map(for_reader).collect();
    match ty {
        Type::Var(_) => Type::prim(HOLE),
        // A declared record is shown by NAME AND ROW: `Point { x: int, y: int }`.
        // The name alone was tried and lost information the reader used to
        // have — an instantiated `Box<int>` collapsed to `Box`, because a
        // record carries no type arguments to put back (#214). The row does
        // carry them, so showing both keeps the author's spelling and the
        // instantiation. Built as a `prim` so this stays a READER concern:
        // `Display` renders the bare row and remains the faithful key
        // `check.rs` builds effect-row sites from.
        Type::Record { name, fields } if !name.is_empty() => Type::prim(format!(
            "{name} {}",
            Type::Record {
                name: String::new(),
                fields: fields
                    .iter()
                    .map(|(k, v)| (k.clone(), for_reader(v)))
                    .collect(),
            }
        )),
        Type::Con { name, args } => Type::con(name.clone(), over(args)),
        Type::Fun { params, ret } => Type::Fun {
            params: over(params),
            ret: Box::new(for_reader(ret)),
        },
        Type::Record { name, fields } => Type::Record {
            name: name.clone(),
            fields: fields
                .iter()
                .map(|(k, v)| (k.clone(), for_reader(v)))
                .collect(),
        },
        Type::Union { name, variants } => Type::Union {
            name: name.clone(),
            variants: over(variants),
        },
    }
}

/// A polymorphic type scheme `forall vars. ty` — the engine of
/// let-polymorphism: generalize at bindings, instantiate at uses.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Scheme {
    /// The universally quantified type variables.
    pub(crate) vars: Vec<VarId>,
    /// The quantified type body.
    pub(crate) ty: Type,
    /// Built-in representation obligations this body carries on its quantified
    /// variables: `(built-in name, the type it was applied to)`. A wrapper like
    /// `fn bufferLength(xs) = gpuLength(toGpu(xs))` generalizes over `xs`, and
    /// its obligation — that `xs` is a scalar list [GPU-BUFFER-ELEM] — must
    /// travel with the scheme, or the wrapper launders `List<string>` into a
    /// buffer at a call site the obligation never reaches. Each instantiation
    /// re-states them against that site's fresh variables
    /// ([`crate::env::instantiate`]).
    pub(crate) obligations: Vec<(String, Type)>,
}

impl Scheme {
    /// A monomorphic scheme — no quantified variables.
    #[must_use]
    pub(crate) fn mono(ty: Type) -> Scheme {
        Scheme {
            vars: Vec::new(),
            ty,
            obligations: Vec::new(),
        }
    }
    /// A polymorphic scheme over the given variables.
    #[must_use]
    pub(crate) fn poly(vars: Vec<VarId>, ty: Type) -> Scheme {
        Scheme {
            vars,
            ty,
            obligations: Vec::new(),
        }
    }
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Type::Var(id) => write!(f, "t{id}"),
            Type::Con { name, args } if args.is_empty() => write!(f, "{name}"),
            Type::Con { name, args } => {
                write!(f, "{name}<")?;
                write_separated(f, args)?;
                write!(f, ">")
            }
            Type::Fun { params, ret } => {
                write!(f, "(")?;
                write_separated(f, params)?;
                write!(f, ") -> {ret}")
            }
            // A record renders STRUCTURALLY here, name or no name. This is the
            // faithful rendering — `check.rs` builds effect-row site keys from
            // it, so collapsing a declared record to its bare name made
            // `Box<int>` and `Box<string>` one key and let a handler discharge
            // an operation it did not match. The nominal spelling a reader
            // wants is [`render_with_holes`]'s job, not this one.
            Type::Record { fields, .. } => {
                write!(f, "{{ ")?;
                write_separated(f, fields.iter().map(|(k, v)| format!("{k}: {v}")))?;
                write!(f, " }}")
            }
            Type::Union { name, .. } => write!(f, "{name}"),
        }
    }
}

/// Writes `items` to `f`, separated by `", "`.
fn write_separated<T: fmt::Display>(
    f: &mut fmt::Formatter<'_>,
    items: impl IntoIterator<Item = T>,
) -> fmt::Result {
    for (i, item) in items.into_iter().enumerate() {
        if i > 0 {
            write!(f, ", ")?;
        }
        write!(f, "{item}")?;
    }
    Ok(())
}

#[cfg(test)]
#[path = "ty_tests.rs"]
mod tests;
