//! The erased-`any` value representation. An erased value is a pointer to a
//! two-word box `{ i8* desc, i64 payload }` whose `desc` names a module-global
//! shape descriptor `{ i64 kind, i8* render }` — so ownership keys off the
//! shape instead of the machine word (#208, plan 0027 §6), rendering switches
//! on what the value IS instead of printing the word (finding D), and a
//! structural match narrows by comparing descriptor identity. Implements
//! [TYPE-ANY]; the narrowing half is [`crate::pattern`] ([PATTERN-STRUCTURAL]).
//!
//! A row erasure DEEP-boxes: the payload is a fresh `{ i8* … }` block holding
//! one child box per field, so every row with the same field names shares one
//! descriptor no matter how its source was laid out. That is what makes the
//! match-candidate table computable from declarations alone and keeps the
//! narrowing test a pointer comparison — no name lookup at run time.

mod family;
mod holed;
mod reified;
mod render;
mod rows;
mod typed;
mod whole;
pub(crate) use family::{family_of, load_kind, Family};
pub(crate) use holed::{filled_by, is_unfilled, unfilled};
pub(crate) use reified::{key_of_type, open_key, prototype, scalar_ltype, Open};
use render::emit_renderer;
pub(crate) use render::render_handle;
use rows::call_row_boxer;
pub(crate) use typed::{box_typed, restore, typed_word};
pub(crate) use whole::{define_erased, erased, misses_conversion};

use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::llty::{comma_join, LType, Value};
use osprey_ast::Parameter;
use osprey_types::numeric::Numeric;
use std::collections::HashMap;

/// The label an erased list of unknown element type renders as.
const LIST_LABEL: &str = "<list>";
/// The label an erased GPU buffer renders as.
const GPU_LABEL: &str = "<gpu>";
/// LLVM spelling of the box.
const BOX_TY: &str = "{ i8*, i64 }";
/// LLVM spelling of a descriptor global.
const DESC_TY: &str = "{ i64, i8* }";
/// LLVM spelling of a render function: `(desc, payload) -> string`.
const RENDER_SIG: &str = "i8* (i8*, i64)";
/// The module-level `box -> string` entry every renderer chain goes through.
const TO_STRING_FN: &str = "osp.any.to_string";

/// Descriptor kinds — `desc[0]`, one per erasable shape family. Only [ROW]
/// participates in structural narrowing; every other kind declines each
/// field-naming arm, exactly as a scalar row should ([TYPE-ANY]).
const KIND_INT: i64 = 0;
const KIND_BOOL: i64 = 1;
const KIND_FLOAT: i64 = 2;
const KIND_STRING: i64 = 3;
const ROW: i64 = 4;
const KIND_UNION: i64 = 5;
const KIND_RESULT: i64 = 6;
const KIND_OPAQUE: i64 = 7;
const KIND_SIZED: i64 = 8;

