//! The canonical table of built-in function signatures. Each entry is a name
//! bound to a (possibly polymorphic) scheme. Polymorphic schemes use `Var(0)`,
//! `Var(1)` as their quantified variables; `instantiate` renames them per use,
//! so the concrete ids only need to be self-consistent within one scheme.
//!
//! Signatures use `any` only where one Hindley-Milner type cannot express the
//! runtime's supported alternatives (`print`, `toString`, `length`,
//! `isEmpty`); `builtin_constraints` checks their concrete call-site types.
//! Result-returning runtime builtins return `Result<T, string>` — the shape the C
//! runtime actually returns. Arithmetic returns no `Result`: `abs` preserves its numeric type and `intDiv`
//! returns plain `int`, performing `Arith` operations
//! on their faults ([ARITH-TOTAL]); `wrap*`/`sat*` are total. Only
//! `checkedAdd`/`checkedSub`/`checkedMul` return overflow as data through
//! `Result<T, ArithFault>` ([ARITH-EFFECT-OPS]).

mod concurrency;
mod core;
mod gpu;
mod host;
pub use host::c_callback_slot;
pub(crate) use host::{has_c_callback, is_c_callback_slot, reads_its_call, takes_no_names};

use crate::env::TypeEnv;
use crate::ty::{Scheme, Type};

fn s() -> Type {
    Type::string()
}
fn i() -> Type {
    Type::int()
}
fn b() -> Type {
    Type::bool()
}
fn u() -> Type {
    Type::unit()
}
fn any() -> Type {
    Type::any()
}
/// Every fallible built-in fails with a message alone, so its `E` is
/// `string`. Implements [ERR-RESULT].
fn res(ok: Type) -> Type {
    Type::result(ok, s())
}
/// What a list read returns, under either spelling: the element, or the
/// `IndexOutOfBounds` record. Implements [BUILTIN-LIST-GET].
#[must_use]
pub fn list_read(elem: Type) -> Type {
    Type::result(elem, Type::con(crate::names::INDEX_OUT_OF_BOUNDS, vec![]))
}

/// What `checkedAdd`/`checkedSub`/`checkedMul` return: the integer value or
/// `ArithFault`. Implements [ARITH-EFFECT-OPS].
#[must_use]
pub fn arith_checked(num: Type) -> Type {
    Type::result(num, Type::con(crate::names::ARITH_FAULT, vec![]))
}

/// How many low variable ids the builtin schemes below use as hand-written
/// quantified binders (`Var(0)`, `Var(1)`, `Var(2)`). The checker's fresh-variable
/// supply must never allocate these ids as live inference variables: a
/// collision lets user unification bind an id that `TypeEnv::free_vars` then
/// resolves *through* a builtin's binder, making a user variable look
/// free-in-env and silently blocking let-generalization — e.g.
/// `fn identity<T>(x) -> T = x` losing its polymorphism depending on which
/// direction a var-var unification happened to bind. [TYPE-GENERICS-FN]
pub(crate) const RESERVED_SCHEME_VARS: u32 = 3;

fn mono(env: &mut TypeEnv, name: &str, params: Vec<Type>, ret: Type) {
    env.insert(name, Scheme::mono(Type::fun(params, ret)));
}

fn poly(env: &mut TypeEnv, name: &str, vars: Vec<u32>, params: Vec<Type>, ret: Type) {
    env.insert(name, Scheme::poly(vars, Type::fun(params, ret)));
}

/// Built-ins a user function may redefine: the testing names are common
/// identifiers, so a same-named user function shadows the built-in instead of
/// erroring. Implements [TESTING-SHADOWING] (docs/specs/language/0027-TestingFramework.md).
pub(crate) const SHADOWABLE_BUILTINS: &[&str] = &[
    "test",
    "expect",
    "expectAll",
    "expectTrue",
    "expectFalse",
    "expectError",
    "check",
    "checkAll",
    "checkTrue",
    "checkFalse",
    // [BUILTIN-MIN-MAX-SHADOWING] common identifiers, not reserved.
    "min",
    "max",
];

/// Install every built-in into a base environment.
///
/// The environment is built ONCE. It is a pure function of the compiler binary
/// — no source input, no fresh type variables, quantified binders spelled
/// `Var(0)`..`Var(2)` — and the effect-row fixpoint asks it for a signature at
/// every call node, so rebuilding it per lookup made checking one 1.3k-line
/// program take seconds.
pub(crate) fn base_env() -> TypeEnv {
    builtins().clone()
}

