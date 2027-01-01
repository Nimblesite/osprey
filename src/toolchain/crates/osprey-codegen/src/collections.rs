//! List<T> and Map<K,V> builtins backed by the C runtime (`osprey_list_*` /
//! `osprey_map_*` in `libfiber_runtime`, whose signatures are the contract).
//! Element values cross the boundary as a uniform `i64`; pointers are
//! `ptrtoint`-boxed. List/Map handles are `i8*` tagged with their owner so the
//! `+` operator and `toString` can tell them from records. Implements
//! [TYPE-LIST-OPS], [TYPE-MAP-OPS], [BUILTIN-LIST], and [BUILTIN-MAP].

use crate::arc::versions;
use crate::builder::Codegen;
use crate::cast::coerce_to;
use crate::conv::box_to_i64;
use crate::error::{CodegenError, Result};
use crate::expr::gen_expr;
use crate::llty::{LType, Value};
use crate::loops::{close_list_loop, open_list_loop};
use osprey_ast::{Expr, NamedArgument};

mod maps;
pub(crate) use maps::{for_each_map_entry, gen_map_literal, merge_handles, runtime_map_get};
use maps::{map_contains, map_get, map_merge, map_remove, map_set, map_to_list};

/// The owner tag carried by runtime list / map handles.
pub(crate) const LIST_OWNER: &str = "List";
pub(crate) const MAP_OWNER: &str = "Map";

/// Owner-tag prefix marking a runtime list whose element type is known; the
/// suffix is the element's LLVM spelling (`List#double`), the same convention
/// GPU buffers (`Gpu#double`) and flat literals (`[]double`) use.
///
/// The list runtime stores every element as a uniform `i64` word, so this tag
/// is the ONLY surviving record of what that word means. Without it
/// `listGet([1.5, 2.5], 0)` handed back IEEE-754 bits typed as an `int` — a
/// `?: 0.0` default then failed to type — and `forEachList` printed
/// `4609434218613702656` for `1.5`. [BUILTIN-LIST-GET]
pub(crate) const LIST_TAG: &str = "List#";

/// The owner tag for a runtime list holding `elem` words.
pub(crate) fn list_owner(elem: Option<&str>) -> String {
    crate::llty::elem_tagged_owner(LIST_TAG, LIST_OWNER, elem)
}

/// Owner-tag prefix marking a runtime map whose VALUE type is known; the
/// suffix is the value's LLVM spelling (`Map#i8*`), the same convention runtime
/// lists (`List#double`) and flat literals (`[]double`) use.
///
/// The map runtime stores every value as a uniform `i64` word, so this tag is
/// the ONLY surviving record of what that word means. Without it `mapGet` typed
/// every value `int`: a `Map<string, string>` answered a `char*` as an integer
/// and `?: "none"` printed `0`, and a `float` value came back as its IEEE-754
/// bits. [BUILTIN-MAP-GET]
pub(crate) const MAP_TAG: &str = "Map#";

/// The owner tag for a runtime map holding `elem` value words.
pub(crate) fn map_owner(elem: Option<&str>) -> String {
    crate::llty::elem_tagged_owner(MAP_TAG, MAP_OWNER, elem)
}

/// Whether `owner` is `bare` itself or a `tag`-prefixed handle of the same
/// family — the one shape every `is_*_owner` check shares.
fn is_tagged_owner(owner: &str, bare: &str, tag: &str) -> bool {
    owner == bare || owner.starts_with(tag)
}

/// Whether an owner tag names a runtime map handle — value-typed (`Map#i8*`)
/// or bare.
pub(crate) fn is_map_owner(owner: &str) -> bool {
    is_tagged_owner(owner, MAP_OWNER, MAP_TAG)
}

/// The value descriptor recorded on a map handle's owner tag, if any.
pub(crate) fn tagged_map_elem(v: &Value) -> Option<String> {
    crate::llty::elem_of_tag(v, MAP_TAG)
}

/// Whether an owner tag names a runtime list handle — element-typed
/// (`List#double`) or bare.
pub(crate) fn is_list_owner(owner: &str) -> bool {
    is_tagged_owner(owner, LIST_OWNER, LIST_TAG)
}

