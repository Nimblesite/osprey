//! Runtime map construction, lookup, mutation and iteration.
use super::{
    boxed_arg, combine_handles, element_word, gated_read, handle_arg, list_builder_new_of,
    list_builder_push_borrowed, list_builder_seal, list_owner, managed_flag, map_owner, own_handle,
    stored_boxed_arg, stored_element, tagged_map_elem, unboxed_arg, MAP_TAG,
};
use crate::arc::versions;
use crate::builder::Codegen;
use crate::cast::coerce_to;
use crate::conv::box_to_i64;
use crate::error::{CodegenError, Result};
use crate::expr::gen_expr;
use crate::llty::{LType, Value};
use osprey_ast::Expr;
use osprey_types::numeric::Numeric;

/// `mapSet(m, k, v) -> Map`. Both key and value are STORED; the key's kind is
/// already carried by the map's `OspreyKeyType`, so only the value's flag
/// crosses.
pub(super) fn map_set(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let m = handle_arg(cg, args, 0)?;
    let (k, _) = stored_boxed_arg(cg, args, 1)?;
    // Read the value's type BEFORE the `i64` erasure: it is what the new
    // handle's tag records, and the only place it is still visible. A literal
    // still spelled at its default type is fitted to the width the map already
    // records, so `Map<string, float32>` never stores double bits
    // ([TYPE-NUMERIC-WORD]).
    let raw = unboxed_arg(cg, args, 2)?;
    let raw = crate::conv::fit_literal(cg, raw, map_value_numeric(cg, &m))?;
    let elem = crate::llty::elem_spelling(&raw).or_else(|| tagged_map_elem(&m));
    let (v, managed) = stored_element(cg, raw)?;
    let operands = [
        m.operand.as_str(),
        k.operand.as_str(),
        v.operand.as_str(),
        managed,
    ];
    let owned = |cg: &mut Codegen, r| own_handle(cg, Value::handle(r, map_owner(elem.as_deref())));
    let Some(source) = versions::give(cg, &m) else {
        let r = cg.call(
            "i8*",
            "osprey_map_set_take",
            "i8*, i64, i64, i32",
            &operands,
        );
        return Ok(owned(cg, r));
    };
    let r = cg.call("i8*", "osprey_map_set_of", "i8*, i64, i64, i32", &operands);
    versions::release_source(cg, &source);
    Ok(owned(cg, r))
}

/// The sized numeric value type a map's handle records: the checker's
/// annotation on the receiver first, else the element tag an earlier entry
/// established ([TYPE-NUMERIC-WORD]: a sized value element boxes at its own
/// width, so a literal's default spelling must not stand).
fn map_value_numeric(cg: &Codegen, m: &Value) -> Option<Numeric> {
    let annotated = m.inferred_type.as_ref().and_then(|ty| match ty {
        osprey_types::Type::Con { name, args } if name == osprey_types::names::MAP => args.get(1),
        _ => None,
    });
    let tag = annotated
        .and_then(|ty| crate::types::elem_tag(&cg.prog, Some(ty)))
        .or_else(|| tagged_map_elem(m))?;
    crate::llty::sized_of_spelling(&tag)
}

/// A map runtime op on `(map handle, boxed key)` — the shared shape of
/// `mapRemove` and `mapContains`: evaluate both arguments, then emit the call
/// on their `i8*, i64` words. Returns the handle (its tag still carries the
/// value type) and the call result.
fn map_key_op(cg: &mut Codegen, args: &[Expr], ret: &str, name: &str) -> Result<(Value, String)> {
    let m = handle_arg(cg, args, 0)?;
    let k = boxed_arg(cg, args, 1)?;
    let r = cg.call(ret, name, "i8*, i64", &[&m.operand, &k.operand]);
    Ok((m, r))
}

/// `mapRemove(m, k) -> Map`.
pub(super) fn map_remove(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let m = handle_arg(cg, args, 0)?;
    let k = boxed_arg(cg, args, 1)?;
    let source = versions::take_source(cg, m.clone());
    let r = cg.call(
        "i8*",
        "osprey_map_remove",
        "i8*, i64",
        &[&m.operand, &k.operand],
    );
    versions::release_source(cg, &source);
    Ok(own_handle(
        cg,
        Value::handle(r, map_owner(tagged_map_elem(&m).as_deref())),
    ))
}

