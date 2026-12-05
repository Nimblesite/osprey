//! Iterator builtins: integer `range`, the stream-fused higher-order operations
//! (`map`/`filter`/`forEach`/`fold`/`toList`) and the eager list operations
//! (`forEachList`/`mapList`/`filterList`/`foldList`/`listSortBy`). A range is a stack
//! `{ i64, i64 }` (start, end); `map`/`filter` record a stage on the iterator
//! they are applied to ([`stages`]); the consuming `forEach`/`fold`/`toList`
//! emits one counted loop replaying those stages, so no intermediate
//! collection is ever materialised.
//! Implements [BUILTIN-ITER], [BUILTIN-ITER-RANGE], [BUILTIN-ITER-MAP],
//! [BUILTIN-ITER-FILTER], [BUILTIN-ITER-FOREACH], [BUILTIN-ITER-FOLD],
//! [BUILTIN-ITER-TOLIST], [BUILTIN-ITER-FUSION] and [BUILTIN-LIST-FOREACH].

use crate::builder::{Codegen, FnSig};
use crate::conv::{as_i64, box_to_i64};
use crate::error::{CodegenError, Result};
use crate::expr::{apply_lambda_values, call_with_values, gen_expr};
use crate::llty::{LType, Value};
use crate::loops::{close_list_loop, close_range_loop, open_list_loop, open_range_loop, ListLoop};
use osprey_ast::{Expr, NamedArgument, Parameter, Position};

mod sort_by;
mod stages;
use stages::{branch_on_predicate, plain_range_list, record};
pub(crate) use stages::{filtered_count, reject_escape, replay, stage_aliases, stages_of};

const RANGE_TY: &str = "{ i64, i64 }";
pub(crate) const RANGE_OWNER: &str = "Range";

/// A recorded stream-fusion stage.
#[derive(Clone)]
pub(crate) struct IterOp {
    pub map: bool, // true = map (transform), false = filter (predicate)
    pub cb: Callback,
}

/// An iterator callback in any of its three spellings.
#[derive(Clone)]
pub(crate) enum Callback {
    /// A top-level function/builtin name — a direct call.
    Named(String),
    /// An inline (or let-bound) lambda — beta-reduced per element, so its
    /// captures resolve in the enclosing scope. The position is the key its
    /// declared parameter types are published under, so a function-typed
    /// parameter still lowers to an indirect call ([`crate::expr`]).
    Lambda(Vec<Parameter>, Expr, Option<FnSig>, Option<Position>),
    /// A lambda that reads the environment it was defined in, not the scope
    /// applying it: a let-bound inline lambda, or a recorded stage, which may
    /// run in a later statement ([`crate::closure::Environment`]).
    Closed(
        crate::closure::Environment,
        Vec<Parameter>,
        Expr,
        Option<FnSig>,
        Option<Position>,
    ),
    /// A function-typed local (closure value) — called through its cell.
    Local(String, FnSig),
    /// A computed closure value (a call result like `makeAdder(1)` or a field
    /// access like `cfg.processor`) — already evaluated to a handle operand,
    /// called through its cell per element.
    Value(String, FnSig),
    /// A kernel lifted to a module-scope function with the flat scalar ABI
    /// [GPU-KERNEL-EXTRACT] — called by symbol, with the loop-invariant free
    /// variables re-passed as leading arguments at every element.
    Extracted(crate::gpu_kernel::Extracted),
}

mod callback;
pub(crate) use callback::of as callback_of;

