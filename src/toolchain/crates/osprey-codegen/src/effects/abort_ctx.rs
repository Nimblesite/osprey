//! Evidence-passing abort context (`OspAbortCtx`) for zero-coroutine `try` and
//! user `control abort -> never` handlers [ERR-MODEL-SEVEN] [MULTI-COST-ABORT].
//!
//! Field order matches `src/toolchain/compiler/runtime/abort_ctx.h` byte for byte.

use crate::builder::Codegen;
use crate::error::Result;
use crate::llty::Value;

mod abi;
mod target;
pub(crate) use abi::{
    arith_kind_tag, ABORT_ARITH_TAG, ABORT_CTX_TY, ABORT_DEADLINE, ABORT_HANDLER_BASE,
    ABORT_HANDLER_TY, ABORT_NONE,
};
pub(crate) use target::abort_target_address;
pub(super) use target::wasm_target_address;

const WASM_GLOBAL: &str = "@__osprey_abort_ctx";

#[derive(Clone)]
pub(crate) struct AbortRegion {
    pub(crate) unwind_label: String,
}

pub(super) const MOD_WASM_CTX: u16 = 1 << 0;
pub(super) const MOD_LOOKUP_FN: u16 = 1 << 1;
pub(super) const MOD_ARITH_DIE: u16 = 1 << 2;
pub(super) const MOD_FAULT_TAG: u16 = 1 << 3;
pub(super) const MOD_ARITH_TRACE: u16 = 1 << 4;
const MOD_WASM_TARGET: u16 = 1 << 5;
const MOD_WASM_SMUL: u16 = 1 << 6;
const MOD_WASM_UMUL: u16 = 1 << 7;
const MOD_OWNED_APPEND: u16 = 1 << 8;
const MOD_OWNED_PREPEND: u16 = 1 << 9;

#[derive(Default)]
pub(crate) struct AbortModuleState {
    emitted: u16,
    pub(crate) cold_prof_id: Option<usize>,
    pub(crate) arith_trace_file: Option<String>,
    pub(crate) trace_pos: Option<osprey_ast::Position>,
    pub(crate) mutually_recursive: std::collections::HashSet<String>,
    pub(crate) has_timed_spawn: bool,
    pub(crate) blocking_fns: std::collections::HashSet<String>,
    pub(crate) wasm_abort_target_global: bool,
}

impl AbortModuleState {
    pub(crate) fn new(arith_trace_file: Option<String>, wasm_abort_target_global: bool) -> Self {
        Self {
            arith_trace_file,
            wasm_abort_target_global,
            ..Self::default()
        }
    }

    pub(super) fn take_once(&mut self, bit: u16) -> bool {
        if self.emitted & bit != 0 {
            return false;
        }
        self.emitted |= bit;
        true
    }

    pub(crate) fn take_wasm_mul(&mut self, signed: bool) -> bool {
        self.take_once(if signed { MOD_WASM_SMUL } else { MOD_WASM_UMUL })
    }

    /// Whether the in-place list insert is still to be emitted.
    pub(crate) fn take_owned_insert(&mut self, append: bool) -> bool {
        self.take_once(if append {
            MOD_OWNED_APPEND
        } else {
            MOD_OWNED_PREPEND
        })
    }
}

#[derive(Default, Clone, Copy, PartialEq, Eq)]
pub(crate) enum AbortCtxSource {
    #[default]
    None,
    Param,
    LocalAlloca,
    EnvSlot,
}

#[derive(Default)]
pub(crate) struct AbortFnState {
    pub(crate) source: AbortCtxSource,
    pub(crate) abi: super::arith_tag::FnAbortAbi,
    pub(crate) ret_ty: Option<String>,
    pub(crate) used_abort_exit: bool,
    pub(crate) has_local_swift_err: bool,
    pub(crate) regions: Vec<AbortRegion>,
    pub(crate) tco_owned_slots: Vec<String>,
    pub(crate) arith_exit_edges: Vec<(String, String)>,
    pub(super) wasm_clear_at: Option<usize>,
    /// Entry-block register holding `osp_fiber_poll_armed_ptr()` [ERR-DEADLINE].
    pub(crate) poll_armed: Option<String>,
}