/// `mapContains(m, k) -> bool`.
pub(super) fn map_contains(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let (_, raw) = map_key_op(cg, args, "i32", "osprey_map_contains")?;
    let r = cg.emit_reg(format!("icmp ne i32 {raw}, 0"));
    Ok(Value::new(r, LType::I1))
}

/// `mapGet(m, k) -> Result<V, _>` gated on `osprey_map_contains`.
/// Implements [TYPE-MAP-LOOKUP] and [BUILTIN-MAP-GET].
pub(super) fn map_get(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let m = handle_arg(cg, args, 0)?;
    let k = boxed_arg(cg, args, 1)?;
    runtime_map_get(cg, &m, &k)
}

/// `mapMerge(a, b) -> Map`, carrying whichever operand still knows the value
/// type — an empty `Map()` operand carries none.
pub(super) fn map_merge(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let a = handle_arg(cg, args, 0)?;
    let b = handle_arg(cg, args, 1)?;
    Ok(merge_handles(cg, &a, &b))
}

/// Emit `osprey_map_merge` on two already-evaluated map handles.
pub(crate) fn merge_handles(cg: &mut Codegen, a: &Value, b: &Value) -> Value {
    let owner = map_owner(tagged_map_elem(a).or_else(|| tagged_map_elem(b)).as_deref());
    combine_handles(cg, a, b, "osprey_map_merge", &owner)
}

/// `mapKeys`/`mapValues` → a `List` built by iterating the map.
pub(super) fn map_to_list(cg: &mut Codegen, args: &[Expr], take_key: bool) -> Result<Value> {
    let m = handle_arg(cg, args, 0)?;
    // The produced list OWNS its elements while the map still holds its own,
    // so the builder inherits the map's element kind and dups every entry it
    // copies out — without that the temporary list's death would free the
    // map's keys/values [GC-ARC-PERCEUS].
    let kind = if take_key {
        "osprey_map_key_managed"
    } else {
        "osprey_map_value_managed"
    };
    let managed = cg.call("i32", kind, "i8*", &[&m.operand]);
    let bld = list_builder_new_of(cg, &managed);
    let iter = cg.call("i8*", "osprey_map_iter_new", "i8*", &[&m.operand]);
    let kp = cg.hoist_slot("i64");
    let vp = cg.hoist_slot("i64");

    let cond = cg.fresh_label();
    let body = cg.fresh_label();
    let endl = cg.fresh_label();
    cg.emit(format!("br label %{cond}"));

    cg.start_block(&cond);
    let has = cg.call(
        "i32",
        "osprey_map_iter_next",
        "i8*, i64*, i64*",
        &[&iter, &kp, &vp],
    );
    let more = cg.emit_reg(format!("icmp ne i32 {has}, 0"));
    cg.emit(format!("br i1 {more}, label %{body}, label %{endl}"));

    cg.start_block(&body);
    let slot = if take_key { &kp } else { &vp };
    let elem = cg.emit_reg(format!("load i64, i64* {slot}"));
    list_builder_push_borrowed(cg, &bld, &elem);
    cg.emit(format!("br label %{cond}"));

    cg.start_block(&endl);
    // The cursor borrows the map and is dead once the walk ends; without this
    // every mapKeys/mapValues call leaks one OspreyMapIter on every backend.
    cg.call_void("osprey_map_iter_free", "i8*", &[&iter]);
    // Keys are the map's own string keys; values are whatever its tag records.
    // The produced list must say so, or its elements read back as raw words
    // [`LIST_TAG`].
    let elem = if take_key {
        Some(LType::Str.as_str().to_string())
    } else {
        tagged_map_elem(&m)
    };
    // The list keeps the map's own keys or values, so the map gives way.
    let source = versions::take_element_source(cg, &m, elem.as_deref());
    let list = list_builder_seal(cg, &bld);
    versions::release_source(cg, &source);
    Ok(list.with_owner(Some(list_owner(elem.as_deref()))))
}

