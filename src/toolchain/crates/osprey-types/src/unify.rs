//! Unification — the heart of the inferencer: one entry point plus
//! category-specific helpers for each pair of type shapes, including the
//! Osprey-specific rules:
//!   * `any` unifies with anything;
//!   * the bare-generic wildcard rule: a bare constructor name (`List`, `Map`,
//!     `Fiber`, `Channel`) unifies with any parameterization of itself
//!     (`List<T>`);
//!   * structural record unification by field name+type;
//!   * directional assignability, including safe implicit `Success` wrapping,
//!     via [`unify_assignable`].

use crate::ctx::InferCtx;
use crate::error::TypeError;
use crate::numeric::Numeric;
use crate::ty::{names, Type, VarId};
use osprey_ast::Variance;

mod erasure;
mod settled;

/// Decide an open literal against `b` and unify the decided type with it; one
/// that no width can settle stays open and accepts anything.
fn settle_against(ctx: &mut InferCtx, var: VarId, b: &Type) -> Result<(), TypeError> {
    match settle_literal_to(ctx, var, b) {
        Some(settled) => unify(ctx, &settled, b),
        None => Ok(()),
    }
}

/// Unify two types, recording the solution in `ctx`. Errors are structural; a
/// failing call may have applied partial bindings, so callers that want to
/// "try" a unification should pre-check shapes rather than relying on rollback.
///
/// An `any` inside a type meets only an `any`: a `List<any>` holds boxes and a
/// `List<int>` holds words, and nothing here converts one to the other
/// ([TYPE-ANY], [TYPE-VARIANCE-ASSIGN]).
pub(crate) fn unify(ctx: &mut InferCtx, a: &Type, b: &Type) -> Result<(), TypeError> {
    unify_as(ctx, a, b, Inside::Exact)
}

/// Unify `wanted`, the type a field is called at, with `held`, the type of that
/// field. A function that takes an `any` may be called with any value: code
/// generation has the field's own type at the call and boxes the argument.
/// Anything else done with the field moves it as it is, so there an `any` meets
/// only an `any` ([TYPE-ANY], [TYPE-VARIANCE-ASSIGN]).
pub(crate) fn unify_called(
    ctx: &mut InferCtx,
    wanted: &Type,
    held: &Type,
) -> Result<(), TypeError> {
    let (wanted, held) = (ctx.prune(wanted), ctx.prune(held));
    match (&wanted, &held) {
        (
            Type::Fun { params, ret },
            Type::Fun {
                params: takes,
                ret: gives,
            },
        ) if params.len() == takes.len() => {
            for (given, taken) in params.iter().zip(takes) {
                erasure::check(ctx, taken, given)?;
                unify_as(ctx, given, taken, Inside::Erasing)?;
            }
            unify_inside(ctx, ret, gives, Inside::Exact)
        }
        _ => unify(ctx, &wanted, &held),
    }
}

/// What an `any` inside a type meets there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Inside {
    /// Only another `any`.
    Exact,
    /// Any type: [`erasure::check`] allowed it, and code generation converts
    /// the value where it is assigned.
    Erasing,
}

/// [`unify`] for two types in the same place inside two others.
fn unify_inside(ctx: &mut InferCtx, a: &Type, b: &Type, inside: Inside) -> Result<(), TypeError> {
    let (x, y) = (ctx.prune(a), ctx.prune(b));
    if inside == Inside::Exact && boxed_apart(ctx, &x, &y) {
        return Err(ctx.mismatch(&x, &y));
    }
    unify_as(ctx, a, b, inside)
}

/// Whether one of two settled types is an `any`, a box, and the other is not.
fn boxed_apart(ctx: &InferCtx, x: &Type, y: &Type) -> bool {
    let is_open = |ty: &Type| matches!(ty, Type::Var(id) if ctx.literal_default(*id).is_none());
    x.is_named(names::ANY) != y.is_named(names::ANY) && !is_open(x) && !is_open(y)
}