impl AbortFnState {
    pub(crate) fn set_param(&mut self, on: bool) {
        self.source = if on {
            AbortCtxSource::Param
        } else {
            AbortCtxSource::None
        };
        if on {
            self.abi = super::arith_tag::FnAbortAbi::CtxParam;
        }
    }

    pub(crate) fn set_abi(&mut self, abi: super::arith_tag::FnAbortAbi, ret_ty: Option<String>) {
        (self.abi, self.ret_ty) = (abi, ret_ty);
        self.source = if abi == super::arith_tag::FnAbortAbi::CtxParam {
            AbortCtxSource::Param
        } else {
            AbortCtxSource::None
        };
    }

    pub(crate) fn set_env(&mut self, on: bool) {
        self.source = if on {
            AbortCtxSource::EnvSlot
        } else {
            AbortCtxSource::None
        };
    }
}

pub(crate) fn is_wasm(cg: &Codegen) -> bool {
    cg.pointer_bytes == 4
}

pub(crate) fn callee_symbol(cg: &Codegen, name: &str) -> String {
    use super::arith_tag::{
        user_fn_abort_abi,
        FnAbortAbi::{ArithTag, CtxParam, SwiftError},
    };
    if !cg.only_entry_is_external()
        && matches!(
            user_fn_abort_abi(cg, name),
            ArithTag | SwiftError | CtxParam
        )
    {
        format!("{name}$osp")
    } else {
        name.to_owned()
    }
}

pub(crate) fn ctx_ptr(cg: &mut Codegen) -> String {
    if is_wasm(cg) {
        if cg.abort_mod.take_once(MOD_WASM_CTX) {
            cg.add_global(format!(
                "{WASM_GLOBAL} = internal global {ABORT_CTX_TY} zeroinitializer"
            ));
        }
        return cg.emit_reg(format!("bitcast {ABORT_CTX_TY}* {WASM_GLOBAL} to i8*"));
    }
    if cg.abort.source == AbortCtxSource::None {
        cg.abort.source = AbortCtxSource::LocalAlloca;
    }
    String::from("%__ctx")
}

pub(crate) fn ctx_struct_ptr(cg: &mut Codegen) -> String {
    let raw = ctx_ptr(cg);
    cg.emit_reg(format!("bitcast i8* {raw} to {ABORT_CTX_TY}*"))
}

pub(crate) fn abort_exit_label(cg: &mut Codegen) -> String {
    if let Some(region) = cg.abort.regions.last() {
        return region.unwind_label.clone();
    }
    cg.abort.used_abort_exit = true;
    String::from("__abort.exit")
}

pub(crate) fn field_ptr(cg: &mut Codegen, ctx_p: &str, index: u32) -> String {
    cg.emit_reg(format!(
        "getelementptr {ABORT_CTX_TY}, {ABORT_CTX_TY}* {ctx_p}, i32 0, i32 {index}"
    ))
}

pub(crate) fn alloc_activation_id(cg: &mut Codegen, ctx_p: &str) -> String {
    let next_p = field_ptr(cg, ctx_p, 1);
    let cur = cg.emit_reg(format!("load i64, i64* {next_p}"));
    let low = cg.emit_reg(format!("icmp ult i64 {cur}, {ABORT_HANDLER_BASE}"));
    let id = cg.emit_reg(format!(
        "select i1 {low}, i64 {ABORT_HANDLER_BASE}, i64 {cur}"
    ));
    let next = cg.emit_reg(format!("add i64 {id}, 1"));
    cg.emit(format!("store i64 {next}, i64* {next_p}"));
    id
}

pub(crate) fn check_after_call(cg: &mut Codegen) {
    let tgt_p = abort_target_address(cg, None);
    let tgt = cg.emit_reg(format!("load i64, {tgt_p}"));
    let aborted = cg.emit_reg(format!("icmp ne i64 {tgt}, {ABORT_NONE}"));
    let cont = cg.fresh_label();
    let prof = cg.cold_branch_suffix();
    if matches!(
        cg.abort.abi,
        super::arith_tag::FnAbortAbi::ArithTag | super::arith_tag::FnAbortAbi::SwiftError
    ) && cg.abort.regions.is_empty()
    {
        let bridge = cg.fresh_label();
        cg.emit(format!(
            "br i1 {aborted}, label %{bridge}, label %{cont}{prof}"
        ));
        cg.start_block(&bridge);
        let ctx_p = ctx_struct_ptr(cg);
        super::abort_try::branch_to_outer_abort(cg, &ctx_p);
    } else {
        let exit = abort_exit_label(cg);
        cg.emit(format!(
            "br i1 {aborted}, label %{exit}, label %{cont}{prof}"
        ));
    }
    cg.start_block(&cont);
    if cg.abort_mod.wasm_abort_target_global {
        cg.abort.wasm_clear_at = Some(cg.emission_position());
    }
}