/// The element descriptor recorded on a list handle's owner tag, if any.
pub(crate) fn tagged_elem(v: &Value) -> Option<String> {
    crate::llty::elem_of_tag(v, LIST_TAG)
}

/// One element word read out of `list`, recovered at its tagged element type —
/// what every consumer (a callback, a `?:` default, a `match` arm) must see
/// instead of the storage word [`LIST_TAG`].
pub(crate) fn elem_value(cg: &mut Codegen, list: &Value, raw: &str) -> Value {
    element_word(cg, list, raw, osprey_types::names::LIST, LIST_TAG)
}

pub(crate) fn map_elem_value(cg: &mut Codegen, map: &Value, raw: &str) -> Value {
    element_word(cg, map, raw, osprey_types::names::MAP, MAP_TAG)
}

fn element_word(
    cg: &mut Codegen,
    collection: &Value,
    raw: &str,
    container: &str,
    tag: &str,
) -> Value {
    let inferred = collection.element_type(container);
    if let Some(value) = crate::cast::result_element_word(cg, raw, inferred.as_ref()) {
        return value;
    }
    if let Some(ty) = collection
        .partly_known_payload(container)
        .filter(|_| inferred.is_none())
    {
        return crate::result::payload_word(cg, collection, raw, &ty);
    }
    let descriptor = crate::types::elem_tag(&cg.prog, inferred.as_ref())
        .or_else(|| crate::llty::elem_of_tag(collection, tag));
    let mut value = crate::conv::from_word(cg, raw, descriptor.as_deref());
    // Nothing types the elements of a `[]` that is used at more than one type:
    // what the element meets says what it is [TYPE-GENERICS-EMPTY].
    value.untyped_word =
        descriptor.is_none() && inferred.as_ref().is_none_or(osprey_types::has_type_var);
    value.inferred_type = inferred;
    value
}

/// A fresh list handle tagged with the element type of the list it derives
/// from (`listReverse`, `filterList`), or with the element it stores
/// (`listAppend`, a list literal).
pub(crate) fn derived_list(cg: &mut Codegen, operand: String, elem: Option<&str>) -> Value {
    own_handle(cg, Value::handle(operand, list_owner(elem)))
}

/// Dispatch a collection builtin by name, or `None` if `name` is not one.
pub(crate) fn r#gen(
    cg: &mut Codegen,
    name: &str,
    args: &[Expr],
    _named: &[NamedArgument],
) -> Result<Option<Value>> {
    let v = match name {
        "List" => list_empty(cg),
        "listLength" => list_length_call(cg, args)?,
        "listAppend" => list_insert(cg, "append", args)?,
        "listPrepend" => list_insert(cg, "prepend", args)?,
        "listConcat" => list_concat(cg, args)?,
        "listReverse" => one_list_handle(cg, "osprey_list_reverse", args)?,
        "listDrop" => list_drop(cg, args)?,
        "listTake" => list_slice(cg, args, None)?,
        "listSlice" => list_slice(cg, args, Some(1))?,
        "listSort" => one_list_handle(cg, "osprey_list_sort", args)?,
        "listGet" => list_get(cg, args)?,
        "listContains" => list_contains(cg, args)?,
        "structuralEquals" => crate::structural_equals::structural_equals(cg, args)?,
        "Map" => map_empty(cg),
        "mapLength" => one_list_i64(cg, "osprey_map_length", args)?,
        "mapSet" => map_set(cg, args)?,
        "mapGet" => map_get(cg, args)?,
        "mapContains" => map_contains(cg, args)?,
        "mapRemove" => map_remove(cg, args)?,
        "mapMerge" => map_merge(cg, args)?,
        "mapKeys" => map_to_list(cg, args, true)?,
        "mapValues" => map_to_list(cg, args, false)?,
        _ => return Ok(None),
    };
    Ok(Some(v))
}

/// The bare spec spellings whose meaning is fixed by the **receiver**, not by
/// the name: [BUILTIN-COLLECTION-LENGTH] and [BUILTIN-COLLECTION-ISEMPTY] give
/// `length` and `isEmpty` one spelling across `string`, `List<T>` and
/// `Map<K, V>`.
const RECEIVER_DIRECTED: [&str; 2] = ["length", "isEmpty"];