fn unify_as(ctx: &mut InferCtx, a: &Type, b: &Type, inside: Inside) -> Result<(), TypeError> {
    let (seen_left, seen_right) = ctx.seen_through(a, b);
    let (a, b) = (seen_left.as_ref(), seen_right.as_ref());
    match (a, b) {
        (Type::Var(x), Type::Var(y)) if x == y => Ok(()),
        // An open literal stays the root, so what is bound to it stays open
        // with it; anything else decides it ([TYPE-NUMERIC-LITERAL]).
        (Type::Var(x), Type::Var(y)) if literal_family_clash(ctx, *x, *y) => {
            settle_against(ctx, *x, b)
        }
        (Type::Var(x), Type::Var(y)) if ctx.literal_default(*x).is_some() => bind_var(ctx, *y, a),
        (Type::Var(x), _) if ctx.literal_default(*x).is_some() => settle_against(ctx, *x, b),
        (_, Type::Var(y)) if ctx.literal_default(*y).is_some() && !matches!(a, Type::Var(_)) => {
            match settle_literal_to(ctx, *y, a) {
                Some(settled) => unify(ctx, a, &settled),
                None => Ok(()),
            }
        }
        (Type::Var(x), _) => bind_var(ctx, *x, b),
        (_, Type::Var(y)) => bind_var(ctx, *y, a),

        // `any` is the universal wildcard.
        // `any` is the erased compatibility wildcard [TYPE-ANY].
        _ if a.is_named(names::ANY) || b.is_named(names::ANY) => Ok(()),

        (Type::Con { name: n1, args: a1 }, Type::Con { name: n2, args: a2 }) => {
            unify_con(ctx, (n1, a1), (n2, a2), a, b, inside)
        }

        (
            Type::Fun {
                params: p1,
                ret: r1,
            },
            Type::Fun {
                params: p2,
                ret: r2,
            },
        ) => unify_fun(ctx, p1, r1, p2, r2, inside),

        // Records of different names unify only when codegen lays their fields
        // out in the same order: a declared record in declared field order, an
        // anonymous one by sorted field name. Otherwise a field read takes the
        // wrong slot, a pointer read as a float (#503) [TYPE-RECORD-ANON].
        (
            Type::Record {
                name: n1,
                fields: f1,
            },
            Type::Record {
                name: n2,
                fields: f2,
            },
        ) if n1 != n2 && !same_layout(ctx, n1, f1, n2, f2) => Err(ctx.mismatch(a, b)),
        (Type::Record { fields: f1, .. }, Type::Record { fields: f2, .. }) => {
            unify_record(ctx, f1, f2, a, b, inside)
        }

        // A nominal nullary constructor and a record of the same name describe
        // the same type — a record-typed annotation (`Con "Point"`) meeting a
        // constructed record value (`Record "Point"{..}`).
        (Type::Con { name: n, args }, Type::Record { name: rn, .. })
        | (Type::Record { name: rn, .. }, Type::Con { name: n, args })
            if args.is_empty() && n == rn =>
        {
            Ok(())
        }

        (
            Type::Con { name, args },
            Type::Record {
                name: actual,
                fields,
            },
        )
        | (
            Type::Record {
                name: actual,
                fields,
            },
            Type::Con { name, args },
        ) if name == actual => match ctx.record_fields(name, args) {
            Some(declared) => unify_record(ctx, &declared, fields, a, b, inside),
            None => Err(ctx.mismatch(a, b)),
        },

        (
            Type::Union {
                name: n1,
                variants: v1,
            },
            Type::Union {
                name: n2,
                variants: v2,
            },
        ) => {
            if n1 != n2 || v1.len() != v2.len() {
                return Err(ctx.mismatch(a, b));
            }
            unify_seq(ctx, v1, v2, a, b, inside)
        }

        _ => Err(ctx.mismatch(a, b)),
    }
}

/// Directional assignment-site unification: `actual` must be usable where
/// `expected` is demanded. Plain [`unify`] stays symmetric — this is the only
/// place a one-way rule may live.
pub(crate) fn unify_assignable(
    ctx: &mut InferCtx,
    expected: &Type,
    actual: &Type,
) -> Result<(), TypeError> {
    assign(ctx, expected, actual)?;
    settled::check(ctx, expected, actual)
}

/// [`unify_assignable`] for the field of a constructor, which keeps the value.
pub(crate) fn unify_stored(
    ctx: &mut InferCtx,
    field: &Type,
    value: &Type,
) -> Result<(), TypeError> {
    assign(ctx, field, value)?;
    settled::check_stored(ctx, field, value)
}

/// [`unify_stored`] where the type arguments are written: `field` is then a
/// type of its own, and a value that differs from it by an `any` is converted
/// ([TYPE-ANY-INSIDE]).
pub(crate) fn unify_written(
    ctx: &mut InferCtx,
    field: &Type,
    value: &Type,
) -> Result<(), TypeError> {
    let field = ctx.apply(field);
    unify_assignable(ctx, &field, value)?;
    settled::check_taken(ctx, &field, value)
}