pub(crate) fn call_arith_fault(cg: &mut Codegen, operation: &str) -> Result<()> {
    if cg.abort.regions.is_empty() {
        if cg.abort.abi == super::arith_tag::FnAbortAbi::SwiftError {
            let tag = super::arith_tag::arith_tag_code(operation)?;
            cg.emit(format!(
                "store i8* inttoptr (i64 {tag} to i8*), i8** %__arith_err"
            ));
            cg.abort.used_abort_exit = true;
            cg.emit("br label %__abort.exit");
            return Ok(());
        }
        if cg.abort.abi == super::arith_tag::FnAbortAbi::ArithTag {
            let tag = super::arith_tag::arith_tag_code(operation)?;
            let pred = cg.cur_block().to_owned();
            cg.abort.arith_exit_edges.push((pred, tag.to_string()));
            cg.abort.used_abort_exit = true;
            cg.emit("br label %__abort.exit");
            return Ok(());
        }
    }
    let name = format!("osp.arith.fault.{operation}");
    if cg.arithmetic_faults.insert(name.clone()) {
        emit_arith_fault_helper(cg, &name, operation)?;
    }
    if is_wasm(cg) {
        cg.emit(format!("notail call preserve_mostcc void @{name}()"));
    } else {
        let ctx = ctx_ptr(cg);
        cg.emit(format!(
            "notail call preserve_mostcc void @{name}(i8* {ctx})"
        ));
    }
    let exit = abort_exit_label(cg);
    cg.emit(format!("br label %{exit}"));
    Ok(())
}

fn emit_arith_fault_helper(cg: &mut Codegen, name: &str, operation: &str) -> Result<()> {
    let tag = arith_kind_tag(operation)?;
    let saved = cg.enter_nested_fn();
    cg.abort.set_param(!is_wasm(cg));
    let ctx_p = ctx_struct_ptr(cg);
    let arith_p = field_ptr(cg, &ctx_p, 2);
    let arith_tgt = cg.emit_reg(format!("load i64, i64* {arith_p}"));
    let unhandled = cg.emit_reg(format!("icmp eq i64 {arith_tgt}, 0"));
    let raise_lbl = cg.open_guard(&unhandled);
    emit_unhandled_die(cg, osprey_ast::ARITH_EFFECT, operation);
    cg.start_block(&raise_lbl);
    let tgt_p = abort_target_address(cg, Some(&ctx_p));
    let op_p = field_ptr(cg, &ctx_p, 3);
    cg.emit(format!("store i64 {arith_tgt}, {tgt_p}"));
    cg.emit(format!("store i64 {tag}, i64* {op_p}"));
    cg.emit("ret void");
    cg.exit_nested_fn(saved, "void", name, &[]);
    cg.mark_last_function_cold();
    Ok(())
}

pub(super) fn emit_unhandled_die(cg: &mut Codegen, effect: &str, operation: &str) {
    cg.add_extern("declare i32 @puts(i8*)");
    let stop = if cg.symbolic {
        cg.add_extern("declare void @abort()");
        "call void @abort()"
    } else {
        cg.add_extern("declare void @exit(i32)");
        "call void @exit(i32 1)"
    };
    let msg = cg.string_constant(&format!("unhandled effect: {effect}.{operation}"));
    drop(cg.emit_reg(format!("call i32 @puts(i8* {})", msg.operand)));
    cg.emit(stop);
    cg.emit("unreachable");
}

