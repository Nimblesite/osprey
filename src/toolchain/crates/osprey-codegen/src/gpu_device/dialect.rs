//! The device dialect's spellings and the AST shapes the emitter recognises:
//! literals, the two binary-operator tables, the desugared `?:` gather and the
//! boolean `match` [GPU-BACKEND-DEVICE].

use super::emit::{Emitted, Emitter};
use super::Ty;
use osprey_ast::{Expr, MatchArm, Pattern};
use osprey_types::numeric::Numeric;

const RESULT_OK: &str = "Success";
const RESULT_ERR: &str = "Failure";

pub(super) fn is_literal(expression: &Expr) -> bool {
    match expression {
        Expr::Integer(_) | Expr::Float(_) | Expr::Bool(_) => true,
        Expr::Unary { op, operand } => op == "-" && is_literal(operand),
        Expr::Call {
            function,
            arguments,
            ..
        } => {
            matches!(callee(function), Expr::Identifier(name)
            if Numeric::conversion_target(name).is_some())
                && matches!(arguments.as_slice(), [value] if is_literal(value))
        }
        _ => false,
    }
}

pub(super) fn int_literal(n: i64) -> String {
    match n {
        i64::MIN => "LONG_MIN_WORD".to_string(),
        n if n < 0 => format!("(-(long){})", -n),
        n => format!("((long){n})"),
    }
}

pub(super) fn float_literal(f: f64) -> String {
    format!("0x{:016x}ul", f.to_bits())
}

pub(super) fn describe(expression: &Expr) -> &'static str {
    match expression {
        Expr::Lambda { .. } => "a function value",
        Expr::Str(_) | Expr::InterpolatedStr(_) => "a string",
        Expr::List(..) => "a list",
        Expr::FieldAccess { .. } => "a field access",
        Expr::TypeConstructor { .. } | Expr::Object(_) | Expr::Update { .. } => "a record",
        Expr::Perform { .. } => "an effect operation",
        _ => "this expression",
    }
}

/// The callee behind an explicit type application.
pub(super) fn callee(function: &Expr) -> &Expr {
    match function {
        Expr::TypeApply { function, .. } => callee(function),
        other => other,
    }
}

/// `gpuGet(buffer, index) ?: fallback`, as the parser desugars it.
pub(super) fn gpu_get(value: &Expr) -> Option<(&Expr, &Expr)> {
    let Expr::Call {
        function,
        arguments,
        ..
    } = value
    else {
        return None;
    };
    let [buffer, index] = arguments.as_slice() else {
        return None;
    };
    matches!(callee(function), Expr::Identifier(name) if name == "gpuGet")
        .then_some((buffer, index))
}

pub(super) fn elvis_fallback(arms: &[MatchArm]) -> Option<&Expr> {
    let [ok, err] = arms else {
        return None;
    };
    let is_ok = matches!((&ok.pattern, &ok.body),
        (Pattern::Constructor { name, fields, sub_patterns }, Expr::Identifier(bound))
        if name == RESULT_OK && sub_patterns.is_empty() && matches!(fields.as_slice(), [field] if field == bound));
    let is_err = matches!(&err.pattern, Pattern::Constructor { name, sub_patterns, .. }
        if name == RESULT_ERR && matches!(sub_patterns.as_slice(), [Pattern::Wildcard]));
    (is_ok && is_err).then_some(&err.body)
}

/// A two-arm boolean match, in either order; a wildcard second arm is the
/// other case.
pub(super) fn bool_arms(arms: &[MatchArm]) -> Option<(&Expr, &Expr)> {
    let [first, second] = arms else {
        return None;
    };
    let literal = |pattern: &Pattern| match pattern {
        Pattern::Literal(value) => match value.as_ref() {
            Expr::Bool(b) => Some(*b),
            _ => None,
        },
        _ => None,
    };
    let (Some(a), b) = (literal(&first.pattern), literal(&second.pattern)) else {
        return None;
    };
    let other_is_rest = b == Some(!a) || matches!(second.pattern, Pattern::Wildcard);
    other_is_rest.then_some(if a {
        (&first.body, &second.body)
    } else {
        (&second.body, &first.body)
    })
}

pub(super) fn int_binary(
    emitter: &mut Emitter<'_>,
    op: &str,
    n: Numeric,
    l: &str,
    r: &str,
) -> Emitted {
    let suffix = super::numeric::suffix(n);
    Ok(match op {
        "+" => emitter.checked(Ty::Num(n), &format!("osprey_add{suffix}({l}, {r}, fault)")),
        "-" => emitter.checked(Ty::Num(n), &format!("osprey_sub{suffix}({l}, {r}, fault)")),
        "*" => emitter.checked(Ty::Num(n), &format!("osprey_mul{suffix}({l}, {r}, fault)")),
        "%" => emitter.checked(Ty::Num(n), &format!("osprey_rem{suffix}({l}, {r}, fault)")),
        "/" => emitter.checked(
            Ty::FLOAT,
            &format!("osprey_fdiv(from_long((long)({l})), from_long((long)({r})), fault)"),
        ),
        "==" | "!=" | "<" | "<=" | ">" | ">=" => (Ty::Bool, format!("({l} {op} {r})")),
        _ => return Err(format!("`{op}` over {} has no device form", n.name())),
    })
}

pub(super) fn float_binary(
    emitter: &mut Emitter<'_>,
    op: &str,
    n: Numeric,
    l: &str,
    r: &str,
) -> Emitted {
    let compute = n.float_compute();
    Ok(match compute {
        Numeric::FLOAT => match op {
            "+" => (Ty::FLOAT, format!("add64({l}, {r})")),
            "-" => (Ty::FLOAT, format!("sub64({l}, {r})")),
            "*" => (Ty::FLOAT, format!("multiply64({l}, {r})")),
            "/" => emitter.checked(Ty::FLOAT, &format!("osprey_fdiv({l}, {r}, fault)")),
            "%" => emitter.checked(Ty::FLOAT, &format!("osprey_frem({l}, {r}, fault)")),
            "==" => (Ty::Bool, format!("eq64({l}, {r})")),
            "!=" => (Ty::Bool, format!("(!eq64({l}, {r}))")),
            "<" => (Ty::Bool, format!("lt64({l}, {r})")),
            "<=" => (Ty::Bool, format!("le64({l}, {r})")),
            ">" => (Ty::Bool, format!("lt64({r}, {l})")),
            ">=" => (Ty::Bool, format!("le64({r}, {l})")),
            _ => return Err(format!("`{op}` over floats has no device form")),
        },
        _ => match op {
            "+" | "-" | "*" => (Ty::Num(compute), format!("((float)(({l}) {op} ({r})))")),
            "/" => emitter.checked(Ty::Num(compute), &format!("osprey_fdiv32({l}, {r}, fault)")),
            "%" => emitter.checked(Ty::Num(compute), &format!("osprey_frem32({l}, {r}, fault)")),
            "==" | "!=" | "<" | "<=" | ">" | ">=" => (Ty::Bool, format!("(({l}) {op} ({r}))")),
            _ => return Err(format!("`{op}` over floats has no device form")),
        },
    })
}