/// Apply a callback to already-evaluated argument values.
pub(crate) fn invoke(cg: &mut Codegen, cb: &Callback, args: Vec<Value>) -> Result<Value> {
    match cb {
        Callback::Named(name) => call_with_values(cg, name, args),
        Callback::Lambda(params, body, sig, position) => {
            apply_lambda_values(cg, params, body, args, sig.as_ref(), *position)
        }
        Callback::Closed(env, params, body, sig, position) => {
            crate::closure::within_env(cg, env, body, |cg| {
                apply_lambda_values(cg, params, body, args, sig.as_ref(), *position)
            })
        }
        Callback::Local(name, sig) => {
            let handle = cg.lookup(name).ok_or_else(|| CodegenError::unknown(name))?;
            let typed = crate::closure::coerce_closure_args(cg, sig, args)?;
            Ok(crate::closure::cell_call(cg, &handle.operand, sig, &typed))
        }
        Callback::Value(operand, sig) => {
            let typed = crate::closure::coerce_closure_args(cg, sig, args)?;
            Ok(crate::closure::cell_call(cg, operand, sig, &typed))
        }
        Callback::Extracted(kernel) => crate::gpu_kernel::extracted_call(cg, kernel, args),
    }
}

/// Dispatch an iterator builtin by name, or `None` if `name` is not one.
pub(crate) fn r#gen(
    cg: &mut Codegen,
    name: &str,
    args: &[Expr],
    _named: &[NamedArgument],
) -> Result<Option<Value>> {
    let v = match name {
        "range" => range(cg, args)?,
        "map" => record(cg, args, true)?,
        "filter" => record(cg, args, false)?,
        "forEach" => for_each(cg, args)?,
        "fold" => fold(cg, args)?,
        "toList" => to_list(cg, args)?,
        "forEachList" => for_each_list(cg, args)?,
        "mapList" => list_builder(cg, args, false)?,
        "filterList" => list_builder(cg, args, true)?,
        "foldList" => fold_list(cg, args)?,
        "listSortBy" => sort_by::r#gen(cg, args)?,
        _ => return Ok(None),
    };
    Ok(Some(v))
}

pub(crate) fn nth(args: &[Expr], i: usize) -> Result<&Expr> {
    args.get(i)
        .ok_or_else(|| CodegenError::invalid("iterator builtin: missing argument"))
}

/// `range(start, end)` → a `{ start, end }` block (half-open, step 1).
fn range(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let s = gen_expr(cg, nth(args, 0)?)?;
    let s = as_i64(cg, s)?;
    let e = gen_expr(cg, nth(args, 1)?)?;
    let e = as_i64(cg, e)?;
    let obj = cg.malloc_struct(RANGE_TY, crate::meta::KIND_RAW);
    crate::aggregate::store_field(cg, RANGE_TY, &obj, 0, LType::I64, &s.operand);
    crate::aggregate::store_field(cg, RANGE_TY, &obj, 1, LType::I64, &e.operand);
    let range = Value::handle(obj, RANGE_OWNER);
    crate::arc::own(cg, &range);
    Ok(range)
}

/// Load a range block's `(start, end)` bounds.
pub(crate) fn bounds(cg: &mut Codegen, range: &Value) -> (String, String) {
    let s = crate::aggregate::load_field(cg, RANGE_TY, &range.operand, 0, LType::I64);
    let e = crate::aggregate::load_field(cg, RANGE_TY, &range.operand, 1, LType::I64);
    (s, e)
}

/// Run a counted loop over `range`, replaying its map/filter stages and
/// handing each surviving element to `body` inside its own ARC region: values
/// the body owns drop before the back-edge, so slots are reusable next
/// iteration [GC-ARC-PERCEUS]. Every consuming iterator combinator lands here.
fn each_range_elem(
    cg: &mut Codegen,
    range: &Value,
    body: impl FnOnce(&mut Codegen, Value) -> Result<()>,
) -> Result<()> {
    let stages = stages_of(cg, range);
    let (start, end) = bounds(cg, range);
    let lp = open_range_loop(cg, &start, &end);
    crate::arc::push_frame(cg, crate::arc::FrameKind::Scope);
    let elem = replay(cg, &stages, Value::new(lp.i.clone(), LType::I64), &lp.incr)?;
    body(cg, elem)?;
    crate::arc::pop_frame(cg);
    close_range_loop(cg, &lp);
    Ok(())
}