/// The identity of a descriptor. One global per key; two erasure sites with
/// the same key share it, which is what descriptor-pointer narrowing relies
/// on.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(crate) enum DescKey {
    Int,
    Bool,
    Float,
    /// A sized numeric erased whole: its bits in the payload word, rendered
    /// at its own width [TYPE-NUMERIC-WORD].
    Sized(Numeric),
    Str,
    /// Field names in layout order — the ONLY identity a row has once erased.
    Row(Vec<String>),
    /// A union value; the variant is decided at run time by the block's tag.
    Union(String, Option<String>),
    /// A Result whose Success payload has been deep-boxed as `any`.
    Result,
    /// A shape rendering cannot see into: lists, maps, closures, foreign
    /// handles. `.0` is the placeholder it renders as.
    Opaque(&'static str),
    /// A map or function: rendered as the label `.0`, identified by the
    /// canonical spelling `.1` of its exact type ([TYPE-ANY-REIFIED]).
    Labelled(&'static str, String),
    /// A value kept whole at its static type — a typed `Error` payload
    /// ([`typed`]). `.0` keys its prototype in [`AnyState::typed`].
    Typed(String),
}

/// Per-module erasure state carried by [`Codegen`].
#[derive(Default)]
pub(crate) struct AnyState {
    /// Descriptor key → emitted global name.
    descs: HashMap<DescKey, String>,
    /// Row-source owner → emitted deep-box function name.
    boxers: HashMap<String, String>,
    /// Concrete union types retained across erasure for payload projection.
    union_types: HashMap<String, osprey_types::Type>,
    /// Typed-payload key → the operand-less value it restores to.
    typed: HashMap<String, Value>,
    /// The failures built around a value whose `any` form is another block, and
    /// whether the module reads a failure as an `any` ([`whole`]).
    whole: whole::Whole,
    /// Types `show` is expanding inline right now; a type met again inside
    /// itself renders through its one render function instead.
    pub(crate) showing: Vec<String>,
    /// Whether `@osp.any.to_string` has been emitted.
    to_string_emitted: bool,
    /// Whether `@osp.any.show` has been emitted.
    show_emitted: bool,
    /// Every row shape a declared record can erase to, in declaration order —
    /// the complete candidate table structural arms select from. Seeded
    /// before emission ([`seed_rows`]); erasing an anonymous record is
    /// rejected by the checker precisely so this table stays complete.
    rows: Vec<Vec<String>>,
}

/// Seed the match-candidate row table from the declared constructors: every
/// record (named or positional) contributes its field names in layout order,
/// and one without fields the empty row.
/// Two records with the same names are ONE row — closed-row unification makes
/// them interchangeable, so their erasures must be indistinguishable too.
/// `converts_failures` says how a failure is read as an `any` ([`whole`]).
pub(crate) fn seed_rows(cg: &mut Codegen, converts_failures: bool) {
    cg.anys.whole.converts = converts_failures;
    let mut rows: Vec<Vec<String>> = cg
        .prog
        .ctors
        .values()
        .filter(|c| c.owner_is_record)
        .map(|c| c.fields.iter().map(|(f, _)| f.clone()).collect())
        .collect();
    rows.sort();
    rows.dedup();
    cg.anys.rows = rows;
}

/// The declared row shapes a structural pattern can select: exact name-set
/// equality for a closed pattern, superset for an open one ([TYPE-ROW]).
pub(crate) fn candidate_rows(cg: &Codegen, names: &[String], open: bool) -> Vec<Vec<String>> {
    let wanted: std::collections::BTreeSet<&str> = names.iter().map(String::as_str).collect();
    cg.anys
        .rows
        .iter()
        .filter(|row| {
            let have: std::collections::BTreeSet<&str> = row.iter().map(String::as_str).collect();
            if open {
                wanted.is_subset(&have)
            } else {
                wanted == have
            }
        })
        .cloned()
        .collect()
}

/// The LLVM constant expression for a descriptor global as an `i8*`.
pub(crate) fn desc_operand(name: &str) -> String {
    format!("bitcast ({DESC_TY}* @{name} to i8*)")
}

/// The descriptor global for `key`, emitting it (and its render function) on
/// first use. Registration precedes the renderer so a self-referential row
/// terminates.
pub(crate) fn descriptor(cg: &mut Codegen, key: &DescKey) -> Result<String> {
    if let Some(name) = cg.anys.descs.get(key) {
        return Ok(name.clone());
    }
    let slug = key_slug(key, cg.anys.descs.len());
    let name = format!("osp.any.desc.{slug}");
    let render = format!("osp.any.str.{slug}");
    drop(cg.anys.descs.insert(key.clone(), name.clone()));
    cg.add_global(format!(
        "@{name} = private constant {DESC_TY} {{ i64 {}, i8* bitcast ({RENDER_SIG}* @{render} to i8*) }}",
        key_kind(cg, key)
    ));
    emit_renderer(cg, key, &render)?;
    Ok(name)
}

fn key_kind(cg: &Codegen, key: &DescKey) -> i64 {
    match key {
        DescKey::Int => KIND_INT,
        DescKey::Bool => KIND_BOOL,
        DescKey::Float => KIND_FLOAT,
        DescKey::Sized(_) => KIND_SIZED,
        DescKey::Str => KIND_STRING,
        DescKey::Row(_) => ROW,
        DescKey::Union(owner, _) => family::union_kind(cg, owner),
        DescKey::Result => KIND_RESULT,
        DescKey::Opaque(label) => family::label_kind(label),
        DescKey::Labelled(label, spelled) => family::labelled_kind(label, spelled),
        DescKey::Typed(key) => family::typed_kind(cg, key),
    }
}

/// A deterministic, LLVM-identifier-safe slug for a key. Field and type names
/// are Osprey identifiers, so joining with `.` stays inside LLVM's unquoted
/// alphabet; determinism is what keeps the two flavors byte-identical
/// ([FLAVOR-IR-EQUIV]).
fn key_slug(key: &DescKey, serial: usize) -> String {
    match key {
        DescKey::Int => "int".into(),
        DescKey::Bool => "bool".into(),
        DescKey::Float => "float".into(),
        DescKey::Sized(numeric) => numeric.name().into(),
        DescKey::Str => "string".into(),
        DescKey::Row(names) => {
            let names: Vec<String> = names.iter().map(|name| llvm_name_part(name)).collect();
            format!("row.{}", names.join("."))
        }
        DescKey::Union(owner, None) => format!("union.{owner}"),
        DescKey::Union(owner, Some(_)) => format!("union.{owner}.{serial}"),
        DescKey::Result => "result".to_string(),
        DescKey::Opaque(label) => format!("opaque.{}", label.trim_matches(['<', '>'])),
        DescKey::Labelled(..) => format!("reified.{serial}"),
        DescKey::Typed(_) => format!("typed.{serial}"),
    }
}

/// `name` spelled with LLVM identifier characters only: every other byte,
/// such as the `#` of a frontend's hidden field, and the `-` escape itself
/// become `-hh`, so distinct names keep distinct spellings.
fn llvm_name_part(name: &str) -> String {
    name.bytes()
        .map(|byte| match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'$' => char::from(byte).to_string(),
            other => format!("-{other:02x}"),
        })
        .collect()
}

