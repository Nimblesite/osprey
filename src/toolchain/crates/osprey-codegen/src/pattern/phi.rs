//! Joining match arms: the result `phi`, literal arm fitting and the
//! inference that reconciles arm layouts.

use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};

/// The arms that reach the join. A `never` arm ([MULTI-DECL-ABORT-RESULT]) ends in
/// `unreachable` instead of an edge; when every arm is `never`, the join block
/// opens with no predecessor and the match itself is `never` (`None`).
fn reachable_arms(
    cg: &mut Codegen,
    phi_in: &[(Value, String)],
    end: &str,
) -> Option<Vec<(Value, String)>> {
    let (never, live): (Vec<_>, Vec<_>) = phi_in
        .iter()
        .cloned()
        .partition(|(value, _)| value.is_never());
    for (_, exit) in &never {
        cg.start_block(exit);
        cg.emit("unreachable");
    }
    if live.is_empty() && !never.is_empty() {
        cg.start_block(end);
        crate::arc::close_conditional(cg);
        return None;
    }
    Some(live)
}

/// Join the arm values with a `phi`. A single arm needs none. `Str`/`Ptr` count
/// as the same type (both `i8*`). A common owner / payload-owner across arms is
/// preserved so a matched handle (record, nested list) stays field-accessible /
/// indexable.
///
/// Arms that disagree on LLVM type are a hard error, not a silent Unit: a `phi`
/// over them would be ill-typed, and yielding Unit instead converted a class of
/// type-system mistakes into an expression that quietly evaluated to nothing.
pub(super) fn finish_phi(
    cg: &mut Codegen,
    phi_in: &[(Value, String)],
    end: &str,
    mark: usize,
) -> Result<Value> {
    let Some(live) = reachable_arms(cg, phi_in, end) else {
        return Ok(Value::never());
    };
    let live = type_open_arms(cg, live)?;
    let phi_in = live.as_slice();
    let target_result_inner = result_join_inner(phi_in).map_err(|error| match error {
        CodegenError::Invalid(why) => CodegenError::Invalid(format!(
            "{why}{}",
            cg.source_function
                .as_deref()
                .map_or_default(|name| format!(" in `{name}`"))
        )),
        other => other,
    })?;
    // When any arm yields an erased box, every arm must: a concrete value
    // travelling under `LType::Any` would have its bytes read as a shape
    // descriptor by rendering and narrowing — a crash, found the moment a
    // catch-all's string joined a narrowed field ([TYPE-ANY]).
    let wants_any = phi_in.iter().any(|(v, _)| v.ty == LType::Any);
    let adapted_arms = adapt_phi_arms(cg, phi_in, target_result_inner, wants_any)?;
    let adapted_arms = fit_literal_arms(cg, adapted_arms)?;
    // Ask every edge before promoting one: the join takes a reference from all
    // of them or from none.
    let borrowed_arms = crate::arc::borrowed_phi_arms(cg, &adapted_arms, mark);
    let owners: Vec<_> = adapted_arms
        .iter()
        .map(|(value, exit)| (value.operand.clone(), exit.clone()))
        .collect();
    let mut incoming_values = Vec::with_capacity(phi_in.len());
    for ((adapted, exit), borrowed) in adapted_arms.into_iter().zip(borrowed_arms) {
        cg.start_block(&exit);
        crate::arc::on_deferred_path(cg, &exit, |cg| {
            crate::arc::promote_phi_arm(cg, &adapted, borrowed);
        });
        let pred = cg.snapshot_to(end);
        incoming_values.push((adapted, pred));
    }
    cg.start_block(end);
    crate::arc::close_conditional(cg);

    // Every arm returned directly (a self-tail jump or a sibling tail call), so
    // nothing reaches the join and the whole match has already returned.
    let Some((first_val, _)) = incoming_values.first() else {
        cg.emit("unreachable");
        cg.tail.jumped = true;
        return Ok(Value::unit());
    };
    let ty = first_val.ty;
    let llvm_ty = first_val.llvm_ty();
    if let Some((odd, _)) = incoming_values.iter().find(|(v, _)| v.llvm_ty() != llvm_ty) {
        if !cg.value_discarded {
            return Err(CodegenError::invalid(format!(
                "match arms disagree on type in `{}`: `{}` and `{}`",
                cg.source_function.as_deref().unwrap_or("<entry>"),
                llvm_ty,
                odd.llvm_ty()
            )));
        }
        return Ok(Value::unit());
    }
    let incoming = incoming_values
        .iter()
        .map(|(v, blk)| format!("[ {}, %{blk} ]", v.operand))
        .collect::<Vec<_>>()
        .join(", ");
    let reg = cg.emit_reg(format!("phi {llvm_ty} {incoming}"));
    let common = |sel: fn(&Value) -> Option<String>| {
        let first = sel(first_val);
        incoming_values
            .iter()
            .all(|(v, _)| sel(v) == first)
            .then_some(first)
            .flatten()
    };
    // Preserve Result identity across the merge only when every arm has the
    // exact same block layout. The LLVM-type check above rejects mixed Result
    // payload layouts rather than emitting a broad pointer phi that discards
    // the discriminant-bearing type.
    let result_inner = first_val.result_inner.filter(|first| {
        incoming_values.iter().all(|(v, _)| {
            v.result_inner
                .is_some_and(|ri| ri.as_str() == first.as_str())
        })
    });
    let mut out = match result_inner {
        Some(inner) => Value::result(reg, inner),
        None => Value::new(reg, ty).with_owner(merged_owner(cg, &incoming_values)),
    };
    out.inferred_type = merged_inference(&incoming_values);
    out.reified = merged_build(&incoming_values);
    out.untyped_word = first_val.untyped_word;
    out.result_inner_is_placeholder = result_inner.is_some()
        && incoming_values
            .iter()
            .all(|(v, _)| v.result_inner_is_placeholder);
    out.payload_owner = if result_inner.is_some() {
        result_payload_property(phi_in, |value| value.payload_owner.clone())
    } else {
        common(|v| v.payload_owner.clone())
    };
    out.result_payload_type = result_payload_property(phi_in, |value| {
        value
            .element_type(osprey_types::names::RESULT)
            .or_else(|| value.result_payload_type.clone())
    });
    // Perceus join transfer: if every arm produced a fresh owner AFTER `mark`
    // (i.e. inside its own arm — never the scrutinee, which predates the mark
    // and lives on every path), the phi owns the merged value directly — the
    // arm entries move into it, no dup, no per-arm drop. Ledger bookkeeping
    // only; the repositioned dup/drop calls are no-ops off ARC.
    crate::arc::move_phi_owners(cg, &owners, &out, mark);
    Ok(out)
}