/// Dispatch a receiver-directed bare builtin, or `None` if `name` is not one.
///
/// The receiver is lowered EXACTLY ONCE and handed to the chosen runtime —
/// re-lowering it per candidate would duplicate its side effects. The
/// collection arms exist because sending a `List`/`Map` handle to the string
/// runtime reads an `i8*` heap pointer as a NUL-terminated string: a wrong
/// answer and an out-of-bounds read. A flat list *literal* is a third layout
/// and needs its own arm ([`crate::listlit::lit_length`]) — it is not an
/// `OspreyList` handle, so neither collection tag matches it.
pub(crate) fn gen_receiver_directed(
    cg: &mut Codegen,
    name: &str,
    args: &[Expr],
    named: &[NamedArgument],
) -> Result<Option<Value>> {
    if !RECEIVER_DIRECTED.contains(&name) {
        return Ok(None);
    }
    let e = crate::expr::first_arg(args, named)
        .ok_or_else(|| CodegenError::invalid(format!("{name} needs one argument")))?;
    let count = if let Some(count) = crate::iter::filtered_count(cg, e)? {
        count
    } else {
        let lowered = gen_expr(cg, e)?;
        if lowered.result_inner.is_some() {
            return Err(CodegenError::invalid(format!(
                "{name} cannot consume an unhandled Result"
            )));
        }
        let recv = lowered;
        match recv.osp_ty.as_deref() {
            Some(owner) if is_list_owner(owner) => handle_i64(cg, &recv, "osprey_list_length"),
            Some(o) if is_map_owner(o) => handle_i64(cg, &recv, "osprey_map_length"),
            _ => match crate::listlit::lit_length(cg, &recv) {
                Some(n) => n,
                None => return crate::strings::gen_size(cg, name, recv).map(Some),
            },
        }
    };
    Ok(Some(if name == "isEmpty" {
        let r = cg.emit_reg(format!("icmp eq i64 {}, 0", count.operand));
        Value::new(r, LType::I1)
    } else {
        count
    }))
}

/// `f(handle) -> i64` over an already-lowered collection handle.
fn handle_i64(cg: &mut Codegen, recv: &Value, cname: &str) -> Value {
    Value::new(cg.call("i64", cname, "i8*", &[&recv.operand]), LType::I64)
}

fn eval_arg(cg: &mut Codegen, args: &[Expr], i: usize) -> Result<Value> {
    let e = args
        .get(i)
        .ok_or_else(|| CodegenError::invalid("collection builtin: missing argument"))?;
    gen_expr(cg, e)
}

/// The `i`-th positional argument as an opaque `i8*` collection handle. A flat
/// list literal is rebuilt as a runtime list first — the list runtime cannot
/// read the literal layout ([`crate::listlit::to_runtime_list`]).
fn handle_arg(cg: &mut Codegen, args: &[Expr], i: usize) -> Result<Value> {
    let arg = eval_arg(cg, args, i)?;
    let v = crate::listlit::to_runtime_list(cg, arg);
    coerce_to(cg, v, LType::Ptr)
}

/// The `i`-th positional argument, evaluated without changing its Result
/// representation.
///
/// This is the element/key funnel, so it is where a nested flat literal
/// ESCAPES. The flat layout is a codegen-local optimization whose tag rides on
/// the value; once stored, the container is described by its TYPE alone, and
/// `List<List<int>>` promises runtime lists — a slot still holding a
/// `{ length, data }` block reaches `osprey_list_*` as an `OspreyList` and
/// segfaults ([`crate::listlit::escaping`]).
fn unboxed_arg(cg: &mut Codegen, args: &[Expr], i: usize) -> Result<Value> {
    let arg = eval_arg(cg, args, i)?;
    Ok(crate::listlit::escaping(cg, arg))
}

/// The `i`-th positional argument, boxed to the uniform `i64` element ABI.
pub(crate) fn boxed_arg(cg: &mut Codegen, args: &[Expr], i: usize) -> Result<Value> {
    let v = unboxed_arg(cg, args, i)?;
    if v.result_inner.is_some() {
        return Err(CodegenError::invalid(
            "an index or map key cannot be an unhandled Result",
        ));
    }
    Ok(box_to_i64(cg, v))
}