/// The LLVM struct spelling of a deep-boxed row payload: one `i8*` child box
/// per field.
pub(crate) fn row_block_ty(fields: usize) -> String {
    format!("{{ {} }}", vec!["i8*"; fields].join(", "))
}

/// Render an erased value: `@osp.any.to_string(box)`, owned by the current
/// region. The one entry point `toString`/`print`/interpolation use.
pub(crate) fn any_to_string(cg: &mut Codegen, v: &Value) -> Value {
    ensure_to_string(cg);
    owned_call(cg, LType::Str, TO_STRING_FN, &v.operand)
}

/// `call i8* @<callee>(i8* <arg>)` whose +1 result the current region owns —
/// the shared shape of every emitted `any` helper call.
fn owned_call(cg: &mut Codegen, ret: LType, callee: &str, arg: &str) -> Value {
    let reg = cg.emit_reg(format!("call i8* @{callee}(i8* {arg})"));
    let out = Value::new(reg, ret);
    crate::arc::own(cg, &out);
    out
}

/// Emit `@osp.any.to_string` once: load the descriptor and payload, then tail
/// into the descriptor's render function. A null box (a zeroed slot that never
/// held a value) renders as `null` rather than faulting.
fn ensure_to_string(cg: &mut Codegen) {
    if cg.anys.to_string_emitted {
        return;
    }
    cg.anys.to_string_emitted = true;
    let saved = cg.enter_nested_fn();
    let (desc, payload, dt) = guard_box(cg);
    let s = call_renderer(cg, &desc, &dt, &payload);
    cg.emit(format!("ret i8* {s}"));
    cg.exit_nested_fn(saved, "i8*", TO_STRING_FN, &[(LType::Ptr, "box".into())]);
}

fn call_renderer(cg: &mut Codegen, desc: &str, dt: &str, payload: &str) -> String {
    let raw = crate::aggregate::load_field(cg, DESC_TY, dt, 1, LType::Str);
    let f = cg.emit_reg(format!("bitcast i8* {raw} to {RENDER_SIG}*"));
    cg.emit_reg(format!("call i8* {f}(i8* {desc}, i64 {payload})"))
}

/// Open the `%box` parameter of a nested function: a null box (a zeroed slot
/// that never held a value) returns `null`; otherwise load its descriptor,
/// payload and the descriptor cast to `DESC_TY*`.
fn guard_box(cg: &mut Codegen) -> (String, String, String) {
    let null_lbl = cg.fresh_label();
    let body_lbl = cg.fresh_label();
    let isnull = cg.emit_reg("icmp eq i8* %box, null");
    cg.emit(format!(
        "br i1 {isnull}, label %{null_lbl}, label %{body_lbl}"
    ));
    cg.start_block(&null_lbl);
    let none = cg.string_constant("null");
    cg.emit(format!("ret i8* {}", none.operand));
    cg.start_block(&body_lbl);
    let (desc, payload) = load_box(cg, "%box");
    let dt = cg.emit_reg(format!("bitcast i8* {desc} to {DESC_TY}*"));
    (desc, payload, dt)
}