/// An arm that yields a payload nothing typed is what the other arms are: the
/// checker proved one type, and only they say which. Taken for an `int`, it
/// disagreed with every other layout (#941).
fn type_open_arms(cg: &mut Codegen, arms: Vec<(Value, String)>) -> Result<Vec<(Value, String)>> {
    let typed = arms.iter().find(|(value, _)| !value.untyped_word);
    let Some((shape, _)) = typed.cloned() else {
        return Ok(arms);
    };
    arms.into_iter()
        .map(|(value, exit)| {
            if !value.untyped_word {
                return Ok((value, exit));
            }
            continue_exit(cg, &exit, |cg| {
                let operand = crate::aggregate::restored_operand(cg, value, &shape);
                Ok(Value {
                    operand,
                    ..shape.clone()
                })
            })
        })
        .collect()
}

/// An arm that is a literal joins its sized siblings at their type: the checker
/// proved one type, and the literal still spells its default — `int` as `i64`,
/// `float` as `double` ([TYPE-NUMERIC-LITERAL]).
pub(super) fn fit_literal_arms(
    cg: &mut Codegen,
    arms: Vec<(Value, String)>,
) -> Result<Vec<(Value, String)>> {
    let sized = arms.iter().find_map(|(value, _)| match value.ty {
        LType::Num(n) if n.is_sized() => Some(n),
        _ => None,
    });
    let Some(sized) = sized else {
        return Ok(arms);
    };
    arms.into_iter()
        .map(|(value, exit)| {
            if !matches!(value.ty, LType::I64 | LType::F64) {
                return Ok((value, exit));
            }
            continue_exit(cg, &exit, |cg| {
                crate::conv::fit_literal(cg, value, Some(sized))
            })
        })
        .collect()
}