/// The runtime's element-kind flag for a value about to be stored: `"1"` when
/// its inferred type is a managed pointer, `"0"` for a scalar. The container
/// records it and walks exactly the slots it names when it dies — releasing a
/// type-blind `i64` that happened to collide with a live heap address would be
/// a use-after-free. Keyed on the same static type the dup below is.
pub(crate) fn managed_flag(v: &Value) -> &'static str {
    if v.ty.is_managed_ptr() {
        "1"
    } else {
        "0"
    }
}

/// An element/key the container will STORE, paired with its [`managed_flag`].
/// Insertion TRANSFERS the reference, so dup managed values here — before the
/// pointer is erased into the `i64` element ABI and the region drop can reclaim
/// them [GC-ARC-PERCEUS]. Callers must lower every sibling argument BEFORE
/// calling this so an abort in a later argument still drops earlier ones.
///
/// A `Result` is stored as its own block, as a list literal stores one; the
/// container's element type reads it back ([`element_word`]).
fn stored_element(cg: &mut Codegen, v: Value) -> (Value, &'static str) {
    let v = crate::cast::erase_result(cg, v);
    let flag = managed_flag(&v);
    // A fresh element, or a binding at its last use, moves into the container.
    crate::arc::transfer_or_retain(cg, &v);
    (box_to_i64(cg, v), flag)
}

/// Own a fresh runtime container handle: every `osprey_list_*`/`osprey_map_*`
/// producer returns +1 (fresh allocations; alias returns retain-on-return and
/// the empty singletons are immortal (`memory_arc.c`, [GC-ARC-PERCEUS]).
fn own_handle(cg: &mut Codegen, v: Value) -> Value {
    crate::arc::own(cg, &v);
    v
}

fn list_empty(cg: &mut Codegen) -> Value {
    let v = Value::handle(cg.call("i8*", "osprey_list_empty", "", &[]), LIST_OWNER);
    own_handle(cg, v)
}

fn map_empty(cg: &mut Codegen) -> Value {
    // OSPREY_KEY_STRING = 1 (Map() defaults to string keys).
    let v = Value::handle(cg.call("i8*", "osprey_map_empty", "i32", &["1"]), MAP_OWNER);
    own_handle(cg, v)
}

/// `listLength(xs)` — fuse `listLength(filterList(xs, pred))` into a single
/// allocation-free counting pass, matching `length(filterList(...))` (#565).
fn list_length_call(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    if let [expr] = args
        && let Some(count) = crate::iter::filtered_count(cg, expr)?
    {
        return Ok(count);
    }
    one_list_i64(cg, "osprey_list_length", args)
}

/// `f(handle) -> int`.
fn one_list_i64(cg: &mut Codegen, cname: &str, args: &[Expr]) -> Result<Value> {
    let h = handle_arg(cg, args, 0)?;
    let r = cg.call("i64", cname, "i8*", &[&h.operand]);
    Ok(Value::new(r, LType::I64))
}

/// `f(handle) -> handle`. The result holds the source's own elements, so it
/// keeps the source's element tag.
fn one_list_handle(cg: &mut Codegen, cname: &str, args: &[Expr]) -> Result<Value> {
    let h = handle_arg(cg, args, 0)?;
    Ok(derive_list(cg, &h, cname, "i8*", &[&h.operand]))
}

/// `listDrop(xs, n)`: the list after its first `n` elements, an O(1) header
/// over `xs`'s own trie, or in-place offset bump on an owned flat accumulator
/// ([BUILTIN-LIST-DROP], #511, #565).
fn list_drop(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let h = handle_arg(cg, args, 0)?;
    let n = boxed_arg(cg, args, 1)?;
    let input = crate::iter::nth(args, 0)?;
    if let Some(made) = crate::tco::accumulator::owned_made(cg, input)
        && versions::give(cg, &h).is_none()
    {
        let r = cg.call(
            "i8*",
            "osprey_list_drop_take_owned",
            "i8*, i64, i8**",
            &[&h.operand, &n.operand, &made],
        );
        return Ok(derived_list(cg, r, list_elem_tag(cg, &h).as_deref()));
    }
    Ok(derive_list(
        cg,
        &h,
        "osprey_list_drop",
        "i8*, i64",
        &[&h.operand, &n.operand],
    ))
}