/// The one built environment. Callers that only read a binding borrow this;
/// [`base_env`] hands out the copy that callers extend with source bindings.
pub(crate) fn builtins() -> &'static TypeEnv {
    static BUILTINS: std::sync::OnceLock<TypeEnv> = std::sync::OnceLock::new();
    BUILTINS.get_or_init(build_base_env)
}

fn build_base_env() -> TypeEnv {
    let mut e = TypeEnv::new();
    core::declare(&mut e);
    testing(&mut e);
    strings(&mut e);
    functional(&mut e);
    lists(&mut e);
    runtime_group(&mut e, host::files);
    tensors(&mut e);
    runtime_group(&mut e, host::http);
    json(&mut e);
    runtime_group(&mut e, concurrency::declare);
    runtime_group(&mut e, host::websocket);
    runtime_group(&mut e, host::terminal);
    runtime_group(&mut e, host::native_frame);
    runtime_group(&mut e, host::transport);
    gpu::declare(&mut e);
    for name in e.bound_names() {
        e.mark_builtin(&name);
    }
    e
}

/// Record runtime behavior where builtin bindings are declared, so aliases and
/// callbacks carry it and a shadowing source binding does not inherit it.
fn runtime_group(env: &mut TypeEnv, declare: fn(&mut TypeEnv)) {
    let before = env.bound_names();
    declare(env);
    for name in env.bound_names().difference(&before) {
        env.mark_runtime_builtin(name);
    }
}

fn runtime_mono(env: &mut TypeEnv, name: &str, params: Vec<Type>, ret: Type) {
    mono(env, name, params, ret);
    env.mark_runtime_builtin(name);
}

/// The testing framework's built-ins. Implements [TESTING-BUILTINS]
/// (docs/specs/language/0027-TestingFramework.md).
fn testing(e: &mut TypeEnv) {
    // test(name, body): run `body` as one named test case. The body returns any
    // type — Unit for a Default-flavor imperative case, a `Verdict` for the pure
    // ML-flavor value model, which `test` pattern-matches and reports.
    // [TESTING-BUILTIN-TEST], [TESTING-VERDICT]
    poly(
        e,
        "test",
        vec![0],
        vec![s(), Type::fun(vec![], Type::Var(0))],
        u(),
    );
    // expect(actual, expected): both sides one inferred type. [TESTING-BUILTIN-EXPECT]
    poly(e, "expect", vec![0], vec![Type::Var(0), Type::Var(0)], u());
    mono(e, "expectAll", vec![Type::list(b())], u());
    mono(e, "expectTrue", vec![b()], u());
    mono(e, "expectFalse", vec![b()], u());
    // expectError(result, payload): the payload has the Result's own error
    // type, inferred from it. [TESTING-BUILTIN-EXPECT-ERROR]
    poly(
        e,
        "expectError",
        vec![0, 1],
        vec![Type::result(Type::Var(0), Type::Var(1)), Type::Var(1)],
        u(),
    );
    // check(label, expected, actual): both values one inferred type. [TESTING-BUILTIN-CHECK]
    poly(
        e,
        "check",
        vec![0],
        vec![s(), Type::Var(0), Type::Var(0)],
        u(),
    );
    mono(e, "checkAll", vec![s(), Type::list(b())], u());
    mono(e, "checkTrue", vec![s(), b()], u());
    mono(e, "checkFalse", vec![s(), b()], u());
}