/// `forEach(iterator, fn)` — counted loop applying `fn` to each (fused) element.
fn for_each(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let range = gen_expr(cg, nth(args, 0)?)?;
    let consumer = callback_of(cg, nth(args, 1)?)?;
    each_range_elem(cg, &range, |cg, elem| {
        drop(invoke(cg, &consumer, vec![elem])?);
        Ok(())
    })?;
    Ok(Value::new("0", LType::I64))
}

/// An `i64` accumulator slot seeded with a `fold` builtin's `initial` (the 2nd
/// argument), evaluated and boxed without erasing Result. Returns the slot with a
/// TYPE TEMPLATE — the seed value, whose `ty`/`osp_ty`/… tags are reused by
/// [`rebuild_acc`] to recover the accumulator from the uniform `i64` slot. The
/// operand of the template is stale; only its type tags are read [MEM-BACKENDS].
pub(crate) fn acc_init(
    cg: &mut Codegen,
    args: &[Expr],
    numeric: Option<osprey_types::numeric::Numeric>,
) -> Result<(String, Value)> {
    let initial = initial_value(cg, args, numeric)?;
    // The slot escapes: materialize flat literals once before retaining it.
    let initial = crate::listlit::escaping(cg, initial);
    // Move a fresh seed into the slot; retain only a borrowed one, as each step
    // does [GC-ARC-PERCEUS] [MEM-OWNERSHIP-STATIC].
    crate::arc::transfer_or_retain(cg, &initial);
    let tmpl = initial.clone();
    let boxed = box_to_i64(cg, initial);
    let acc = cg.hoist_slot("i64");
    cg.emit(format!("store i64 {}, i64* {acc}", boxed.operand));
    Ok((acc, tmpl))
}

pub(crate) fn seed_numeric(ty: &osprey_types::Type) -> Option<osprey_types::numeric::Numeric> {
    match ty {
        osprey_types::Type::Con { name, args } if name == osprey_types::names::GPU_BUFFER => args
            .first()
            .and_then(osprey_types::numeric::Numeric::of_type),
        _ => osprey_types::numeric::Numeric::of_type(ty),
    }
}

fn initial_value(
    cg: &mut Codegen,
    args: &[Expr],
    numeric: Option<osprey_types::numeric::Numeric>,
) -> Result<Value> {
    let initial = gen_expr(cg, nth(args, 1)?)?;
    match numeric {
        Some(n) if matches!(initial.ty, LType::Num(_)) => {
            crate::cast::coerce_to(cg, initial, LType::Num(n))
        }
        _ => Ok(initial),
    }
}

/// The accumulator template, tagged with the element its callback inferred.
/// An empty `Map()`/`List()` seed names no element, yet the template re-tags
/// the accumulator at every step and at the end: a fold stepped by a lambda
/// that alone fixes the value type read a stored list as an integer word
/// (`mapGet(m, p) ?: []` — "match arms disagree on type") and returned a map
/// whose strings came back as numbers [BUILTIN-LIST-FOLD].
fn typed_seed(cg: &Codegen, mut seed: Value, combine: &Callback) -> Value {
    let bare = matches!(
        seed.osp_ty.as_deref(),
        Some(crate::collections::MAP_OWNER | crate::collections::LIST_OWNER)
    );
    let inferred =
        callback::param_type(cg, combine, 0).and_then(|ty| crate::types::owner_name(&cg.prog, &ty));
    if let (true, Some(owner)) = (bare, inferred) {
        seed.osp_ty = Some(owner);
    }
    seed
}

