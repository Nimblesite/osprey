//! Static eligibility analysis for local-exit `try` lowering [ARITH-CHECKED] [ERR-MODEL-SEVEN].
use crate::builder::Codegen;
use crate::effects::{abort_ctx, arith_tag, arith_tag::FnAbortAbi, scope};
use osprey_ast::{AstNode, Expr, Stmt};

/// Whether `body` can transfer control to an enclosing handler outside `try`
/// or block/diverge (so an outer or deadline abort could bypass `try`).
pub(in crate::effects) fn body_has_outer_control(cg: &Codegen, body: &Expr) -> bool {
    let mut shadowed = std::collections::HashSet::new();
    expr_reaches(cg, body, false, &mut shadowed, |req| {
        req.operations
            .iter()
            .any(|op| !arith_tag::is_arith_operation(op))
    })
}

/// Whether a sealed `Arith` handler can lower with direct local exits.
pub(in crate::effects) fn can_lower_locally(
    cg: &Codegen,
    effect: &str,
    body: &Expr,
    instance: &str,
) -> bool {
    let mut shadowed = std::collections::HashSet::new();
    effect == osprey_ast::ARITH_EFFECT
        && instance == scope::DEFAULT_INSTANCE
        && !expr_reaches(cg, body, true, &mut shadowed, |req| {
            req.operations
                .iter()
                .any(|op| arith_tag::is_arith_operation(op))
        })
}

fn expr_reaches(
    cg: &Codegen,
    expr: &Expr,
    local_arith_mode: bool,
    shadowed: &mut std::collections::HashSet<String>,
    needs_effect: fn(&osprey_types::EffectRequirements) -> bool,
) -> bool {
    match expr {
        Expr::Lambda { .. } => false,
        Expr::Block {
            statements, value, ..
        } => {
            let mut inner = shadowed.clone();
            for stmt in statements {
                if stmt_reaches(cg, stmt, local_arith_mode, &mut inner, needs_effect) {
                    return true;
                }
            }
            value
                .as_deref()
                .is_some_and(|v| expr_reaches(cg, v, local_arith_mode, &mut inner, needs_effect))
        }
        Expr::Spawn { deadline, .. } => deadline.as_deref().is_some_and(|budget| {
            expr_reaches(cg, budget, local_arith_mode, shadowed, needs_effect)
        }),
        Expr::Handler {
            effect,
            return_clause,
            finally,
            ..
        } if local_arith_mode
            && osprey_ast::effect_name::base(effect) == osprey_ast::ARITH_EFFECT =>
        {
            return_clause.as_deref().is_some_and(|clause| {
                expr_reaches(cg, clause, local_arith_mode, shadowed, needs_effect)
            }) || finally.as_deref().is_some_and(|clause| {
                expr_reaches(cg, clause, local_arith_mode, shadowed, needs_effect)
            })
        }
        Expr::Handler { .. } if local_arith_mode => true,
        Expr::Await(_) | Expr::Send { .. } | Expr::Recv(_) | Expr::Select { .. }
            if !local_arith_mode =>
        {
            true
        }
        Expr::Perform { .. } | Expr::MethodCall { .. } | Expr::Resume(_) => true,
        Expr::Mask { effect, body, .. } => {
            (local_arith_mode && osprey_ast::effect_name::base(effect) == osprey_ast::ARITH_EFFECT)
                || expr_reaches(cg, body, local_arith_mode, shadowed, needs_effect)
        }
        Expr::Pipe { left, right } => {
            expr_reaches(cg, left, local_arith_mode, shadowed, needs_effect)
                || expr_reaches(cg, right, local_arith_mode, shadowed, needs_effect)
                || (!matches!(right.as_ref(), Expr::Call { .. })
                    && call_reaches(cg, right, local_arith_mode, shadowed, needs_effect))
        }
        Expr::Match { value, arms } => {
            expr_reaches(cg, value, local_arith_mode, shadowed, needs_effect)
                || arms.iter().any(|arm| {
                    let mut inner = shadowed.clone();
                    inner.extend(osprey_ast::freevars::pattern_bindings(&arm.pattern));
                    expr_reaches(cg, &arm.body, local_arith_mode, &mut inner, needs_effect)
                })
        }
        Expr::Call {
            function,
            arguments,
            named_arguments,
            ..
        } => {
            call_reaches(cg, function, local_arith_mode, shadowed, needs_effect)
                || arguments
                    .iter()
                    .any(|arg| expr_reaches(cg, arg, local_arith_mode, shadowed, needs_effect))
                || named_arguments.iter().any(|arg| {
                    expr_reaches(cg, &arg.value, local_arith_mode, shadowed, needs_effect)
                })
        }
        _ => child_exprs_match(expr, |child| {
            expr_reaches(cg, child, local_arith_mode, shadowed, needs_effect)
        }),
    }
}

