//! A slot whose type another value settled converts nothing.
//!
//! `listAppend(xs, x)` takes a `List<T>` and a `T`. Where `xs` made `T` a
//! `List<any>`, the function was built for any `T`: it stores `x` as it is
//! given, and a `List<int>` stored there is read as a list of boxes. An
//! annotation is another matter: code generation knows the type written and
//! boxes what is inside the value ([TYPE-ANY], [TYPE-VARIANCE-ASSIGN]).
use crate::ctx::InferCtx;
use crate::error::TypeError;
use crate::ty::{names, Type};

/// Refuse `value` in `slot`, which are already unified, where an `any` that
/// inference put into `slot` meets another type inside `value`. A function
/// passed as an argument is converted, so its parameters may differ.
pub(super) fn check(ctx: &mut InferCtx, slot: &Type, value: &Type) -> Result<(), TypeError> {
    let value = ctx.prune(value);
    if let (Type::Fun { ret, .. }, Type::Fun { ret: answer, .. }) = (slot, &value) {
        return check(ctx, ret, answer);
    }
    check_stored(ctx, slot, &value)
}

/// [`check`] for a value that `slot` keeps: a function in a field of a
/// constructor too, which every later call through that field finds there.
/// Code generation converts what such a function returns, not what it takes.
pub(super) fn check_stored(ctx: &mut InferCtx, slot: &Type, value: &Type) -> Result<(), TypeError> {
    if matches!(slot, Type::Var(_)) {
        return same_inside(ctx, slot, value);
    }
    let value = ctx.prune(value);
    let (held, returned) = match (slot, &value) {
        (
            Type::Fun { params, ret },
            Type::Fun {
                params: takes,
                ret: gives,
            },
        ) => (params.iter().zip(takes).collect(), Some((ret, gives))),
        _ => (held(ctx, slot, &value), None),
    };
    for (slot, value) in held {
        if matches!(slot, Type::Var(_)) {
            same(ctx, slot, value)?;
        } else {
            check_stored(ctx, slot, value)?;
        }
    }
    returned.map_or(Ok(()), |(ret, gives)| check_stored(ctx, ret, gives))
}

/// The types two uses of one constructor hold in the same places. A failure that is
/// an `any` holds every type: its arm makes the `any` ([ERR-PAYLOAD]).
fn held<'a>(ctx: &mut InferCtx, slot: &'a Type, value: &'a Type) -> Vec<(&'a Type, &'a Type)> {
    match (slot, value) {
        (
            Type::Con { name, args },
            Type::Con {
                name: other,
                args: given,
            },
        ) if name == other => {
            let erases = name == names::RESULT && super::erasure::erases_failure(ctx, args);
            let real = if erases { 1 } else { args.len() };
            args.iter().zip(given).take(real).collect()
        }
        (
            Type::Fun { params, ret },
            Type::Fun {
                params: given,
                ret: answer,
            },
        ) => {
            let params = params.iter().zip(given);
            params.chain([(ret.as_ref(), answer.as_ref())]).collect()
        }
        (Type::Record { fields, .. }, Type::Record { fields: given, .. }) => {
            let both = |(name, ty)| given.get(name).map(|other| (ty, other));
            fields.iter().filter_map(both).collect()
        }
        (
            Type::Union { variants, .. },
            Type::Union {
                variants: given, ..
            },
        ) => variants.iter().zip(given).collect(),
        _ => Vec::new(),
    }
}

fn same_inside(ctx: &mut InferCtx, slot: &Type, value: &Type) -> Result<(), TypeError> {
    let (slot, value) = (ctx.prune(slot), ctx.prune(value));
    for (slot, value) in held(ctx, &slot, &value) {
        same(ctx, slot, value)?;
    }
    Ok(())
}

/// Whether an `any` meets only an `any` in two types, at every depth.
pub(super) fn same(ctx: &mut InferCtx, slot: &Type, value: &Type) -> Result<(), TypeError> {
    let (slot, value) = (ctx.prune(slot), ctx.prune(value));
    if super::boxed_apart(ctx, &slot, &value) {
        return Err(ctx.mismatch(&slot, &value));
    }
    same_inside(ctx, &slot, &value)
}

/// Refuse a function inside `value` that takes another type than `slot` gives
/// it: a constructor converts what its fields hold and what their functions
/// return, not what those take.
pub(super) fn check_taken(ctx: &mut InferCtx, slot: &Type, value: &Type) -> Result<(), TypeError> {
    let (slot, value) = (ctx.prune(slot), ctx.prune(value));
    if let (
        Type::Fun { params, ret },
        Type::Fun {
            params: takes,
            ret: gives,
        },
    ) = (&slot, &value)
    {
        for (given, taken) in params.iter().zip(takes) {
            same(ctx, given, taken)?;
        }
        return check_taken(ctx, ret, gives);
    }
    for (slot, value) in held(ctx, &slot, &value) {
        check_taken(ctx, slot, value)?;
    }
    Ok(())
}