/// Lower more of an arm in its deferred exit block, then defer the rest again.
fn continue_exit(
    cg: &mut Codegen,
    exit: &str,
    more: impl FnOnce(&mut Codegen) -> Result<Value>,
) -> Result<(Value, String)> {
    cg.start_block(exit);
    crate::arc::on_deferred_path(cg, exit, |cg| {
        let value = more(cg)?;
        let next = crate::arc::defer_path(cg);
        cg.emit(format!("br label %{next}"));
        Ok((value, next))
    })
}

pub(super) fn adapt_phi_arms(
    cg: &mut Codegen,
    arms: &[(Value, String)],
    inner: Option<LType>,
    wants_any: bool,
) -> Result<Vec<(Value, String)>> {
    arms.iter()
        .map(|(value, exit)| {
            continue_exit(cg, exit, |cg| {
                adapt_phi_value(cg, value.clone(), inner, wants_any)
            })
        })
        .collect()
}

pub(super) fn adapt_phi_value(
    cg: &mut Codegen,
    value: Value,
    inner: Option<LType>,
    wants_any: bool,
) -> Result<Value> {
    let adapted = match inner {
        Some(inner) => crate::result::repack_to_inner(cg, value, inner)?,
        None => value,
    };
    if wants_any && adapted.ty != LType::Any {
        crate::anybox::box_any(cg, adapted)
    } else {
        Ok(adapted)
    }
}

/// A checked join retains the concrete type even when an empty literal has no
/// inference of its own. Losing it erases nested list element layouts after a
/// `?:` default. Conflicting known types never supply a guessed layout.
pub(super) fn merged_inference(incoming: &[(Value, String)]) -> Option<osprey_types::Type> {
    agreed(incoming, |value| {
        let inferred = value.inferred_type.as_ref();
        inferred.filter(|ty| !osprey_types::has_type_var(ty))
    })
}

/// The exact type the arms were built at ([TYPE-ANY-REIFIED]). The checker
/// publishes none for `Some { value: <a match> }`, only the value built knows
/// it: without it the join showed and compared the payload's raw word. Arms that
/// each know a part of it say together what they know.
pub(super) fn merged_build(incoming: &[(Value, String)]) -> Option<osprey_types::Type> {
    if incoming.iter().any(|(value, _)| exact(value).is_some()) {
        return agreed(incoming, exact);
    }
    crate::llty::joined(incoming.iter().map(|(value, _)| value))
}

fn exact(value: &Value) -> Option<&osprey_types::Type> {
    let inferred = value.inferred_type.as_ref();
    let inferred = inferred.filter(|ty| !osprey_types::has_type_var(ty));
    inferred.or_else(|| value.exact())
}

/// The one type the arms that have a `known` one agree on.
fn agreed(
    incoming: &[(Value, String)],
    known: impl Fn(&Value) -> Option<&osprey_types::Type>,
) -> Option<osprey_types::Type> {
    let mut known = incoming.iter().filter_map(|(value, _)| known(value));
    let first = known.next()?;
    known.all(|ty| ty == first).then(|| first.clone())
}

/// The owner of the merged handle. Arms naming one owner keep it; arms naming
/// different owners for one physical block — an object literal's `__obj_N`
/// beside a row-typed binding's `__row#…` — share the first. Dropping it made
/// field access after the join guess a record by field name: a hard error, or
/// another record's slots read silently (#272). Implements [TYPE-RECORD],
/// [STAGE-SIGNALS-REBUILD].
pub(super) fn merged_owner(cg: &mut Codegen, incoming: &[(Value, String)]) -> Option<String> {
    let (first, _) = incoming.first()?;
    let Some(owner) = first.osp_ty.clone() else {
        return typed_list_owner(incoming).or_else(|| typed_map_owner(incoming));
    };
    let shape = (owner.as_str(), first.inferred_type.as_ref());
    incoming
        .iter()
        .all(|(value, _)| match value.osp_ty.as_deref() {
            Some(other) if other == owner => true,
            Some(other) => {
                crate::aggregate::same_block(cg, shape, (other, value.inferred_type.as_ref()))
            }
            None => false,
        })
        .then_some(owner.clone())
        .or_else(|| typed_list_owner(incoming))
        .or_else(|| typed_map_owner(incoming))
}