/// Recover the loop-carried accumulator (stored as a uniform `i64`) as a value
/// of its real type, restoring the owner/Result/fiber tags from the seed. A
/// record accumulator comes back as a tagged pointer handle, so an inlined
/// combine can field-access or record-update it — and the final result carries
/// a usable layout — instead of a bare `i64` [MEM-BACKENDS].
fn rebuild_acc(cg: &mut Codegen, raw: &str, tmpl: &Value) -> Value {
    let mut v = crate::effects::unbox_coro_value(cg, raw, tmpl.ty, tmpl.result_inner);
    v.osp_ty.clone_from(&tmpl.osp_ty);
    v.payload_owner.clone_from(&tmpl.payload_owner);
    v.fiber_elem = tmpl.fiber_elem;
    v.fiber_elem_owner.clone_from(&tmpl.fiber_elem_owner);
    v.fiber_elem_result_inner = tmpl.fiber_elem_result_inner;
    v.fiber_elem_payload_owner
        .clone_from(&tmpl.fiber_elem_payload_owner);
    v
}

/// One fold step: load the accumulator (recovering its real type), apply
/// `combine(acc, elem)`, box the result back into the slot.
pub(crate) fn acc_step(
    cg: &mut Codegen,
    acc: &str,
    tmpl: &Value,
    combine: &Callback,
    elem: Value,
) -> Result<()> {
    let a = cg.emit_reg(format!("load i64, i64* {acc}"));
    let acc_val = rebuild_acc(cg, &a, tmpl);
    // The step owns the accumulator it is given, so a step that derives the
    // next version takes the old one by move (under counting, the runtime then
    // extends an unshared accumulator in place); whatever it does not take
    // dies with the step [MEM-OWNERSHIP-STATIC-SHARING] [GC-ARC-PERCEUS].
    let given = acc_val.ty.is_managed_ptr() && callback::takes_accumulator(cg, combine);
    if given {
        crate::arc::own(cg, &acc_val);
    }
    let new = invoke(cg, combine, vec![acc_val, elem])?;
    let new = match tmpl.result_inner {
        Some(inner) if new.result_inner.is_some() => {
            crate::result::repack_to_inner(cg, new, inner)?
        }
        Some(inner) => crate::result::make_ok(cg, new, inner)?,
        None => crate::cast::coerce_to(cg, new, tmpl.ty)?,
    };
    // Move a fresh callback result into the loop slot; otherwise retain the
    // borrowed incoming value before releasing the old accumulator. Returning
    // `acc` unchanged must keep it alive. [GC-ARC-PERCEUS]
    if new.ty.is_managed_ptr() {
        crate::arc::transfer_or_retain(cg, &new);
        if !given {
            let old = cg.emit_reg(format!("inttoptr i64 {a} to i8*"));
            crate::arc::release_operand(cg, &old);
        }
    }
    let new = box_to_i64(cg, new);
    cg.emit(format!("store i64 {}, i64* {acc}", new.operand));
    Ok(())
}

/// Read the final accumulator value back at its real type: a pointer (record)
/// or `double` accumulator is recovered from the uniform `i64` slot, not
/// returned as raw bits — a downstream field access would otherwise `bitcast`
/// an `i64` as if it were already a pointer (invalid IR) [MEM-BACKENDS].
pub(crate) fn acc_result(cg: &mut Codegen, acc: &str, tmpl: &Value) -> Value {
    let raw = cg.emit_reg(format!("load i64, i64* {acc}"));
    let v = rebuild_acc(cg, &raw, tmpl);
    // The escaped accumulator carries the loop's surviving +1 (the last
    // `escape_retain`); hand that ownership to the enclosing region so a pointer
    // (record) result is released when its binding dies rather than leaking. A
    // no-op for an integer accumulator (`own` skips non-pointers) [GC-ARC-PERCEUS].
    crate::arc::own(cg, &v);
    v
}

/// The accumulator preamble `fold` and `foldList` share: the `i64` slot, the
/// type template that recovers its real type, and the combining callback taken
/// from the 3rd argument.
fn acc_seed(cg: &mut Codegen, args: &[Expr]) -> Result<(String, Value, Callback)> {
    let numeric = cg.expression_type.as_ref().and_then(seed_numeric);
    let (acc, seed) = acc_init(cg, args, numeric)?;
    let combine = callback_of(cg, nth(args, 2)?)?;
    let tmpl = typed_seed(cg, seed, &combine);
    Ok((acc, tmpl, combine))
}