/// Load a box's `(desc, payload)` pair from its `i8*` operand.
fn load_box(cg: &mut Codegen, operand: &str) -> (String, String) {
    let bt = cg.emit_reg(format!("bitcast i8* {operand} to {BOX_TY}*"));
    let desc = crate::aggregate::load_field(cg, BOX_TY, &bt, 0, LType::Str);
    let payload = crate::aggregate::load_field(cg, BOX_TY, &bt, 1, LType::I64);
    (desc, payload)
}

/// The `(desc, payload)` of a box value in the CURRENT function — the
/// structural-match entry ([`crate::pattern`]).
pub(crate) fn open_box(cg: &mut Codegen, v: &Value) -> (String, String) {
    load_box(cg, &v.operand)
}

/// Box a value into its erased representation, transferring a freshly-owned
/// payload into the box (Perceus constructor transfer) or retaining a
/// borrowed one — the balance §6 proved a word-keyed rule can never strike.
/// An argument bound to a parameter written `any` is erased there, as it is
/// at a call: a generic body that kept it at its own type would run a type
/// arm over it without a test ([TYPE-ANY-REIFIED]). A parameter only inferred
/// to be `any` is left alone ([TYPE-ANY-ZERO-COST]).
pub(crate) fn erased_argument(cg: &mut Codegen, v: Value, parameter: &Parameter) -> Result<Value> {
    let written = parameter.ty.as_ref();
    let erased = written.is_some_and(|ty| ty.name == osprey_types::names::ANY);
    if erased && v.ty != LType::Any {
        return box_any(cg, v);
    }
    Ok(v)
}

/// The arguments of a call, each one bound to a parameter written `any`
/// erased.
pub(crate) fn erased_arguments(
    cg: &mut Codegen,
    parameters: &[Parameter],
    args: Vec<Value>,
) -> Result<Vec<Value>> {
    let erase = |(v, parameter)| erased_argument(cg, v, parameter);
    args.into_iter().zip(parameters).map(erase).collect()
}

pub(crate) fn box_any(cg: &mut Codegen, v: Value) -> Result<Value> {
    if v.ty == LType::Any {
        return Ok(v);
    }
    let v = crate::listlit::escaping(cg, v);
    let (key, payload, managed) = classify(cg, v)?;
    let desc = descriptor(cg, &key)?;
    Ok(build_box(cg, &desc_operand(&desc), payload, managed))
}

/// Allocate and fill one `{ desc, payload }` box; the payload word is masked
/// managed exactly when it holds a heap pointer, so every backend's drop walk
/// releases through the box with machinery that already exists
/// [GC-ARC-PERCEUS].
fn build_box(cg: &mut Codegen, desc: &str, payload: Value, managed: bool) -> Value {
    let payload_meta = if managed {
        crate::meta::MetaField::ManagedWord
    } else {
        crate::meta::MetaField::Word
    };
    let meta = cg.struct_meta(&[crate::meta::MetaField::PtrOpaque, payload_meta]);
    let obj = cg.malloc_struct_noinit(BOX_TY, meta);
    let dp = cg.emit_reg(format!(
        "getelementptr {BOX_TY}, {BOX_TY}* {obj}, i32 0, i32 0"
    ));
    cg.emit(format!("store i8* {desc}, i8** {dp}"));
    if managed && !crate::arc::consume_into_store(cg, &payload.operand) {
        crate::arc::dup_store(cg, "i8*", &payload.operand);
    }
    let word = crate::conv::box_to_i64(cg, payload);
    let pp = cg.emit_reg(format!(
        "getelementptr {BOX_TY}, {BOX_TY}* {obj}, i32 0, i32 1"
    ));
    cg.emit(format!("store i64 {}, i64* {pp}", word.operand));
    let handle = cg.emit_reg(format!("bitcast {BOX_TY}* {obj} to i8*"));
    let out = Value::new(handle, LType::Any);
    crate::arc::own(cg, &out);
    out
}

/// The descriptor key, normalized payload and payload managedness of a value
/// crossing into `any`. Rows are deep-boxed here; a `Result` keeps its block.
fn classify(cg: &mut Codegen, v: Value) -> Result<(DescKey, Value, bool)> {
    if v.result_inner.is_some() {
        // A Result whose exact type is known is erased whole under it
        // ([TYPE-ANY-REIFIED]).
        if let Some(key) = reified::key_of_result(cg, &v) {
            return Ok((key, v, true));
        }
        if let Some(key) = reified::key_of_untyped_error(cg, &v) {
            return Ok((key, v, true));
        }
        let boxed = crate::result::repack_to_inner(cg, v, LType::Any)?;
        return Ok((DescKey::Result, boxed, true));
    }
    if let Some(key) = scalar_key(v.ty) {
        let managed = v.ty.is_managed_ptr();
        return Ok((key, v, managed));
    }
    match v.ty {
        LType::Ptr => classify_handle(cg, v),
        // `Any` returns before classify; every LType is covered above.
        _ => Ok((DescKey::Opaque("<any>"), v, true)),
    }
}