fn stmt_reaches(
    cg: &Codegen,
    stmt: &Stmt,
    local_arith_mode: bool,
    shadowed: &mut std::collections::HashSet<String>,
    needs_effect: fn(&osprey_types::EffectRequirements) -> bool,
) -> bool {
    match stmt {
        Stmt::Let { name, value, .. } => {
            let bad = expr_reaches(cg, value, local_arith_mode, shadowed, needs_effect);
            let _ = shadowed.insert(name.clone());
            bad
        }
        Stmt::Assignment { value, .. } | Stmt::Expr { value, .. } => {
            expr_reaches(cg, value, local_arith_mode, shadowed, needs_effect)
        }
        Stmt::Function { name, .. } => {
            let _ = shadowed.insert(name.clone());
            false
        }
        _ => false,
    }
}

fn unwrap_callee(mut expr: &Expr) -> &Expr {
    loop {
        match expr {
            Expr::Block {
                statements,
                value: Some(inner),
                ..
            } if statements.is_empty() => expr = inner,
            Expr::TypeApply { function, .. } => expr = function,
            _ => return expr,
        }
    }
}

fn call_reaches(
    cg: &Codegen,
    function: &Expr,
    local_arith_mode: bool,
    shadowed: &std::collections::HashSet<String>,
    needs_effect: fn(&osprey_types::EffectRequirements) -> bool,
) -> bool {
    let Expr::Identifier(name) = unwrap_callee(function) else {
        return true;
    };
    if shadowed.contains(name) || cg.lookup(name).is_some() {
        return true;
    }
    if cg.prog.ctors.contains_key(name) || is_unshadowed_pure_builtin(cg, name) {
        return false;
    }
    if !local_arith_mode && cg.abort_mod.blocking_fns.contains(name) {
        return true;
    }
    if local_arith_mode && is_local_arith_callee(cg, name) {
        return false;
    }
    !cg.prog.function_effects.get(name).is_some_and(|req| {
        !req.unresolved_callbacks && !req.unresolved_instances && !needs_effect(req)
    })
}

fn is_local_arith_callee(cg: &Codegen, name: &str) -> bool {
    if abort_ctx::is_wasm(cg)
        || cg.extern_params.contains_key(name)
        || cg.lambda_def(name).is_some()
        || cg.call_aliases.contains_key(name)
        || cg.fn_ptr_locals.contains_key(name)
        || cg.cell_slots.contains_key(name)
        || cg.module_globals.contains_key(name)
    {
        return false;
    }
    let abi = if cg.fn_params.contains_key(name) {
        arith_tag::user_fn_abort_abi(cg, name)
    } else if cg.fn_defs.contains_key(name) {
        arith_tag::monofn_abort_abi(cg, name, false)
    } else {
        return false;
    };
    matches!(
        abi,
        FnAbortAbi::None | FnAbortAbi::SwiftError | FnAbortAbi::ArithTag
    )
}

fn is_unshadowed_pure_builtin(cg: &Codegen, name: &str) -> bool {
    INLINE_OR_PURE_BUILTINS.contains(&name)
        && !cg.fn_params.contains_key(name)
        && !cg.fn_defs.contains_key(name)
        && cg.lookup(name).is_none()
}

fn child_exprs_match(expr: &Expr, mut check: impl FnMut(&Expr) -> bool) -> bool {
    let mut found = false;
    AstNode::Expression(expr).for_each_child(|child| {
        if found {
            return;
        }
        found = match child {
            AstNode::Expression(sub) => check(sub),
            AstNode::Statement(stmt) => stmt_matches(stmt, &mut check),
        };
    });
    found
}

fn stmt_matches(stmt: &Stmt, check: &mut impl FnMut(&Expr) -> bool) -> bool {
    match stmt {
        Stmt::Let { value, .. } | Stmt::Assignment { value, .. } | Stmt::Expr { value, .. } => {
            check(value)
        }
        _ => false,
    }
}

const INLINE_OR_PURE_BUILTINS: &[&str] = &[
    "intDiv",
    "abs",
    "wrapAdd",
    "wrapSub",
    "wrapMul",
    "satAdd",
    "satSub",
    "satMul",
    "checkedAdd",
    "checkedSub",
    "checkedMul",
    "toInt",
    "toInt8",
    "toInt16",
    "toInt32",
    "toUint8",
    "toUint16",
    "toUint32",
    "toFloat",
    "toFloat32",
    "toFloat16",
    "floatToInt",
    "floatBits",
    "floatFromBits",
    "float32Bits",
    "float32FromBits",
    "float16Bits",
    "float16FromBits",
    "bitAnd",
    "bitOr",
    "bitXor",
    "bitNot",
    "shiftLeft",
    "shiftRight",
    "shiftRightLogical",
    "min",
    "max",
    "sqrt",
    "pow",
    "floor",
    "ceil",
    "round",
    "sin",
    "cos",
    "tan",
    "exp",
    "ln",
    "tanh",
    "print",
    "toString",
    "length",
    "listLength",
    "listGet",
    "mapGet",
    "structuralEquals",
    "expect",
    "expectTrue",
    "expectError",
    "check",
    "checkAll",
];