/// `{ k: v, … }` — build a runtime string-key map [TYPE-MAP-LITERAL].
pub(crate) fn gen_map_literal(cg: &mut Codegen, entries: &[osprey_ast::MapEntry]) -> Result<Value> {
    // OSPREY_KEY_STRING = 1.
    let bld = cg.call("i8*", "osprey_map_builder_new", "i32", &["1"]);
    // The sealed handle's tag records the entries' value type; an empty
    // literal has none to record [`MAP_TAG`].
    let mut elem: Option<String> = None;
    // Every entry's built type, so a later entry that fixes a hole an earlier
    // one left open (`None` then `Some { value: 65 }`) decides the literal's
    // type ([TYPE-ANY-REIFIED]).
    let mut built: Vec<osprey_types::Type> = Vec::new();
    for e in entries {
        let k = gen_expr(cg, &e.key)?;
        let k = coerce_to(cg, k, LType::Str)?;
        // The map stores both key and value: dup before the i64 erasure, and
        // hand the value's kind over so the sealed map walks it on death
        // (see stored_boxed_arg) [GC-ARC-PERCEUS].
        crate::arc::transfer_or_retain(cg, &k);
        let k = box_to_i64(cg, k);
        // Stored, so a nested literal escapes into its slot for the same
        // reason it does in [`unboxed_arg`].
        let raw = gen_expr(cg, &e.value)?;
        let v = crate::listlit::escaping(cg, raw);
        if v.result_inner.is_some() {
            return Err(CodegenError::unsupported(
                "Result-valued map entries are not yet supported; handle the Result before storing it",
            ));
        }
        // The first entry fixes the value's width; a later literal still
        // spelled at its default type is fitted to it, so every entry boxes
        // at the width the map's tag will record ([TYPE-NUMERIC-WORD]).
        let established = elem.as_deref().and_then(crate::llty::sized_of_spelling);
        let v = crate::conv::fit_literal(cg, v, established)?;
        let managed = managed_flag(&v);
        crate::arc::transfer_or_retain(cg, &v);
        elem = crate::llty::elem_spelling(&v);
        built.extend(built_type(&v));
        let v = box_to_i64(cg, v);
        cg.call_void(
            "osprey_map_builder_put_of",
            "i8*, i64, i64, i32",
            &[&bld, &k.operand, &v.operand, managed],
        );
    }
    let sealed = cg.call("i8*", "osprey_map_builder_seal", "i8*", &[&bld]);
    let mut made = Value::handle(sealed, map_owner(elem.as_deref()));
    made.reified = literal_value_type(&built).map(|value| {
        let key = osprey_types::Type::con(osprey_types::names::STRING, Vec::new());
        osprey_types::Type::con(osprey_types::names::MAP, vec![key, value])
    });
    Ok(own_handle(cg, made))
}

/// A map literal's value type from its entries' built types: a complete one
/// when any entry has it, else the half-known type every entry agrees on.
/// Entries that leave different holes open give no type, because a hole the
/// literal tagged open would let an `any` arm accept a payload of another type.
fn literal_value_type(built: &[osprey_types::Type]) -> Option<osprey_types::Type> {
    let complete = built
        .iter()
        .find(|ty| !osprey_types::has_type_var(ty))
        .cloned();
    let first = built.first().cloned();
    complete.or_else(|| first.filter(|ty| built.iter().all(|other| other == ty)))
}

/// The type a value written into a literal is known to have, complete or
/// half-known.
fn built_type(v: &Value) -> Option<osprey_types::Type> {
    v.semantic_type().or_else(|| v.half_known().cloned())
}

/// Shared runtime map lookup → `Result<V, _>` (also used by `m[key]` indexing).
pub(crate) fn runtime_map_get(cg: &mut Codegen, m: &Value, k: &Value) -> Result<Value> {
    let (has, got) = gated_read(cg, m, k, "osprey_map_contains", "osprey_map_get");
    // The success payload is the VALUE's type, not the storage word's, so a
    // `Map<string, string>` yields `Result<string, _>` [`MAP_TAG`].
    let value = element_word(cg, m, &got, osprey_types::names::MAP, MAP_TAG);
    let inner = value.ty;
    let is_err = cg.emit_reg(format!("icmp eq i32 {has}, 0"));
    crate::arc::reading(cg);
    crate::result::make_result_if_err(cg, value, inner, &is_err, Some("mapGet: key not found"))
}