fn assign(ctx: &mut InferCtx, expected: &Type, actual: &Type) -> Result<(), TypeError> {
    let (seen_left, seen_right) = ctx.seen_through(expected, actual);
    let (expected, actual) = (seen_left.as_ref(), seen_right.as_ref());
    // `never` fits every slot; an open one keeps it only as a lower bound
    // until something decides it [TYPE-NEVER-BOTTOM].
    if actual.is_named(names::NEVER) {
        if let Type::Var(id) = expected
            && !ctx.is_open_literal(expected)
        {
            ctx.assign_bottom(*id);
        }
        return Ok(());
    }
    // Erasure is ONE-WAY [TYPE-ANY]. Every value assigns into an `any` slot;
    // no annotation recovers one back out. Recovery by declared type was an
    // unchecked cast — it printed a heap address as a decimal integer (#209)
    // and segfaulted on a word that never was a pointer — so it is rejected
    // here rather than repaired in the backend.
    erasure::check(ctx, expected, actual)?;
    // A bare `T` value satisfies a `Result<T, E>` slot (implicit
    // `Success`), e.g. `fn f() -> Result<bool, E> = x > 0`.
    if let Type::Con { name, args } = expected
        && name == names::RESULT
        && (!matches!(actual, Type::Var(_)) || ctx.is_open_literal(actual))
        && !actual.is_named(names::RESULT)
        && let Some(inner) = args.first()
    {
        erasure::check(ctx, inner, actual)?;
        return unify_as(ctx, inner, actual, Inside::Erasing);
    }
    // Function values unify assignably in both positions: returns are
    // covariant and parameters match assignably with the roles flipped. The
    // recursive calls retain the one safe coercion above (bare T -> Success),
    // while Result -> T is rejected in every direction.
    if let (
        Type::Fun {
            params: ep,
            ret: er,
        },
        Type::Fun {
            params: ap,
            ret: ar,
        },
    ) = (expected, actual)
        && ep.len() == ap.len()
    {
        for (e, a) in ep.iter().zip(ap) {
            assign(ctx, a, e)?;
        }
        return assign(ctx, er, ar);
    }
    // Declared variance directs how a constructor's arguments match at
    // assignment sites: a covariant (`out`) argument matches assignably, a
    // contravariant (`in`) argument matches assignably with the roles flipped,
    // and an invariant argument must unify exactly — plain `unify` (and with
    // it HM principal types) is untouched. Implements [TYPE-VARIANCE-ASSIGN].
    if let Some(result) = unify_declared_variance_args(ctx, expected, actual) {
        return result;
    }
    unify_as(ctx, expected, actual, Inside::Erasing)
}

/// Match a constructor's expected/actual argument lists under the declared
/// per-parameter variance. The leaves use EXACT unification; the directional
/// bare-to-Result Success coercion is representation-changing and therefore
/// applies only at direct value sites. Implements [TYPE-VARIANCE-ASSIGN].
fn unify_args_with_variance(
    ctx: &mut InferCtx,
    expected: &[Type],
    actual: &[Type],
    variances: &[Variance],
) -> Result<(), TypeError> {
    for ((e, a), v) in expected.iter().zip(actual).zip(variances) {
        match v {
            Variance::Covariant => unify_variant_arg(ctx, e, a)?,
            Variance::Contravariant => unify_variant_arg(ctx, a, e)?,
            Variance::Invariant => unify(ctx, e, a)?,
        }
    }
    Ok(())
}

/// One variance-position argument: recurse directionally through same-name
/// variance-declared constructors, and unify exactly everywhere else (plain
/// `unify` already normalizes function returns representation-safely).
fn unify_variant_arg(ctx: &mut InferCtx, expected: &Type, actual: &Type) -> Result<(), TypeError> {
    let expected = ctx.prune(expected);
    let actual = ctx.prune(actual);
    if let Some(result) = unify_declared_variance_args(ctx, &expected, &actual) {
        return result;
    }
    unify_as(ctx, &expected, &actual, Inside::Erasing)
}

/// Recurse through a matching constructor when it declares non-invariant
/// parameter variance. `None` leaves the caller to use ordinary unification.
fn unify_declared_variance_args(
    ctx: &mut InferCtx,
    expected: &Type,
    actual: &Type,
) -> Option<Result<(), TypeError>> {
    let (
        Type::Con {
            name: expected_name,
            args: expected_args,
        },
        Type::Con {
            name: actual_name,
            args: actual_args,
        },
    ) = (expected, actual)
    else {
        return None;
    };
    if expected_name != actual_name
        || expected_args.len() != actual_args.len()
        || expected_args.is_empty()
    {
        return None;
    }
    let variances = ctx.variance_of(expected_name)?.to_vec();
    if variances.len() != expected_args.len()
        || !variances
            .iter()
            .any(|variance| *variance != Variance::Invariant)
    {
        return None;
    }
    Some(unify_args_with_variance(
        ctx,
        expected_args,
        actual_args,
        &variances,
    ))
}

