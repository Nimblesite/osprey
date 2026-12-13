//! Storage width fixups and scoped combinator failure exits for GPU kernels
//! [GPU-BUFFER-ELEM] [ERR-MODEL-GAPS-GPU] [GPU-KERNEL-FAILURE].
use super::{elem_owner, GPU_OWNER};
use crate::arc::FrameKind;
use crate::builder::Codegen;
use crate::effects::{
    abort_target_address, alloc_activation_id, branch_to_outer_abort, build_arith_failure,
    ctx_struct_ptr, field_ptr, raise_user_abort, AbortRegion, Cleanup, LocalTryTarget,
    DEFAULT_INSTANCE,
};
use crate::error::Result;
use crate::llty::{LType, Value, RESULT_STRUCT};

pub(super) fn width(owner: &str) -> String {
    let elem = owner
        .strip_prefix(super::GPU_TAG)
        .map(crate::llty::elem_of_spelling);
    match elem.map(|(ty, _)| ty) {
        Some(LType::Num(n)) => n.bytes(),
        Some(LType::I1) => 1,
        _ => 8,
    }
    .to_string()
}

pub(super) fn raw(cg: &mut Codegen, len: &str, owner: &str) -> String {
    cg.call("i8*", "osprey_gpu_alloc", "i64, i64", &[len, &width(owner)])
}

#[must_use]
pub(super) struct Pending {
    pub(super) value: Value,
}

impl Pending {
    pub(super) fn new(cg: &mut Codegen, len: &str) -> Self {
        let value = Value::handle(raw(cg, len, GPU_OWNER), GPU_OWNER.to_string());
        crate::arc::own(cg, &value);
        Self { value }
    }

    pub(super) fn finish(self, cg: &mut Codegen, elem: Option<LType>) -> Result<Value> {
        let owner = elem_owner(elem);
        cg.fix_instruction(
            &self.value.operand,
            ", i64 8)",
            &format!(", i64 {})", width(&owner)),
        )?;
        Ok(self.value.with_owner(Some(owner)))
    }
}

/// [ERR-MODEL-GAPS-GPU] [GPU-KERNEL-FAILURE] Scoped combinator boundary:
/// kernel `Arith` faults (device statuses `-2`/`-3`/`-4` or host kernel loop)
/// return `Failure { error: ArithFault { kind } }`, while allocation, decline,
/// dispatch, negative-count and readback errors abort through `GpuBackend.fail`.
pub(super) struct Operation {
    op_name: &'static str,
    ctx_p: String,
    id: String,
    arith_p: String,
    prev_arith: String,
    error: String,
    unwind: String,
    slot_start: usize,
    saved_local_try: Option<LocalTryTarget>,
}

impl Operation {
    pub(super) fn new(cg: &mut Codegen, op_name: &'static str) -> Self {
        crate::extern_call::clear_io_error(cg);
        let ctx_p = ctx_struct_ptr(cg);
        let id = alloc_activation_id(cg, &ctx_p);
        let arith_p = field_ptr(cg, &ctx_p, 2);
        let prev_arith = cg.emit_reg(format!("load i64, i64* {arith_p}"));
        cg.emit(format!("store i64 {id}, i64* {arith_p}"));
        let (error, unwind) = (cg.fresh_label(), cg.fresh_label());
        let outer_mark = crate::arc::frame_mark(cg);
        crate::arc::open_conditional(cg, outer_mark);
        crate::arc::push_frame(cg, FrameKind::Scope);
        let slot_start = cg.arc_slot_count;
        cg.abort.regions.push(AbortRegion {
            unwind_label: unwind.clone(),
        });
        let saved_local_try = cg.local_try.take();
        Self {
            op_name,
            ctx_p,
            id,
            arith_p,
            prev_arith,
            error,
            unwind,
            slot_start,
            saved_local_try,
        }
    }

    pub(super) fn reject(&self, cg: &mut Codegen, condition: &str) {
        let ready = cg.fresh_label();
        cg.emit(format!(
            "br i1 {condition}, label %{}, label %{ready}",
            self.error
        ));
        cg.start_block(&ready);
    }

    pub(super) fn allocated(&self, cg: &mut Codegen, buffer: &Value) {
        let failed = cg.emit_reg(format!("icmp eq i8* {}, null", buffer.operand));
        self.reject(cg, &failed);
    }

    pub(super) fn launch_status(&self, cg: &mut Codegen, status: &str) -> Result<()> {
        let other = cg.fresh_label();
        // osprey_gpu_launch reports -1 minus the first failing lane's kind.
        let faults = [-2, -3, -4].map(|code| (code, cg.fresh_label()));
        let cases = faults
            .iter()
            .map(|(code, label)| format!("i32 {code}, label %{label}"))
            .collect::<Vec<_>>()
            .join(" ");
        cg.emit(format!("switch i32 {status}, label %{other} [ {cases} ]"));
        for ((_, label), operation) in faults.into_iter().zip(osprey_ast::ARITH_FAULT_OPERATIONS) {
            cg.start_block(&label);
            crate::effects::gen_arithmetic_request(cg, operation)?;
        }
        cg.start_block(&other);
        self.status(cg, status);
        Ok(())
    }

    fn status(&self, cg: &mut Codegen, status: &str) {
        let failed = cg.emit_reg(format!("icmp slt i32 {status}, 0"));
        self.reject(cg, &failed);
    }