fn strings(e: &mut TypeEnv) {
    mono(e, "contains", vec![s(), s()], b());
    mono(e, "startsWith", vec![s(), s()], b());
    mono(e, "endsWith", vec![s(), s()], b());
    // The fallible string ops return Result<T, string> (matched on Success/Error).
    mono(e, "indexOf", vec![s(), s()], res(i()));
    mono(e, "split", vec![s(), s()], res(Type::list(s())));
    mono(e, "join", vec![Type::list(s()), s()], s());
    mono(e, "parseInt", vec![s()], res(i()));
    mono(e, "lines", vec![s()], Type::list(s()));
    mono(e, "words", vec![s()], Type::list(s()));
    mono(e, "replace", vec![s(), s(), s()], res(s()));
    mono(e, "repeat", vec![s(), i()], res(s()));
    mono(e, "substring", vec![s(), i(), i()], res(s()));
    mono(e, "take", vec![s(), i()], s());
    mono(e, "drop", vec![s(), i()], s());
    mono(e, "isEmpty", vec![any()], b());
    // The grant a `spawnDaemon(token) body` worker opens with ([ERR-MODEL-GAPS-DAEMON]).
    mono(
        e,
        osprey_ast::DAEMON_GRANT,
        vec![Type::prim(crate::names::DAEMON_TOKEN)],
        Type::unit(),
    );
    mono(e, "parseFloat", vec![s()], res(Type::float()));
    mono(e, "padStart", vec![s(), i(), s()], res(s()));
    mono(e, "padEnd", vec![s(), i(), s()], res(s()));
    // O(1) byte / codepoint cursor (BUILTIN-STRING-CURSOR). byteLength is total;
    // the rest are fallible (bad index / invalid UTF-8 / invalid scalar).
    mono(e, "byteLength", vec![s()], i());
    mono(e, "byteAt", vec![s(), i()], res(i()));
    mono(e, "codePointAt", vec![s(), i()], res(i()));
    mono(e, "codePointWidth", vec![i()], res(i()));
    mono(e, "fromCodePoint", vec![i()], res(s()));
    // What a Dart string's counts and indexes are made of [FLAVOR-DART-STRINGS].
    mono(e, "__utf16Length", vec![s(), i()], i());
    mono(e, "__utf16Offset", vec![s(), i()], i());
    mono(e, "__utf16Substring", vec![s(), i(), i()], res(s()));
    for op in [
        "toUpperCase",
        "toLowerCase",
        "trim",
        "trimStart",
        "trimEnd",
        "reverse",
    ] {
        mono(e, op, vec![s()], s());
    }
}

fn functional(e: &mut TypeEnv) {
    let t = || Type::Var(0);
    let v = || Type::Var(1);
    let iter_t = || Type::iterator(t());
    let iter_v = || Type::iterator(v());
    // Fused iterator surface [BUILTIN-ITER]. Runtime lists use the explicitly
    // list-named traversal functions below.
    poly(
        e,
        "forEach",
        vec![0],
        vec![iter_t(), Type::fun(vec![t()], u())],
        u(),
    );
    poly(
        e,
        "map",
        vec![0, 1],
        vec![iter_t(), Type::fun(vec![t()], v())],
        iter_v(),
    );
    poly(
        e,
        "filter",
        vec![0],
        vec![iter_t(), Type::fun(vec![t()], b())],
        iter_t(),
    );
    poly(
        e,
        "fold",
        vec![0, 1],
        vec![iter_t(), v(), Type::fun(vec![v(), t()], v())],
        v(),
    );
    // The one bridge from a fused pipeline to a runtime list [BUILTIN-ITER-TOLIST].
    poly(e, "toList", vec![0], vec![iter_t()], Type::list(t()));
}

fn lists(e: &mut TypeEnv) {
    let t = || Type::Var(0);
    let v = || Type::Var(1);
    // Persistent List<T> API used by the list examples.
    poly(e, "List", vec![0], vec![], Type::list(t()));
    // `(List<t>, t) -> List<t>`: append/prepend share one signature.
    for name in ["listAppend", "listPrepend"] {
        poly(
            e,
            name,
            vec![0],
            vec![Type::list(t()), t()],
            Type::list(t()),
        );
    }
    poly(
        e,
        "listConcat",
        vec![0],
        vec![Type::list(t()), Type::list(t())],
        Type::list(t()),
    );
    poly(
        e,
        "listReverse",
        vec![0],
        vec![Type::list(t())],
        Type::list(t()),
    );
    // [BUILTIN-LIST-DROP] The list after its first `n` elements (#511).
    poly(
        e,
        "listDrop",
        vec![0],
        vec![Type::list(t()), i()],
        Type::list(t()),
    );
    // [BUILTIN-LIST-TAKE] [BUILTIN-LIST-SLICE] A prefix or a middle run (#511).
    poly(
        e,
        "listTake",
        vec![0],
        vec![Type::list(t()), i()],
        Type::list(t()),
    );
    poly(
        e,
        "listSlice",
        vec![0],
        vec![Type::list(t()), i(), i()],
        Type::list(t()),
    );
    poly(e, "listLength", vec![0], vec![Type::list(t())], i());
    poly(
        e,
        "listGet",
        vec![0],
        vec![Type::list(t()), i()],
        list_read(t()),
    );
    poly(e, "listContains", vec![0], vec![Type::list(t()), t()], b());
    // Deep content comparison [BUILTIN-STRUCTURAL-EQUALS]: both operands are
    // the one type variable, and the operand type is validated as an
    // obligation (`structural_equals.rs`), the way a comparison's is.
    poly(e, "structuralEquals", vec![0], vec![t(), t()], b());
    // Eager list traversal [BUILTIN-LIST-FOREACH].
    poly(
        e,
        "forEachList",
        vec![0],
        vec![Type::list(t()), Type::fun(vec![t()], u())],
        u(),
    );
    // Eager list combinators [BUILTIN-LIST-MAP], [BUILTIN-LIST-FILTER],
    // [BUILTIN-LIST-FOLD].
    poly(
        e,
        "mapList",
        vec![0, 1],
        vec![Type::list(t()), Type::fun(vec![t()], v())],
        Type::list(v()),
    );
    poly(
        e,
        "filterList",
        vec![0],
        vec![Type::list(t()), Type::fun(vec![t()], b())],
        Type::list(t()),
    );
    poly(
        e,
        "foldList",
        vec![0, 1],
        vec![Type::list(t()), v(), Type::fun(vec![v(), t()], v())],
        v(),
    );
    // Stable sort by a comparator: negative orders the first argument first,
    // zero keeps the two in their original order [BUILTIN-LIST-SORT-BY].
    poly(
        e,
        "listSortBy",
        vec![0],
        vec![Type::list(t()), Type::fun(vec![t(), t()], Type::int())],
        Type::list(t()),
    );
    // Natural-order sort over the two element types the runtime can compare
    // without a callback [BUILTIN-LIST-SORT]. `builtin_constraints` rejects
    // every other element type before codegen.
    poly(
        e,
        "listSort",
        vec![0],
        vec![Type::list(t())],
        Type::list(t()),
    );
    maps(e);
}