pub(crate) fn raise_user_abort(
    cg: &mut Codegen,
    op_id: u32,
    instance: &str,
    lookup_key: &str,
    operation: &str,
    args: &[Value],
) -> Value {
    super::abort_lookup::ensure_lookup_fn(cg);
    let raw_ctx = ctx_ptr(cg);
    let act = cg.emit_reg(format!(
        "call i64 @{}(i8* {raw_ctx}, i32 {op_id}, i64 {instance})",
        super::abort_lookup::LOOKUP_FN
    ));
    let missed = cg.emit_reg(format!("icmp eq i64 {act}, 0"));
    let ok_lbl = cg.open_guard(&missed);
    emit_unhandled_die(cg, lookup_key, operation);
    cg.start_block(&ok_lbl);
    store_abort_payload(cg, &raw_ctx, args);
    let exit = abort_exit_label(cg);
    cg.emit(format!("br label %{exit}"));
    let dead = cg.fresh_label();
    cg.start_block(&dead);
    Value::never()
}

fn store_abort_payload(cg: &mut Codegen, raw_ctx: &str, args: &[Value]) {
    let ctx_p = cg.emit_reg(format!("bitcast i8* {raw_ctx} to {ABORT_CTX_TY}*"));
    let (word, drop_fn) = pack_abort_args(cg, args);
    let pay_p = field_ptr(cg, &ctx_p, 4);
    let drop_p = field_ptr(cg, &ctx_p, 5);
    cg.emit(format!("store i64 {word}, i64* {pay_p}"));
    cg.emit(format!(
        "store void (i8*)* {drop_fn}, void (i8*)** {drop_p}"
    ));
}

fn pack_abort_args(cg: &mut Codegen, args: &[Value]) -> (String, String) {
    match args {
        [] => (String::from("0"), String::from("null")),
        [single] => pack_single_arg(cg, single),
        many => pack_multi_args(cg, many),
    }
}

fn pack_single_arg(cg: &mut Codegen, value: &Value) -> (String, String) {
    let managed = crate::arc::move_to_abort(cg, value);
    let boxed = crate::effect_generics::box_raw_value(cg, value.clone());
    let drop_fn = if managed {
        crate::arc::drop_fn_symbol(cg).unwrap_or("null").to_owned()
    } else {
        String::from("null")
    };
    (boxed.operand, drop_fn)
}

fn pack_multi_args(cg: &mut Codegen, args: &[Value]) -> (String, String) {
    let tys: Vec<_> = args.iter().map(Value::llvm_ty).collect();
    let sty = format!("{{ {} }}", tys.join(", "));
    let mf: Vec<_> = tys
        .iter()
        .map(|t| crate::meta::MetaField::of_slot_ty(t))
        .collect();
    let blk = cg.malloc_struct(&sty, cg.struct_meta(&mf));
    for (i, (arg, ty)) in args.iter().zip(&tys).enumerate() {
        let _ = crate::arc::move_to_abort(cg, arg);
        let slot = cg.emit_reg(format!("getelementptr {sty}, {sty}* {blk}, i32 0, i32 {i}"));
        cg.emit(format!("store {ty} {}, {ty}* {slot}", arg.operand));
    }
    let raw = cg.emit_reg(format!("bitcast {sty}* {blk} to i8*"));
    let word = cg.emit_reg(format!("ptrtoint i8* {raw} to i64"));
    (
        word,
        crate::arc::drop_fn_symbol(cg).unwrap_or("null").to_owned(),
    )
}

pub(crate) fn finish_function_abort(
    cg: &mut Codegen,
    ret: &str,
    c_boundary: bool,
) -> (Vec<String>, bool, bool, String) {
    let is_arith_tag = cg.abort.abi == super::arith_tag::FnAbortAbi::ArithTag && !c_boundary;
    let is_swift_err =
        cg.abort.abi == super::arith_tag::FnAbortAbi::SwiftError && !c_boundary && !is_wasm(cg);
    if cg.abort.used_abort_exit {
        if is_arith_tag {
            super::arith_tag::emit_arith_tag_exit_block(cg, ret);
        } else {
            emit_abort_exit_block(cg, ret);
        }
    }
    let mut lines = cg.take_cur_lines();
    if !is_wasm(cg) {
        hoist_abort_entry(cg, &mut lines, is_arith_tag, is_swift_err);
    }
    let prepend = cg.abort.source == AbortCtxSource::Param && !c_boundary && !is_wasm(cg);
    let actual_ret = if is_arith_tag {
        super::arith_tag::wrapped_ret_ty(ret)
    } else {
        ret.to_owned()
    };
    (lines, prepend, is_swift_err, actual_ret)
}