    pub(super) fn readable(&self, cg: &mut Codegen, source: &Value) {
        let status = cg.call(
            "i32",
            "osprey_gpu_readable",
            "i8*, i64",
            &[&source.operand, "0"],
        );
        self.status(cg, &status);
    }

    pub(super) fn finish(
        mut self,
        cg: &mut Codegen,
        value: impl FnOnce(&mut Codegen) -> Result<Value>,
    ) -> Result<Value> {
        let value = value(cg)?;
        let inner = value.ty;
        let done = cg.fresh_label();
        cg.emit(format!(
            "store i64 {}, i64* {}",
            self.prev_arith, self.arith_p
        ));
        let ok = crate::result::make_ok(cg, value, inner)?;
        crate::arc::detach_entry(cg, &ok.operand);
        crate::arc::pop_frame(cg);
        let from_ok = cg.snapshot_to(&done);

        cg.start_block(&self.error);
        emit_backend_abort(cg, self.op_name)?;
        let slot_end = cg.arc_slot_count;
        drop(cg.abort.regions.pop());
        cg.local_try = self.saved_local_try.take();

        let (err, from_err) = emit_combinator_unwind(cg, &self, slot_end, inner, &done)?;
        Ok(join_combinator_result(
            cg, ok, &from_ok, &err, &from_err, inner, &done,
        ))
    }
}

fn emit_backend_abort(cg: &mut Codegen, op_name: &'static str) -> Result<()> {
    let raw_reason = crate::extern_call::take_io_error(cg);
    let is_null = cg.emit_reg(format!("icmp eq i8* {raw_reason}, null"));
    let (null_bb, reason_bb) = (cg.fresh_label(), cg.fresh_label());
    cg.emit(format!(
        "br i1 {is_null}, label %{null_bb}, label %{reason_bb}"
    ));
    cg.start_block(&null_bb);
    let fallback = cg.string_constant("GPU operation failed");
    raise_gpu_backend_fail(cg, op_name, &fallback)?;
    cg.start_block(&reason_bb);
    let reason = Value::new(raw_reason, LType::Str);
    raise_gpu_backend_fail(cg, op_name, &reason)
}

fn raise_gpu_backend_fail(cg: &mut Codegen, op_name: &'static str, message: &Value) -> Result<()> {
    let fault = crate::aggregate::gpu_backend_fault(cg, op_name, message)?;
    let op_id = cg.operation_id(
        osprey_types::names::GPU_BACKEND,
        osprey_types::names::GPU_BACKEND_FAIL,
    )?;
    drop(raise_user_abort(
        cg,
        op_id,
        DEFAULT_INSTANCE,
        osprey_types::names::GPU_BACKEND,
        osprey_types::names::GPU_BACKEND_FAIL,
        &[fault],
    ));
    cg.emit("unreachable");
    Ok(())
}

fn emit_combinator_unwind(
    cg: &mut Codegen,
    op: &Operation,
    slot_end: usize,
    inner: LType,
    done: &str,
) -> Result<(Value, String)> {
    cg.start_block(&op.unwind);
    cg.emit(format!("store i64 {}, i64* {}", op.prev_arith, op.arith_p));
    crate::arc::release_slot_range(cg, op.slot_start, slot_end);
    let tgt_p = abort_target_address(cg, Some(&op.ctx_p));
    let tgt = cg.emit_reg(format!("load i64, {tgt_p}"));
    let is_ours = cg.emit_reg(format!("icmp eq i64 {tgt}, {}", op.id));
    let outer_lbl = cg.open_guard(&is_ours);
    cg.emit(format!("store i64 0, {tgt_p}"));
    let err = build_arith_failure(cg, &op.ctx_p, inner, Cleanup::None)?;
    let from_err = cg.snapshot_to(done);
    cg.start_block(&outer_lbl);
    branch_to_outer_abort(cg, &op.ctx_p);
    Ok((err, from_err))
}

fn join_combinator_result(
    cg: &mut Codegen,
    ok: Value,
    from_ok: &str,
    err: &Value,
    from_err: &str,
    inner: LType,
    done: &str,
) -> Value {
    cg.start_block(done);
    crate::arc::close_conditional(cg);
    let joined = cg.emit_reg(format!(
        "phi {RESULT_STRUCT}* [ {}, %{from_ok} ], [ {}, %{from_err} ]",
        ok.operand, err.operand
    ));
    let mut out = Value::result(joined, inner).with_payload_owner(ok.payload_owner);
    out.result_payload_type = ok.result_payload_type;
    out.inferred_type = cg
        .expression_type
        .clone()
        .filter(|ty| ty.is_named(osprey_types::names::RESULT))
        .or_else(|| Some(osprey_types::arith_checked(osprey_types::Type::Var(0))));
    crate::arc::own(cg, &out);
    out
}

/// A checked launch returns 1 for device success and 0 for the host loop.
pub(super) fn host_fallback(cg: &mut Codegen, done: &str) -> String {
    let (host, join) = (cg.fresh_label(), cg.fresh_label());
    let ran = cg.emit_reg(format!("icmp ne i32 {done}, 0"));
    cg.emit(format!("br i1 {ran}, label %{join}, label %{host}"));
    cg.start_block(&host);
    join
}

pub(super) fn rejoin(cg: &mut Codegen, join: &str) {
    cg.emit(format!("br label %{join}"));
    cg.start_block(join);
}