/// `listSlice(xs, start, stop)`, and `listTake(xs, n)` as the slice from 0: an
/// O(1) header over `xs`'s own trie ([BUILTIN-LIST-SLICE], [BUILTIN-LIST-TAKE],
/// #511). `start` is the argument holding the first bound, when there is one.
fn list_slice(cg: &mut Codegen, args: &[Expr], start: Option<usize>) -> Result<Value> {
    let h = handle_arg(cg, args, 0)?;
    let lo = match start {
        Some(at) => boxed_arg(cg, args, at)?.operand,
        None => "0".to_owned(),
    };
    let hi = boxed_arg(cg, args, start.map_or(1, |at| at + 1))?;
    Ok(derive_list(
        cg,
        &h,
        "osprey_list_slice",
        "i8*, i64, i64",
        &[&h.operand, &lo, &hi.operand],
    ))
}

/// Element tag a list handle records: the checker's annotation on the receiver
/// first (resolving aliases), else the element tag on its owner handle.
fn list_elem_tag(cg: &Codegen, h: &Value) -> Option<String> {
    crate::types::elem_tag(&cg.prog, h.element_type(osprey_types::names::LIST).as_ref())
        .or_else(|| tagged_elem(h))
}

/// Call `cname`, which returns a new list derived from `h` (+1), handing it
/// `h` as its source version.
fn derive_list(cg: &mut Codegen, h: &Value, cname: &str, sig: &str, operands: &[&str]) -> Value {
    let source = versions::take_source(cg, h.clone());
    let r = cg.call("i8*", cname, sig, operands);
    versions::release_source(cg, &source);
    derived_list(cg, r, list_elem_tag(cg, h).as_deref())
}

/// `f(handle, element, elem_managed) -> handle` — `listAppend` / `listPrepend`.
/// The element is STORED, so it is dup'd and the new list records its kind.
/// The element's own type tags the result, so `listAppend(List(), 1.5)` yields
/// a `List<float>` that reads back as one. When the target list holds `any`
/// elements, concrete values are boxed into an `AnyBox` before storage
/// ([TYPE-ANY], #547).
fn list_insert(cg: &mut Codegen, op: &str, args: &[Expr]) -> Result<Value> {
    let h = handle_arg(cg, args, 0)?;
    let x = unboxed_arg(cg, args, 1)?;
    let elem = list_elem_tag(cg, &h).or_else(|| crate::llty::elem_spelling(&x));
    let x = if elem.as_deref() == Some(crate::llty::ANY_TAG_SPELLING) {
        coerce_to(cg, x, LType::Any)?
    } else {
        let sized = elem.as_deref().and_then(crate::llty::sized_of_spelling);
        crate::conv::fit_literal(cg, x, sized)?
    };
    let (x, managed) = stored_element(cg, x);
    let operands = [h.operand.as_str(), x.operand.as_str(), managed];
    let input = crate::iter::nth(args, 0)?;
    let moved = crate::tco::accumulator::record::movable(cg, input);
    let Some(source) = (!moved).then(|| versions::give(cg, &h)).flatten() else {
        let r = crate::tco::accumulator::insert(cg, op, input, &operands);
        return Ok(derived_list(cg, r, elem.as_deref()));
    };
    let r = cg.call(
        "i8*",
        &format!("osprey_list_{op}_of"),
        "i8*, i64, i32",
        &operands,
    );
    versions::release_source(cg, &source);
    Ok(derived_list(cg, r, elem.as_deref()))
}

/// A binary runtime op on two collection-handle arguments → a new handle
/// (`listConcat`, `mapMerge`): evaluate both, then [`combine_handles`].
/// A runtime op combining two collection handles into a new one — the body
/// behind both list concat and map merge.
fn combine_handles(cg: &mut Codegen, a: &Value, b: &Value, cname: &str, owner: &str) -> Value {
    let first = versions::take_source(cg, a.clone());
    let second = versions::take_source(cg, b.clone());
    let r = cg.call("i8*", cname, "i8*, i8*", &[&a.operand, &b.operand]);
    versions::release_source(cg, &first);
    versions::release_source(cg, &second);
    let mut v = Value::handle(r, owner);
    // `a + b` has no type of its own on record, and what its owner tag cannot
    // spell, such as a `Result` element, is read back by it.
    v.inferred_type = a.inferred_type.clone().or_else(|| b.inferred_type.clone());
    own_handle(cg, v)
}