/// The descriptor of a value that its LLVM type names, `None` for a handle.
fn scalar_key(ty: LType) -> Option<DescKey> {
    match ty {
        LType::Num(n) if n.is_sized() => Some(DescKey::Sized(n)),
        LType::Num(n) if n.is_float() => Some(DescKey::Float),
        LType::Num(_) => Some(DescKey::Int),
        LType::I1 => Some(DescKey::Bool),
        LType::Str => Some(DescKey::Str),
        LType::Ptr | LType::Any => None,
    }
}

/// Classify a `Ptr` value by its owner tag. A record deep-boxes; a union
/// keeps its tagged block (the variant is runtime data); everything the
/// renderer cannot truthfully walk becomes a named opaque.
fn classify_handle(cg: &mut Codegen, v: Value) -> Result<(DescKey, Value, bool)> {
    let owner = v.osp_ty.clone().unwrap_or_default();
    // A value whose exact type is known here is erased under that type's
    // descriptor ([TYPE-ANY-REIFIED]).
    if let Some(key) = reified::key_of_handle(cg, &v) {
        return Ok((key, v, true));
    }
    // A list keeps its element type, so it renders its elements.
    if crate::collections::is_list_owner(&owner) {
        return Ok((typed::key(cg, &v), v, true));
    }
    if is_opaque_owner(&owner) {
        return Ok((DescKey::Opaque(opaque_label(&owner)), v, true));
    }
    if cg.union_variants(&owner).is_some() {
        let key = union_key(cg, owner, &v);
        return Ok((key, v, true));
    }
    if let Some((_, fields)) = cg.record_layout(&owner) {
        let names: Vec<String> = fields.iter().map(|(f, _)| f.clone()).collect();
        if !cg.anys.rows.contains(&names) {
            // The checker rejects erasing an anonymous record precisely so
            // the candidate table stays complete; reaching here means it
            // leaked one through.
            return Err(CodegenError::invalid(format!(
                "cannot erase `{owner}`: its row {{ {} }} is not a declared record",
                names.join(", ")
            )));
        }
        let block = call_row_boxer(cg, &owner, &v)?;
        return Ok((DescKey::Row(names), block, true));
    }
    Ok((DescKey::Opaque(opaque_label(&owner)), v, true))
}

fn union_key(cg: &mut Codegen, owner: String, value: &Value) -> DescKey {
    // A union with no type parameters has one descriptor: its name is its
    // whole type ([TYPE-ANY-REIFIED]).
    let generic = family::is_generic(cg, &owner);
    let known = value.inferred_type.as_ref();
    let known = known.filter(|ty| generic && !osprey_types::has_type_var(ty));
    let inferred = known.map(|ty| {
        let key = format!("{ty:?}");
        drop(cg.anys.union_types.insert(key.clone(), ty.clone()));
        key
    });
    DescKey::Union(owner, inferred)
}

/// Owners whose heap layout is not the `{ i64 tag, fields… }` record block —
/// erasing one must never be walked as a row.
fn is_opaque_owner(owner: &str) -> bool {
    owner.is_empty()
        || owner == crate::collections::LIST_OWNER
        || crate::collections::is_map_owner(owner)
        || owner.starts_with("[]")
        || owner.starts_with(crate::collections::LIST_TAG)
        || owner.starts_with(crate::gpu::GPU_TAG)
        || owner == "GpuBuffer"
}

/// The rendering placeholder for an opaque owner. Truthful about the KIND of
/// value without pretending to know its contents — never the raw word.
fn opaque_label(owner: &str) -> &'static str {
    if owner.starts_with("[]") || owner.starts_with(crate::collections::LIST_TAG) {
        LIST_LABEL
    } else if crate::collections::is_map_owner(owner) {
        reified::MAP_LABEL
    } else if owner.starts_with(crate::gpu::GPU_TAG) || owner == "GpuBuffer" {
        GPU_LABEL
    } else if owner == crate::collections::LIST_OWNER {
        LIST_LABEL
    } else {
        "<handle>"
    }
}
