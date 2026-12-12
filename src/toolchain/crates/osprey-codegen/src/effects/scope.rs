//! Which activation answers: `instance E` capabilities and `mask`. A
//! capability is a runtime identity drawn from `__osprey_instance_new`; an
//! effect form that names one resolves its effect from the checker and passes
//! the identity to the runtime, which answers it only from that identity's
//! handlers. The default identity is `0`. Implements [EFFECTS-INSTANCE] and
//! [EFFECTS-MASK].

use super::{declare_stack, gen_expr, Codegen, CodegenError, Expr, LType, Result, Value};
use osprey_ast::Position;

/// The runtime identity of the default (unnamed) capability.
pub(super) const DEFAULT_INSTANCE: &str = "0";

/// The effect an effect form performs and the identity it answers: the
/// written effect at the default identity, or a capability's effect at the
/// value bound to its name.
pub(super) struct Target {
    pub(super) effect: String,
    pub(super) instance: String,
}

pub(super) fn target(
    cg: &mut Codegen,
    written: &str,
    position: Option<Position>,
) -> Result<Target> {
    let capability = position.and_then(|at| cg.prog.capabilities.get(&(at.line, at.column)));
    let Some(effect) = capability.cloned() else {
        return Ok(Target {
            effect: osprey_ast::effect_name::base(written).to_owned(),
            instance: DEFAULT_INSTANCE.to_owned(),
        });
    };
    let name = osprey_ast::effect_name::base(written).to_owned();
    let value = gen_expr(cg, &Expr::Identifier(name))?;
    if value.ty != LType::I64 {
        return Err(CodegenError::invalid(format!(
            "capability `{written}` is not a capability identity"
        )));
    }
    Ok(Target {
        effect,
        instance: value.operand,
    })
}

/// `instance E`: a fresh identity.
pub(crate) fn gen_instance(cg: &mut Codegen) -> Value {
    let id = cg.call("i64", "__osprey_instance_new", "", &[]);
    Value::new(id, LType::I64)
}

/// `mask E { body }`: hide the activation answering each of E's operations
/// at the target identity while `body` runs, then restore it on every exit.
pub(crate) fn gen_mask(
    cg: &mut Codegen,
    effect: &str,
    body: &Expr,
    position: Option<Position>,
) -> Result<Value> {
    let target = target(cg, effect, position)?;
    let site = crate::effect_generics::site_handler_ops(cg, position)?;
    let key = crate::effect_generics::runtime_effect_key(cg, &target.effect, &site.effect_args)?;
    let mut operations: Vec<String> = site.ops.keys().cloned().collect();
    operations.sort();
    let (abort_ops, runtime_ops): (Vec<_>, Vec<_>) = operations
        .into_iter()
        .partition(|op| cg.is_abort_op(&target.effect, op));
    let saved_abort = if abort_ops.is_empty() {
        None
    } else {
        let ctx_p = super::abort_ctx::ctx_struct_ptr(cg);
        let handlers_p = super::abort_ctx::field_ptr(cg, &ctx_p, 6);
        let prev = cg.emit_reg(format!("load i8*, i8** {handlers_p}"));
        let mut head = prev.clone();
        for op in &abort_ops {
            let op_id = cg.operation_id(&key, op)?;
            head =
                super::abort_handler::link_abort_node(cg, &head, op_id, 0, &target.instance, "0");
        }
        cg.emit(format!("store i8* {head}, i8** {handlers_p}"));
        Some((handlers_p, prev))
    };
    if !runtime_ops.is_empty() {
        declare_stack(cg);
        for op in &runtime_ops {
            let op_id = cg.operation_id(&key, op)?.to_string();
            drop(cg.call(
                "i32",
                "__osprey_handler_mask",
                "i32, i64",
                &[&op_id, &target.instance],
            ));
        }
    }
    let unwind_lbl = cg.fresh_label();
    let slot_start = cg.arc_slot_count;
    cg.abort.regions.push(super::abort_ctx::AbortRegion {
        unwind_label: unwind_lbl.clone(),
    });
    let res = gen_expr(cg, body);
    drop(cg.abort.regions.pop());
    let value = res?;
    let slot_end = cg.arc_slot_count;
    restore_mask(cg, saved_abort.as_ref(), runtime_ops.len());
    let done = cg.fresh_label();
    cg.emit(format!("br label %{done}"));
    cg.start_block(&unwind_lbl);
    restore_mask(cg, saved_abort.as_ref(), runtime_ops.len());
    crate::arc::release_slot_range(cg, slot_start, slot_end);
    let ctx_p = super::abort_ctx::ctx_struct_ptr(cg);
    super::abort_try::branch_to_outer_abort(cg, &ctx_p);
    cg.start_block(&done);
    Ok(value)
}

fn restore_mask(cg: &mut Codegen, saved_abort: Option<&(String, String)>, runtime_count: usize) {
    if let Some((handlers_p, prev)) = saved_abort {
        cg.emit(format!("store i8* {prev}, i8** {handlers_p}"));
    }
    for _ in 0..runtime_count {
        drop(cg.emit_reg("call i32 @__osprey_handler_pop()"));
    }
}

/// Push one handler entry at `instance`. The default identity keeps the
/// identity-free runtime entry points.
pub(super) fn push_handler(cg: &mut Codegen, instance: &str, entry: [&str; 4]) {
    let [op_id, fp, env, activation] = entry;
    if instance == DEFAULT_INSTANCE {
        drop(cg.emit_reg(format!(
            "call i32 @__osprey_handler_push_scoped(i32 {op_id}, i8* {fp}, i8* {env}, i32 {activation})"
        )));
        return;
    }
    drop(cg.call(
        "i32",
        "__osprey_handler_push_in",
        "i32, i64, i8*, i8*, i32",
        &[op_id, instance, fp, env, activation],
    ));
}

/// `__osprey_handler_<base>(op[, instance])` returning `ret`: the identity-free
/// entry point for the default identity, else its `_in` form.
pub(super) fn lookup(
    cg: &mut Codegen,
    base: &str,
    ret: &str,
    op_id: &str,
    instance: &str,
) -> String {
    if instance == DEFAULT_INSTANCE {
        return cg.emit_reg(format!("call {ret} @__osprey_handler_{base}(i32 {op_id})"));
    }
    cg.call(
        ret,
        &format!("__osprey_handler_{base}_in"),
        "i32, i64",
        &[op_id, instance],
    )
}