fn hoist_abort_entry(
    cg: &mut Codegen,
    lines: &mut Vec<String>,
    is_arith_tag: bool,
    is_swift_err: bool,
) {
    if is_swift_err {
        cg.add_extern("declare void @llvm.assume(i1)");
        hoist_entry_lines(
            lines,
            &[
                "  %__se.z0 = load i8*, i8** %__arith_err",
                "  %__se.z1 = icmp eq i8* %__se.z0, null",
                "  call void @llvm.assume(i1 %__se.z1)",
            ],
        );
    }
    if cg.abort.has_local_swift_err {
        hoist_entry_lines(
            lines,
            &[
                "  %__local_arith_err = alloca swifterror i8*",
                "  store i8* null, i8** %__local_arith_err",
            ],
        );
    }
    match cg.abort.source {
        AbortCtxSource::EnvSlot => hoist_entry_lines(
            lines,
            &[
                "  %__ctx.envp = bitcast i8* %__env to i8**",
                "  %__ctx = load i8*, i8** %__ctx.envp",
            ],
        ),
        AbortCtxSource::LocalAlloca => {
            let init = local_alloca_init(is_arith_tag || is_swift_err);
            let refs: Vec<&str> = init.iter().map(String::as_str).collect();
            hoist_entry_lines(lines, &refs);
        }
        AbortCtxSource::None | AbortCtxSource::Param => {}
    }
}

fn local_alloca_init(arith_sentinel: bool) -> Vec<String> {
    let mut out = vec![
        format!("  %__ctx.mem = alloca {ABORT_CTX_TY}"),
        format!("  %__ctx = bitcast {ABORT_CTX_TY}* %__ctx.mem to i8*"),
    ];
    let (next_id, arith_id) = if arith_sentinel {
        (ABORT_HANDLER_BASE, ABORT_ARITH_TAG)
    } else {
        (ABORT_NONE, ABORT_NONE)
    };
    let words = [ABORT_NONE, next_id, arith_id, ABORT_NONE, ABORT_NONE];
    for (idx, val) in words.into_iter().enumerate() {
        out.push(format!("  %__ctx.f{idx} = getelementptr {ABORT_CTX_TY}, {ABORT_CTX_TY}* %__ctx.mem, i32 0, i32 {idx}\n  store i64 {val}, i64* %__ctx.f{idx}"));
    }
    for (idx, ty) in [(5, "void (i8*)*"), (6, "i8*")] {
        out.push(format!("  %__ctx.f{idx} = getelementptr {ABORT_CTX_TY}, {ABORT_CTX_TY}* %__ctx.mem, i32 0, i32 {idx}\n  store {ty} null, {ty}* %__ctx.f{idx}"));
    }
    out
}

fn emit_abort_exit_block(cg: &mut Codegen, ret: &str) {
    cg.start_block("__abort.exit");
    if cg.arc_slot_count > 0 {
        crate::arc::release_slot_range(cg, 0, cg.arc_slot_count);
    }
    let tco_slots = std::mem::take(&mut cg.abort.tco_owned_slots);
    crate::arc::release_named_slots(cg, &tco_slots);
    cg.emit(zero_return(ret));
}

fn hoist_entry_lines(lines: &mut Vec<String>, extra: &[&str]) {
    if lines.first().is_some_and(|l| l == "entry:") {
        let tail = lines.split_off(1);
        lines.extend(extra.iter().map(|&s| s.to_owned()));
        lines.extend(tail);
    }
}

pub(super) fn zero_operand(ret: &str) -> &'static str {
    match ret {
        r if r.ends_with('*') => "null",
        "double" | "float" | "half" => "0.0",
        r if r.starts_with('{') => "zeroinitializer",
        _ => "0",
    }
}

pub(crate) fn zero_return(ret: &str) -> String {
    if ret == "void" {
        String::from("ret void")
    } else {
        format!("ret {ret} {}", zero_operand(ret))
    }
}