/// `listConcat(a, b)` — the two lists' elements in one list, or in-place flat
/// append when `a` is an owned accumulator version (#565).
fn list_concat(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let a = handle_arg(cg, args, 0)?;
    let b = handle_arg(cg, args, 1)?;
    let left_expr = crate::iter::nth(args, 0)?;
    if let Some(made) = crate::tco::accumulator::owned_made(cg, left_expr)
        && versions::give(cg, &a).is_none()
    {
        let second = versions::take_source(cg, b.clone());
        let r = cg.call(
            "i8*",
            "osprey_list_concat_take_owned",
            "i8*, i8*, i8**",
            &[&a.operand, &b.operand, &made],
        );
        versions::release_source(cg, &second);
        let owner = list_owner(
            list_elem_tag(cg, &a)
                .or_else(|| list_elem_tag(cg, &b))
                .as_deref(),
        );
        return Ok(own_handle(cg, Value::handle(r, &owner)));
    }
    Ok(concat_handles(cg, &a, &b))
}

/// Emit `osprey_list_concat` on two already-evaluated list handles. Both hold
/// the same element type, so either operand's tag types the result.
pub(crate) fn concat_handles(cg: &mut Codegen, a: &Value, b: &Value) -> Value {
    let owner = list_owner(
        list_elem_tag(cg, a)
            .or_else(|| list_elem_tag(cg, b))
            .as_deref(),
    );
    combine_handles(cg, a, b, "osprey_list_concat", &owner)
}

/// `listGet(l, i) -> Result<T, _>` gated on `osprey_list_in_bounds`.
fn list_get(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let (l, i) = list_get_operands(cg, args)?;
    runtime_list_get(cg, &l, &i)
}

/// `listGet`'s list handle and boxed index, evaluated left to right.
pub(crate) fn list_get_operands(cg: &mut Codegen, args: &[Expr]) -> Result<(Value, Value)> {
    let l = handle_arg(cg, args, 0)?;
    let i = boxed_arg(cg, args, 1)?;
    Ok((l, i))
}

/// Single-call runtime read (`osprey_list_try_get` / `osprey_map_try_get`):
/// zero-initializes the out-slot so the Error path never loads undef, calls
/// `try_fn(handle, key, &slot)`, and returns `(found_i32, loaded_word)`.
pub(crate) fn try_read(
    cg: &mut Codegen,
    handle: &Value,
    key: &str,
    try_fn: &str,
) -> (String, String) {
    let slot = cg.hoist_slot("i64");
    cg.emit(format!("store i64 0, i64* {slot}"));
    let args = [handle.operand.as_str(), key, slot.as_str()];
    let open = cg.call("i32", try_fn, "i8*, i64, i64*", &args);
    let word = cg.emit_reg(format!("load i64, i64* {slot}"));
    (open, word)
}

/// Shared runtime list read → `Result<T, _>` via single-call `osprey_list_try_get` (#520).
/// Both spellings of [BUILTIN-LIST-GET] land here — `listGet(xs, i)` and the
/// `xs[i]` form once its target turns out to be a runtime handle rather than a
/// flat literal — so the two cannot drift apart.
pub(crate) fn runtime_list_get(cg: &mut Codegen, l: &Value, i: &Value) -> Result<Value> {
    let (inb, raw) = crate::list_cursor::read(cg, l, &i.operand);
    // The success payload is the ELEMENT's type, not the storage word's, so a
    // `List<float>` yields `Result<float, _>` [`LIST_TAG`].
    let value = elem_value(cg, l, &raw);
    let ok = cg.emit_reg(format!("icmp ne i32 {inb}, 0"));
    crate::arc::reading(cg);
    crate::result::make_list_read(cg, &ok, value, &i.operand, |cg| list_length(cg, l))
}