/// `fold(iterator, initial, fn)` — counted loop accumulating `fn(acc, elem)`.
fn fold(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    fold_range(cg, nth(args, 0)?, args)
}

fn fold_range(cg: &mut Codegen, source: &Expr, args: &[Expr]) -> Result<Value> {
    let range = gen_expr(cg, source)?;
    let (acc, tmpl, combine) = acc_seed(cg, args)?;
    each_range_elem(cg, &range, |cg, elem| {
        acc_step(cg, &acc, &tmpl, &combine, elem)
    })?;
    Ok(acc_result(cg, &acc, &tmpl))
}

/// The `i`-th positional argument as a list handle. A flat list literal is
/// rebuilt as a runtime list first — `osprey_list_get` cannot read the literal
/// layout ([`crate::listlit::to_runtime_list`]).
pub(crate) fn list_arg(cg: &mut Codegen, args: &[Expr], i: usize) -> Result<Value> {
    let v = gen_expr(cg, nth(args, i)?)?;
    let v = crate::listlit::to_runtime_list(cg, v);
    crate::cast::coerce_to(cg, v, LType::Ptr)
}

/// Walk a runtime list with a counted loop, running `body` on each element
/// inside its own ARC region so per-iteration values drop before the back-edge
/// [GC-ARC-PERCEUS]. The body sees the ELEMENT, not the storage word — a
/// `List<float>` printed IEEE-754 bits before that distinction existed
/// ([`crate::collections::LIST_TAG`]) — plus the loop itself, for a combinator
/// that needs the raw word.
pub(crate) fn each_list_elem(
    cg: &mut Codegen,
    l: &Value,
    body: impl FnOnce(&mut Codegen, &ListLoop, Value) -> Result<()>,
) -> Result<()> {
    let lp = open_list_loop(cg, &l.operand);
    crate::arc::push_frame(cg, crate::arc::FrameKind::Scope);
    let elem = crate::collections::elem_value(cg, l, &lp.elem);
    body(cg, &lp, elem)?;
    crate::arc::pop_frame(cg);
    close_list_loop(cg, &lp);
    Ok(())
}

/// `forEachList(list, fn)` — call `fn` on each element in order
/// [BUILTIN-LIST-FOREACH].
fn for_each_list(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let l = list_arg(cg, args, 0)?;
    let consumer = callback_of(cg, nth(args, 1)?)?;
    each_list_elem(cg, &l, |cg, _, elem| {
        drop(invoke(cg, &consumer, vec![elem])?);
        Ok(())
    })?;
    Ok(Value::new("0", LType::I64))
}

/// `mapList`/`filterList` — build a new list via the runtime list builder.
fn list_builder(cg: &mut Codegen, args: &[Expr], filter: bool) -> Result<Value> {
    if !filter && let Some(source) = plain_range_list(cg, nth(args, 0)?) {
        let range = gen_expr(cg, source)?;
        let mapper = callback_of(cg, nth(args, 1)?)?;
        return build_range(cg, &range, Some(&mapper));
    }
    let l = list_arg(cg, args, 0)?;
    let f = callback_of(cg, nth(args, 1)?)?;
    // `filterList` keeps the source's own elements, so its builder inherits the
    // source's element kind and dups each one it keeps (the elements it reads
    // are BORROWED). `mapList` produces fresh values whose static type is only
    // known inside the loop, so its builder latches the kind at the first push.
    let bld = if filter {
        let managed = cg.call("i32", "osprey_list_elem_managed", "i8*", &[&l.operand]);
        crate::collections::list_builder_new_of(cg, &managed)
    } else {
        crate::collections::list_builder_new_of(cg, "0")
    };
    // `filterList` keeps the source's elements and so its element type;
    // `mapList` learns the built list's element type from the callback below.
    let mut out_elem = crate::collections::tagged_elem(&l).filter(|_| filter);
    each_list_elem(cg, &l, |cg, lp, elem| {
        if filter {
            let (push, skip) = branch_on_predicate(cg, &f, elem)?;
            cg.start_block(&push);
            crate::collections::list_builder_push_borrowed(cg, &bld, &lp.elem);
            cg.emit(format!("br label %{skip}"));
            cg.start_block(&skip);
            return Ok(());
        }
        let mapped = invoke(cg, &f, vec![elem])?;
        out_elem = push_built(cg, &bld, mapped, "mapList")?;
        Ok(())
    })?;
    // What `filterList` keeps has one owner: the source gives way to the result.
    let source = filter.then(|| {
        let elem = crate::collections::tagged_elem(&l);
        crate::arc::versions::take_element_source(cg, &l, elem.as_deref())
    });
    let built = seal_built(cg, &bld, out_elem.as_deref());
    if let Some(source) = source {
        crate::arc::versions::release_source(cg, &source);
    }
    Ok(built)
}