fn maps(e: &mut TypeEnv) {
    // Public map construction uses OSPREY_KEY_STRING in the runtime. Keeping
    // the key concrete prevents an int/bool value from being interpreted as a
    // string pointer by the erased map ABI [TYPE-MAP], [TYPE-MAP-LITERAL].
    let v = || Type::Var(0);
    let m = || Type::map(s(), v());
    poly(e, "Map", vec![0], vec![], m());
    poly(e, "mapSet", vec![0], vec![m(), s(), v()], m());
    poly(e, "mapGet", vec![0], vec![m(), s()], res(v()));
    poly(e, "mapRemove", vec![0], vec![m(), s()], m());
    poly(e, "mapMerge", vec![0], vec![m(), m()], m());
    poly(e, "mapContains", vec![0], vec![m(), s()], b());
    poly(e, "mapLength", vec![0], vec![m()], i());
    poly(e, "mapKeys", vec![0], vec![m()], Type::list(s()));
    poly(e, "mapValues", vec![0], vec![m()], Type::list(v()));
}

/// One safetensors tensor as host floats, never a `GpuBuffer`
/// [BUILTIN-FILE-TENSOR]. Like `gpuLoadTensor` it is a weight loader a static
/// `Tensor` handler arm answers `load` with, so it carries no runtime-builtin
/// obligation [STAGE-STATIC-MONOTONE]; `--no-fs` still refuses it.
fn tensors(e: &mut TypeEnv) {
    mono(
        e,
        "loadTensor",
        vec![s(), s()],
        res(Type::list(Type::float())),
    );
    // [BUILTIN-FILE-BYTES] Binary files as bytes; `readFile` is text.
    mono(
        e,
        "readFileBytes",
        vec![s(), i(), i()],
        res(Type::list(i())),
    );
    // [BUILTIN-FILE-WRITE-BYTES] Binary files from bytes; `writeFile` is text.
    mono(e, "writeFileBytes", vec![s(), Type::list(i())], res(i()));
    // [BUILTIN-FILE-SIZE] The length a reader of bytes needs before it starts.
    mono(e, "fileSize", vec![s()], res(i()));
    // [BUILTIN-FILE-LISTDIR] One directory's entries; directories end in '/'.
    mono(e, "listDir", vec![s()], res(Type::list(s())));
    // [BUILTIN-FILE-KIND] "dir", "file" or "other" for one path.
    mono(e, "kindOf", vec![s()], res(s()));
    // [BUILTIN-FILE-MAKEDIR] One directory, idempotent.
    mono(e, "makeDir", vec![s()], res(i()));
    // [BUILTIN-FILE-PATHKIND] lstat's kind, with "missing" for an absent path.
    mono(e, "pathKind", vec![s()], res(s()));
    // [BUILTIN-FILE-MODE] [BUILTIN-FILE-LINKS] Permission bits; hard links.
    mono(e, "fileMode", vec![s()], res(i()));
    mono(e, "linkCount", vec![s()], res(i()));
    // [BUILTIN-FILE-REMOVE] [BUILTIN-FILE-REMOVE-TREE] Idempotent removal.
    mono(e, "removeFile", vec![s()], res(i()));
    mono(e, "removeTree", vec![s()], res(i()));
    // [BUILTIN-FILE-RENAME] Atomic replace where the OS allows.
    mono(e, "renamePath", vec![s(), s()], res(i()));
    // [BUILTIN-FILE-MAKEDIR-EXCLUSIVE] Owner-only, fails if anything exists.
    mono(e, "makeDirExclusive", vec![s()], res(i()));
    // [BUILTIN-TEMP-DIR] [BUILTIN-FIND-ON-PATH] Host locations.
    mono(e, "tempDir", vec![], s());
    mono(e, "findOnPath", vec![s()], res(s()));
}