/// Whether an arm is a map: tagged as one, or untagged with a `Map` type.
fn is_map_arm(value: &Value) -> bool {
    match value.osp_ty.as_deref() {
        Some(owner) => crate::collections::is_map_owner(owner),
        None => matches!(value.inferred_type.as_ref(),
            Some(osprey_types::Type::Con { name, .. }) if name == osprey_types::names::MAP),
    }
}

/// The owner of a join of maps where an arm lost its tag — an element read
/// out of `[{}]`, whose empty literal inference could not name values for.
/// The first map-tagged arm names it. Dropping it sent `len` to the string
/// runtime, which read the map handle as text ([BUILTIN-COLLECTION-LENGTH]).
fn typed_map_owner(incoming: &[(Value, String)]) -> Option<String> {
    incoming
        .iter()
        .all(|(value, _)| is_map_arm(value))
        .then_some(())?;
    incoming.iter().find_map(|(value, _)| value.osp_ty.clone())
}

/// The owner of a join of lists whose element tags differ: the tag of an arm
/// inference typed. An empty literal inference could not name elements for is
/// tagged by default, and it has no elements for that tag to describe. Dropping
/// the owner sent `length` to the string runtime, which read the list handle as
/// text ([BUILTIN-COLLECTION-LENGTH]).
pub(super) fn typed_list_owner(incoming: &[(Value, String)]) -> Option<String> {
    let all_lists = incoming.iter().all(|(value, _)| {
        value
            .osp_ty
            .as_deref()
            .is_some_and(crate::collections::is_list_owner)
    });
    all_lists.then_some(())?;
    let typed = merged_inference(incoming)?;
    incoming
        .iter()
        .find(|(value, _)| value.inferred_type.as_ref() == Some(&typed))
        .and_then(|(value, _)| value.osp_ty.clone())
}

/// Resolve the concrete success-slot layout for a Result-valued match.  A bare
/// Error constructor contributes only a placeholder layout; any real producer
/// fixes the contextual `T`.  Multiple concrete layouts remain a hard backend
/// error (the type checker should already have rejected such arms).
pub(super) fn result_join_inner(phi_in: &[(Value, String)]) -> Result<Option<LType>> {
    if phi_in.is_empty() || phi_in.iter().any(|(v, _)| v.result_inner.is_none()) {
        return Ok(None);
    }
    let mut concrete = phi_in
        .iter()
        .filter(|(v, _)| !v.result_inner_is_placeholder)
        .filter_map(|(v, _)| v.result_inner);
    let target = concrete
        .next()
        .or_else(|| phi_in.first().and_then(|(v, _)| v.result_inner));
    if let Some(target_inner) = target
        && let Some(other) = concrete.find(|inner| *inner != target_inner)
    {
        return Err(CodegenError::invalid(format!(
            "match Result arms disagree on success type: `{target_inner}` and `{other}`"
        )));
    }
    Ok(target)
}

/// [MODULES-ABI]: Error has no Success payload whose owner can disagree with
/// a record-producing arm. Use the original arms before placeholder repacking.
pub(super) fn result_payload_property<T: PartialEq>(
    phi_in: &[(Value, String)],
    property: impl Fn(&Value) -> Option<T>,
) -> Option<T> {
    let mut values = phi_in
        .iter()
        .filter(|(value, _)| !value.result_inner_is_placeholder)
        .map(|(value, _)| property(value));
    let first = values.next()?;
    values
        .all(|value| value == first)
        .then_some(first)
        .flatten()
}