/// Two open literals of different families: an integer and a float literal.
fn literal_family_clash(ctx: &InferCtx, x: VarId, y: VarId) -> bool {
    matches!((ctx.literal_default(x), ctx.literal_default(y)),
        (Some(l), Some(r)) if l.is_float() != r.is_float())
}

/// Decide an open literal against `t`. A numeric type of its family is what
/// the literal becomes; anything else finds the literal at its default, which
/// is returned to meet `t`, so every other rule — `any`, an alias, a mismatch —
/// reads as it does for `int` or `float`. Implements [TYPE-NUMERIC-LITERAL].
fn settle_literal_to(ctx: &mut InferCtx, id: VarId, t: &Type) -> Option<Type> {
    let default = ctx.literal_default(id).unwrap_or(Numeric::INT);
    let same_family = Numeric::of_type(t).is_some_and(|n| n.is_float() == default.is_float());
    if same_family {
        ctx.bind(id, t.clone());
        return None;
    }
    let settled = Type::prim(default.name());
    ctx.bind(id, settled.clone());
    Some(settled)
}

fn bind_var(ctx: &mut InferCtx, id: VarId, t: &Type) -> Result<(), TypeError> {
    if let Type::Var(v) = t
        && *v == id
    {
        return Ok(());
    }
    if ctx.occurs(id, t) {
        return Err(TypeError::recursive(&ctx.displayed(t)));
    }
    ctx.bind(id, t.clone());
    Ok(())
}

fn unify_con(
    ctx: &mut InferCtx,
    (n1, a1): (&str, &[Type]),
    (n2, a2): (&str, &[Type]),
    a: &Type,
    b: &Type,
    inside: Inside,
) -> Result<(), TypeError> {
    if n1 == n2 && a1.len() == a2.len() {
        return unify_seq(ctx, a1, a2, a, b, inside);
    }
    // A bare constructor name unifies with its applied form (`Fiber` ~
    // `Fiber<int>`, `Box` ~ `Box<int>`) — the bare-generic wildcard rule,
    // applied to every nominal type so a bare-named annotation accepts a
    // parameterized value.
    if n1 == n2 && (a1.is_empty() || a2.is_empty()) {
        return Ok(());
    }
    Err(ctx.mismatch(a, b))
}

fn unify_fun(
    ctx: &mut InferCtx,
    p1: &[Type],
    r1: &Type,
    p2: &[Type],
    r2: &Type,
    inside: Inside,
) -> Result<(), TypeError> {
    if p1.len() != p2.len() {
        return Err(TypeError::new(format!(
            "These two functions take different numbers of parameters: {} and {}. Pass a function that takes the number of parameters expected here.",
            p1.len(),
            p2.len()
        )));
    }
    for (x, y) in p1.iter().zip(p2) {
        unify_inside(ctx, x, y, inside)?;
    }
    unify_inside(ctx, r1, r2, inside)
}

fn unify_record(
    ctx: &mut InferCtx,
    f1: &Fields,
    f2: &Fields,
    a: &Type,
    b: &Type,
    inside: Inside,
) -> Result<(), TypeError> {
    if f1.len() != f2.len() {
        return Err(ctx.mismatch(a, b));
    }
    for (name, t1) in f1 {
        let Some(t2) = f2.get(name) else {
            let (a, b) = (ctx.displayed(a), ctx.displayed(b));
            return Err(TypeError::new(format!(
                "record field mismatch: {a} has no field `{name}` to match {b}"
            )));
        };
        unify_inside(ctx, t1, t2, inside)?;
    }
    Ok(())
}

/// Whether two records lay their fields out alike; a record with no known
/// layout matches none.
fn same_layout(ctx: &InferCtx, n1: &str, f1: &Fields, n2: &str, f2: &Fields) -> bool {
    matches!((layout(ctx, n1, f1), layout(ctx, n2, f2)), (Some(l1), Some(l2)) if l1 == l2)
}

/// The field order codegen gives a record: sorted for an anonymous one, as
/// declared for a declared one.
fn layout<'a>(ctx: &'a InferCtx, name: &str, fields: &'a Fields) -> Option<Vec<&'a str>> {
    if name.is_empty() {
        return Some(fields.keys().map(String::as_str).collect());
    }
    let (_, declared) = ctx.record_template_named(name)?;
    Some(declared.iter().map(|(field, _)| field.as_str()).collect())
}

type Fields = std::collections::BTreeMap<String, Type>;

fn unify_seq(
    ctx: &mut InferCtx,
    xs: &[Type],
    ys: &[Type],
    a: &Type,
    b: &Type,
    inside: Inside,
) -> Result<(), TypeError> {
    if xs.len() != ys.len() {
        return Err(ctx.mismatch(a, b));
    }
    for (x, y) in xs.iter().zip(ys) {
        unify_inside(ctx, x, y, inside)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests;