/// The `i64` length of the runtime list `l`.
pub(crate) fn list_length(cg: &mut Codegen, l: &Value) -> String {
    cg.call("i64", "osprey_list_length", "i8*", &[&l.operand])
}

/// `listContains(l, x) -> bool`: linear scan, content-equality for strings.
fn list_contains(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let l = handle_arg(cg, args, 0)?;
    let needle_e = args
        .get(1)
        .ok_or_else(|| CodegenError::invalid("listContains: missing argument"))?;
    let needle = gen_expr(cg, needle_e)?;
    if needle.result_inner.is_some() {
        return Err(CodegenError::unsupported(
            "listContains cannot compare an unhandled Result element",
        ));
    }
    let boxed = box_to_i64(cg, needle.clone());

    let res = cg.hoist_slot("i1");
    cg.emit(format!("store i1 0, i1* {res}"));

    let lp = open_list_loop(cg, &l);
    let eq = element_equals(cg, &lp.elem, &needle, &boxed.operand);
    let cont = cg.open_guard(&eq);
    cg.emit(format!("store i1 1, i1* {res}"));
    cg.emit(format!("br label %{cont}"));
    cg.start_block(&cont);
    close_list_loop(cg, &lp);

    let out = cg.emit_reg(format!("load i1, i1* {res}"));
    Ok(Value::new(out, LType::I1))
}

/// Whether one stored element word equals the needle, by the same `==` the
/// operator uses ([BOOL-EQUALITY], [BUILTIN-LIST-CONTAINS]): strings by bytes,
/// floats under [FLOAT-COMPARE] so NaN is never found, and every other decided
/// element (int, bool, payload-free variant) by its word.
fn element_equals(cg: &mut Codegen, elem: &str, needle: &Value, boxed: &str) -> String {
    let eq = cg.fresh_reg();
    match needle.ty {
        LType::Str => {
            let ep = cg.emit_reg(format!("inttoptr i64 {elem} to i8*"));
            let c = cg.call(
                "i32",
                "osp_string_compare",
                "i8*, i8*",
                &[&ep, &needle.operand],
            );
            cg.emit(format!("{eq} = icmp eq i32 {c}, 0"));
        }
        LType::F64 => {
            let ed = cg.emit_reg(format!("bitcast i64 {elem} to double"));
            cg.emit(format!("{eq} = fcmp oeq double {ed}, {}", needle.operand));
        }
        _ => cg.emit(format!("{eq} = icmp eq i64 {elem}, {boxed}")),
    }
    eq
}

/// Start a runtime list builder with a literal or inherited element flag.
/// Use `"0"` when the first push will supply the element kind. Owned in the
/// enclosing ARC frame so aborting before [`list_builder_seal`] releases the
/// builder, its trie nodes, and its pushed elements without touching any outer
/// live builder [GC-ARC-PERCEUS] [MULTI-COST-ABORT].
pub(crate) fn list_builder_new_of(cg: &mut Codegen, managed: &str) -> String {
    let bld = cg.call("i8*", "osprey_list_builder_new_of", "i32", &[managed]);
    crate::arc::own(cg, &Value::new(bld.clone(), LType::Ptr));
    bld
}

/// Push an element the builder TAKES OVER (the caller already dup'd it),
/// latching the builder's element kind.
pub(crate) fn list_builder_push(cg: &mut Codegen, bld: &str, elem: &str, managed: &str) {
    cg.call_void(
        "osprey_list_builder_push_of",
        "i8*, i64, i32",
        &[bld, elem, managed],
    );
}

/// Push an element BORROWED out of another container. The runtime dups it per
/// the builder's own element kind — a conditional the flag only knows at run
/// time when it came from a source handle. [GC-ARC-PERCEUS]
pub(crate) fn list_builder_push_borrowed(cg: &mut Codegen, bld: &str, elem: &str) {
    cg.call_void(
        "osprey_list_builder_push_borrowed",
        "i8*, i64",
        &[bld, elem],
    );
}

pub(crate) fn list_builder_seal(cg: &mut Codegen, bld: &str) -> Value {
    crate::arc::detach_entry(cg, bld);
    let v = Value::handle(
        cg.call("i8*", "osprey_list_builder_seal", "i8*", &[bld]),
        LIST_OWNER,
    );
    own_handle(cg, v)
}
