//! Typed operation requests and arithmetic dispatch.
use super::scope::lookup;
use super::{
    declare_stack, emit_unhandled_guard, gen_expr, op_sig_for, Codegen, CodegenError, Expr, OpSig,
    Result, Value,
};

/// `perform Effect.op(args)` — look up the active handler and call it. An
/// erased (generic) slot boxes its argument and unboxes its result against
/// the signature inference resolved for this site. Implements
/// [EFFECTS-GENERIC-RUNTIME].
pub(crate) fn gen_perform(
    cg: &mut Codegen,
    effect: &str,
    operation: &str,
    args: &[Expr],
    position: Option<osprey_ast::Position>,
) -> Result<Value> {
    declare_stack(cg);
    let target = super::scope::target(cg, effect, position)?;
    let effect = target.effect.as_str();
    let sig = op_sig_for(cg, effect, operation)?;
    let site = crate::effect_generics::site_perform_op(cg, position)?;
    // Look up the handler under the instantiation-mangled key, so a
    // mismatched instantiation misses (a loud unhandled-effect abort) rather
    // than reaching a handler of the wrong type. Implements
    // [EFFECTS-GENERIC-RUNTIME].
    let lookup_key = crate::effect_generics::runtime_effect_key(effect, &site.effect_args)?;
    if args.len() != sig.params.len() || site.op.params.len() != sig.params.len() {
        return Err(CodegenError::invalid(
            "perform argument arity differs from its checked operation",
        ));
    }

    // Evaluate + coerce arguments to the operation's parameter types. A list
    // literal escapes here: the arm sees only `List<T>`, so its flat layout
    // becomes a runtime list ([`crate::listlit::escaping`]); an arm that stored
    // `[a, b]` and printed it read the flat header and segfaulted.
    let mut typed = Vec::new();
    for (i, a) in args.iter().enumerate() {
        let v = gen_expr(cg, a)?;
        let v = crate::listlit::escaping(cg, v);
        let v = if sig.param_is_erased(i)? {
            crate::effect_generics::box_erased(
                cg,
                v,
                site.op
                    .params
                    .get(i)
                    .ok_or_else(|| CodegenError::invalid("missing checked operation parameter"))?,
            )?
        } else {
            crate::cast::coerce_param(cg, v, &sig.param(i)?)?
        };
        typed.push(v.typed());
    }

    let request = Request {
        lookup_key: &lookup_key,
        operation,
        instance: &target.instance,
    };
    let answer = dispatch_request(cg, &request, &sig, &site.op.ret, typed)?;
    Ok(if site.op.ret.is_named(osprey_types::names::NEVER) {
        diverge(cg)
    } else {
        answer
    })
}

/// An `abort` operation returns `never`: its handler abandons the region, so
/// the call has no returning edge. The block ends in `unreachable`, and the
/// code after it lowers into a fresh block no edge reaches, typed only so it
/// stays well-formed IR. Implements [MULTI-DECL-ABORT-RESULT].
fn diverge(cg: &mut Codegen) -> Value {
    cg.emit("unreachable");
    let dead = cg.fresh_label();
    cg.start_block(&dead);
    Value::never()
}

/// What one request asks for: the operation of an effect instantiation,
/// answered at a capability identity ([EFFECTS-INSTANCE]).
pub(super) struct Request<'a> {
    lookup_key: &'a str,
    operation: &'a str,
    instance: &'a str,
}

/// [ARITH-EFFECT-OPS] An arithmetic fault abandons the current computation.
pub(crate) fn gen_arithmetic_request(cg: &mut Codegen, operation: &str) -> Result<()> {
    let name = format!("osp.arith.fault.{operation}");
    if cg.arithmetic_faults.insert(name.clone()) {
        emit_arithmetic_fault(cg, &name, operation)?;
    }
    cg.emit(format!("notail call preserve_mostcc void @{name}()"));
    cg.emit("unreachable");
    Ok(())
}

fn emit_arithmetic_fault(cg: &mut Codegen, name: &str, operation: &str) -> Result<()> {
    declare_stack(cg);
    let sig = op_sig_for(cg, osprey_ast::ARITH_EFFECT, operation)?;
    let request = Request {
        lookup_key: osprey_ast::ARITH_EFFECT,
        operation,
        instance: super::scope::DEFAULT_INSTANCE,
    };
    let saved = cg.enter_nested_fn();
    let payload = crate::aggregate::arith_fault(cg, arith_kind(operation)?)?;
    let typed = crate::cast::coerce_param(cg, payload, &sig.param(0)?)?.typed();
    let never = osprey_types::Type::con(osprey_types::names::NEVER, Vec::new());
    drop(dispatch_request(cg, &request, &sig, &never, vec![typed])?);
    cg.emit("unreachable");
    cg.exit_nested_fn(saved, "void", name, &[]);
    cg.mark_last_function_cold();
    Ok(())
}

fn arith_kind(operation: &str) -> Result<&str> {
    match operation {
        "overflow" => Ok("Overflow"),
        "divideByZero" => Ok("DivideByZero"),
        "remainderByZero" => Ok("RemainderByZero"),
        _ => Err(CodegenError::invalid("unknown arithmetic fault")),
    }
}

pub(super) fn dispatch_request(
    cg: &mut Codegen,
    request: &Request<'_>,
    sig: &OpSig,
    ret: &osprey_types::Type,
    typed: Vec<String>,
) -> Result<Value> {
    let instance = request.instance;
    let op_id = cg
        .operation_id(request.lookup_key, request.operation)?
        .to_string();
    let raw = lookup(cg, "lookup", "i8*", &op_id, instance);
    // A missed lookup returns null — abort with a message instead of calling
    // a null pointer (an instantiation mismatch on a generic effect misses by
    // design, [EFFECTS-GENERIC-RUNTIME]).
    emit_unhandled_guard(cg, &raw, request.lookup_key, request.operation);
    let env = lookup(cg, "lookup_env", "i8*", &op_id, instance);
    let fp = cg.emit_reg(format!("bitcast i8* {raw} to {}", sig.fn_ptr_ty()));
    let ret_ty = sig.ret_ty();
    let r = cg.fresh_reg();
    let mut call_args = vec![format!("i8* {env}")];
    call_args.extend(typed);
    let scope =
        (!sig.mode.is_control()).then(|| lookup(cg, "suspend_scope", "i8*", &op_id, instance));
    cg.emit(format!(
        "{r} = call {ret_ty} {fp}({})",
        call_args.join(", ")
    ));
    if let Some(scope) = scope {
        cg.call_void("__osprey_handler_restore_scope", "i8*", &[&scope]);
    }
    if sig.ret_erased {
        let v = crate::effect_generics::unbox_erased(cg, &r, ret);
        crate::arc::own(cg, &v);
        return Ok(v);
    }
    // The answer keeps the operation's declared Osprey type, so a receiver-
    // directed builtin (`length`, `isEmpty`) dispatches on a `List`/`Map`
    // handle instead of reading it as a string [BUILTIN-COLLECTION-LENGTH].
    let out = match sig.ret_result_inner {
        Some(inner) => Value::result(r, inner),
        None => Value::new(r, sig.ret).with_owner(crate::types::owner_name(&cg.prog, ret)),
    };
    // The handler fn's epilogue transferred +1 [GC-ARC-PERCEUS].
    crate::arc::own(cg, &out);
    Ok(out)
}