fn json(e: &mut TypeEnv) {
    // A parsed document is an opaque int handle, matching the runtime.
    mono(e, "jsonParse", vec![s()], res(i()));
    mono(e, "jsonGet", vec![i(), s()], res(s()));
    mono(e, "jsonLength", vec![i(), s()], res(i()));
    mono(e, "jsonFree", vec![i()], res(i()));
    // The primitives the built-in Json prelude decodes and encodes through
    // ([BUILTIN-JSON-TYPED]); `__` keeps them out of everyday names.
    mono(e, "__jsonDecodeOpen", vec![s()], res(i()));
    mono(e, "__jsonDecodePythonOpen", vec![s()], res(i()));
    mono(e, "__jsonDecodeClose", vec![i()], res(i()));
    mono(e, "__jsonNodeKind", vec![i(), i()], i());
    mono(e, "__jsonNodeFirst", vec![i(), i()], i());
    mono(e, "__jsonNodeEnd", vec![i(), i()], i());
    mono(e, "__jsonNodeKey", vec![i(), i()], s());
    mono(e, "__jsonNodeText", vec![i(), i()], s());
    mono(e, "__jsonNodeInt", vec![i(), i()], i());
    mono(e, "__jsonNodeFloat", vec![i(), i()], Type::float());
    mono(e, "__jsonWriterOpen", vec![], res(i()));
    mono(e, "__jsonWriteRaw", vec![i(), s()], u());
    mono(e, "__jsonWriteString", vec![i(), s()], u());
    mono(e, "__jsonWriteInt", vec![i(), i()], u());
    mono(e, "__jsonWriteFloat", vec![i(), Type::float()], u());
    mono(e, "__jsonWriterClose", vec![i()], res(s()));
}

/// The declared function type of a built-in's parameter — the callback
/// contract a C-side slot dictates (`httpListen`'s handler, `spawnProcess`'s
/// and `spawnArgv`'s output handler), as `(parameter types, return type)`. `None` when `name` is
/// not a built-in or the parameter is not function-typed. Codegen uses this to
/// emit the instantiation of an inferred (generic) handler at the exact types
/// the C runtime will call it with.
#[must_use]
pub fn builtin_callback_type(name: &str, index: usize) -> Option<(Vec<Type>, Type)> {
    let scheme = builtins().get(name)?.clone();
    let Type::Fun { params, .. } = &scheme.ty else {
        return None;
    };
    match params.get(index)? {
        Type::Fun { params, ret } => Some((params.clone(), (**ret).clone())),
        _ => None,
    }
}

/// The authoritative builtin function type, before call-site substitution.
#[must_use]
pub fn builtin_function_type(name: &str) -> Option<Type> {
    builtins().get(name).map(|scheme| scheme.ty.clone())
}

/// The rendered signature of a built-in (`name : type`), for editor hover.
/// `None` when `name` is not a built-in.
#[must_use]
pub fn builtin_signature(name: &str) -> Option<String> {
    let scheme = builtins().get(name)?.clone();
    if let (Some(display), Type::Fun { params, ret }) = (
        crate::builtin_constraints::display_param_type(name, 0),
        &scheme.ty,
    ) && params.len() == 1
    {
        return Some(format!("{name} : ({display}) -> {ret}"));
    }
    Some(format!("{name} : {}", scheme.ty))
}

/// The compiler's only built-in effect. Implements [ARITH-EFFECT-OPS].
pub(crate) fn builtin_effects() -> std::collections::HashMap<String, crate::check::EffectInfo> {
    std::collections::HashMap::from([(
        osprey_ast::ARITH_EFFECT.to_owned(),
        crate::check::EffectInfo {
            type_params: Vec::new(),
            ops: osprey_ast::ARITH_FAULT_OPERATIONS
                .into_iter()
                .map(|name| {
                    (
                        name.to_owned(),
                        "fn(ArithFault) -> never".to_owned(),
                        osprey_ast::OperationMode::Control,
                    )
                })
                .collect(),
        },
    )])
}

#[cfg(test)]
mod tests;