/// Seal the list under construction and hand it the element type it latched,
/// which tags the built list ([`crate::collections::LIST_TAG`]).
fn seal_built(cg: &mut Codegen, bld: &str, out_elem: Option<&str>) -> Value {
    let sealed = crate::collections::list_builder_seal(cg, bld);
    sealed.with_owner(Some(crate::collections::list_owner(out_elem)))
}

/// Store a freshly produced element in the list under construction. Answers
/// its element type, which tags the built list
/// ([`crate::collections::LIST_TAG`]).
pub(crate) fn push_built(
    cg: &mut Codegen,
    bld: &str,
    elem: Value,
    builtin: &str,
) -> Result<Option<String>> {
    if elem.result_inner.is_some() {
        return Err(CodegenError::unsupported(format!(
            "{builtin} cannot store an unhandled Result element; handle it in the callback"
        )));
    }
    let spelling = crate::llty::elem_spelling(&elem);
    // The builder owns its element after the iteration ends [GC-ARC-PERCEUS].
    let managed = crate::collections::managed_flag(&elem);
    crate::arc::transfer_or_retain(cg, &elem);
    let boxed = box_to_i64(cg, elem);
    crate::collections::list_builder_push(cg, bld, &boxed.operand, managed);
    Ok(spelling)
}

/// `toList(iterator)` — run the fused pipeline once and keep every surviving
/// element in a persistent list [BUILTIN-ITER-TOLIST].
fn to_list(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    let range = gen_expr(cg, nth(args, 0)?)?;
    build_range(cg, &range, None)
}

fn build_range(cg: &mut Codegen, range: &Value, mapper: Option<&Callback>) -> Result<Value> {
    let bld = crate::collections::list_builder_new_of(cg, "0");
    let mut out_elem = None;
    each_range_elem(cg, range, |cg, elem| {
        let (value, builtin) = match mapper {
            Some(f) => (invoke(cg, f, vec![elem])?, "mapList"),
            None => (elem, "toList"),
        };
        out_elem = push_built(cg, &bld, value, builtin)?;
        Ok(())
    })?;
    Ok(seal_built(cg, &bld, out_elem.as_deref()))
}

/// `foldList(list, initial, fn)` — reduce a list with `fn(acc, elem)`.
fn fold_list(cg: &mut Codegen, args: &[Expr]) -> Result<Value> {
    if let Some(range) = plain_range_list(cg, nth(args, 0)?) {
        return fold_range(cg, range, args);
    }
    let l = list_arg(cg, args, 0)?;
    let (acc, tmpl, combine) = acc_seed(cg, args)?;
    each_list_elem(cg, &l, |cg, _, elem| {
        acc_step(cg, &acc, &tmpl, &combine, elem)
    })?;
    Ok(acc_result(cg, &acc, &tmpl))
}
