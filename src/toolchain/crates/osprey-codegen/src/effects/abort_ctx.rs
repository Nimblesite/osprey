//! Evidence-passing abort context (`OspAbortCtx`) for zero-coroutine `try` and
//! user `control abort -> never` handlers [ERR-MODEL-SEVEN] [MULTI-COST-ABORT].
//!
//! Field order matches `src/toolchain/compiler/runtime/abort_ctx.h` byte for byte.

use crate::builder::Codegen;
use crate::error::{CodegenError, Result};
use crate::llty::Value;

pub(crate) const ABORT_CTX_TY: &str = "{ i64, i64, i64, i64, i64, void (i8*)*, i8* }";
pub(crate) const ABORT_HANDLER_TY: &str = "{ i8*, i32, i32, i64, i64 }";
const LOOKUP_FN: &str = "__osprey_abort_lookup";
const WASM_GLOBAL: &str = "@__osprey_abort_ctx";

#[derive(Clone)]
pub(crate) struct AbortRegion {
    pub(crate) unwind_label: String,
}

pub(super) const MOD_WASM_CTX: u8 = 1 << 0;
pub(super) const MOD_LOOKUP_FN: u8 = 1 << 1;
pub(super) const MOD_ARITH_DIE: u8 = 1 << 2;
pub(super) const MOD_FAULT_TAG: u8 = 1 << 3;
pub(super) const MOD_ARITH_TRACE: u8 = 1 << 4;

#[derive(Default)]
pub(crate) struct AbortModuleState {
    emitted: u8,
    pub(crate) cold_prof_id: Option<usize>,
    pub(crate) arith_trace_file: Option<String>,
    pub(crate) trace_pos: Option<osprey_ast::Position>,
}

impl AbortModuleState {
    pub(crate) fn with_arith_trace(arith_trace_file: Option<String>) -> Self {
        Self {
            arith_trace_file,
            ..Self::default()
        }
    }

    pub(super) fn take_once(&mut self, bit: u8) -> bool {
        if self.emitted & bit != 0 {
            return false;
        }
        self.emitted |= bit;
        true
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
    pub(crate) regions: Vec<AbortRegion>,
    pub(crate) tco_owned_slots: Vec<String>,
    pub(crate) arith_exit_edges: Vec<(String, String)>,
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
        self.abi = abi;
        self.ret_ty = ret_ty;
        self.source = match abi {
            super::arith_tag::FnAbortAbi::CtxParam => AbortCtxSource::Param,
            super::arith_tag::FnAbortAbi::None
            | super::arith_tag::FnAbortAbi::ArithTag
            | super::arith_tag::FnAbortAbi::WasmGlobal => AbortCtxSource::None,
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
    if !cg.only_entry_is_external()
        && matches!(
            super::arith_tag::user_fn_abort_abi(cg, name),
            super::arith_tag::FnAbortAbi::ArithTag | super::arith_tag::FnAbortAbi::CtxParam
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
    let low = cg.emit_reg(format!("icmp ult i64 {cur}, 3"));
    let id = cg.emit_reg(format!("select i1 {low}, i64 3, i64 {cur}"));
    let next = cg.emit_reg(format!("add i64 {id}, 1"));
    cg.emit(format!("store i64 {next}, i64* {next_p}"));
    id
}

pub(crate) fn check_after_call(cg: &mut Codegen) {
    let raw = ctx_ptr(cg);
    let tgt_p = cg.emit_reg(format!("bitcast i8* {raw} to i64*"));
    let tgt = cg.emit_reg(format!("load i64, i64* {tgt_p}"));
    let aborted = cg.emit_reg(format!("icmp ne i64 {tgt}, 0"));
    let cont = cg.fresh_label();
    let prof = cg.cold_branch_suffix();
    if cg.abort.abi == super::arith_tag::FnAbortAbi::ArithTag && cg.abort.regions.is_empty() {
        let bridge = cg.fresh_label();
        cg.emit(format!(
            "br i1 {aborted}, label %{bridge}, label %{cont}{prof}"
        ));
        cg.start_block(&bridge);
        let ctx_p = cg.emit_reg(format!("bitcast i8* {raw} to {ABORT_CTX_TY}*"));
        super::abort_try::branch_to_outer_abort(cg, &ctx_p);
    } else {
        let exit = abort_exit_label(cg);
        cg.emit(format!(
            "br i1 {aborted}, label %{exit}, label %{cont}{prof}"
        ));
    }
    cg.start_block(&cont);
}

pub(crate) fn call_arith_fault(cg: &mut Codegen, operation: &str) -> Result<()> {
    if cg.abort.abi == super::arith_tag::FnAbortAbi::ArithTag && cg.abort.regions.is_empty() {
        let tag = super::arith_tag::arith_tag_code(operation)?;
        let pred = cg.cur_block().to_owned();
        cg.abort.arith_exit_edges.push((pred, tag.to_string()));
        cg.abort.used_abort_exit = true;
        cg.emit("br label %__abort.exit");
        return Ok(());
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

fn arith_kind_tag(operation: &str) -> Result<i64> {
    match operation {
        "overflow" => Ok(0),
        "divideByZero" => Ok(1),
        "remainderByZero" => Ok(2),
        _ => Err(CodegenError::invalid("unknown arithmetic fault")),
    }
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
    let tgt_p = field_ptr(cg, &ctx_p, 0);
    let op_p = field_ptr(cg, &ctx_p, 3);
    cg.emit(format!("store i64 {arith_tgt}, i64* {tgt_p}"));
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

pub(crate) fn ensure_lookup_fn(cg: &mut Codegen) {
    if !cg.abort_mod.take_once(MOD_LOOKUP_FN) {
        return;
    }
    cg.add_global(format!(
        "define internal i64 @{LOOKUP_FN}(i8* %ctx_raw, i32 %op_id, i64 %inst) #0 {{\n\
entry:\n\
  %ctx = bitcast i8* %ctx_raw to {ABORT_CTX_TY}*\n\
  %hp = getelementptr {ABORT_CTX_TY}, {ABORT_CTX_TY}* %ctx, i32 0, i32 6\n\
  %head = load i8*, i8** %hp\n\
  br label %loop\n\
loop:\n\
  %cur = phi i8* [ %head, %entry ], [ %prev, %next ]\n\
  %skip = phi i64 [ 0, %entry ], [ %skip_next, %next ]\n\
  %is_null = icmp eq i8* %cur, null\n\
  br i1 %is_null, label %miss, label %check\n\
check:\n\
  %node = bitcast i8* %cur to {ABORT_HANDLER_TY}*\n\
  %prev_p = getelementptr {ABORT_HANDLER_TY}, {ABORT_HANDLER_TY}* %node, i32 0, i32 0\n\
  %prev = load i8*, i8** %prev_p\n\
  %op_p = getelementptr {ABORT_HANDLER_TY}, {ABORT_HANDLER_TY}* %node, i32 0, i32 1\n\
  %nop = load i32, i32* %op_p\n\
  %inst_p = getelementptr {ABORT_HANDLER_TY}, {ABORT_HANDLER_TY}* %node, i32 0, i32 3\n\
  %ninst = load i64, i64* %inst_p\n\
  %m_op = icmp eq i32 %nop, %op_id\n\
  %m_inst = icmp eq i64 %ninst, %inst\n\
  %matched = and i1 %m_op, %m_inst\n\
  br i1 %matched, label %on_match, label %no_match\n\
on_match:\n\
  %act_p = getelementptr {ABORT_HANDLER_TY}, {ABORT_HANDLER_TY}* %node, i32 0, i32 4\n\
  %act = load i64, i64* %act_p\n\
  %is_mask = icmp eq i64 %act, 0\n\
  br i1 %is_mask, label %bump_skip, label %check_skip\n\
bump_skip:\n\
  %skip_inc = add i64 %skip, 1\n\
  br label %next\n\
check_skip:\n\
  %has_skip = icmp sgt i64 %skip, 0\n\
  br i1 %has_skip, label %dec_skip, label %found\n\
dec_skip:\n\
  %skip_dec = sub i64 %skip, 1\n\
  br label %next\n\
no_match:\n\
  br label %next\n\
next:\n\
  %skip_next = phi i64 [ %skip_inc, %bump_skip ], [ %skip_dec, %dec_skip ], [ %skip, %no_match ]\n\
  br label %loop\n\
found:\n\
  %arm_p = getelementptr {ABORT_HANDLER_TY}, {ABORT_HANDLER_TY}* %node, i32 0, i32 2\n\
  %arm32 = load i32, i32* %arm_p\n\
  %arm64 = sext i32 %arm32 to i64\n\
  %tgt_p = getelementptr {ABORT_CTX_TY}, {ABORT_CTX_TY}* %ctx, i32 0, i32 0\n\
  store i64 %act, i64* %tgt_p\n\
  %cop_p = getelementptr {ABORT_CTX_TY}, {ABORT_CTX_TY}* %ctx, i32 0, i32 3\n\
  store i64 %arm64, i64* %cop_p\n\
  ret i64 %act\n\
miss:\n\
  ret i64 0\n\
}}"
    ));
}

pub(crate) fn raise_user_abort(
    cg: &mut Codegen,
    op_id: u32,
    instance: &str,
    lookup_key: &str,
    operation: &str,
    args: &[Value],
) -> Value {
    ensure_lookup_fn(cg);
    let raw_ctx = ctx_ptr(cg);
    let act = cg.emit_reg(format!(
        "call i64 @{LOOKUP_FN}(i8* {raw_ctx}, i32 {op_id}, i64 {instance})"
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
    let sty = format!(
        "{{ {} }}",
        args.iter()
            .map(Value::llvm_ty)
            .collect::<Vec<_>>()
            .join(", ")
    );
    let mf: Vec<_> = args
        .iter()
        .map(|v| crate::meta::MetaField::of_slot_ty(&v.llvm_ty()))
        .collect();
    let meta = cg.struct_meta(&mf);
    let blk = cg.malloc_struct(&sty, meta);
    for (i, arg) in args.iter().enumerate() {
        let _ = crate::arc::move_to_abort(cg, arg);
        let ty = arg.llvm_ty();
        let slot = cg.emit_reg(format!("getelementptr {sty}, {sty}* {blk}, i32 0, i32 {i}"));
        cg.emit(format!("store {ty} {}, {ty}* {slot}", arg.operand));
    }
    let raw = cg.emit_reg(format!("bitcast {sty}* {blk} to i8*"));
    let word = cg.emit_reg(format!("ptrtoint i8* {raw} to i64"));
    let drop_fn = crate::arc::drop_fn_symbol(cg).unwrap_or("null").to_owned();
    (word, drop_fn)
}

pub(crate) fn finish_function_abort(
    cg: &mut Codegen,
    ret: &str,
    c_boundary: bool,
) -> (Vec<String>, bool, String) {
    let is_arith_tag =
        cg.abort.abi == super::arith_tag::FnAbortAbi::ArithTag && !c_boundary && !is_wasm(cg);
    if cg.abort.used_abort_exit {
        if is_arith_tag {
            super::arith_tag::emit_arith_tag_exit_block(cg, ret);
        } else {
            emit_abort_exit_block(cg, ret);
        }
    }
    let mut lines = cg.take_cur_lines();
    if !is_wasm(cg) {
        match cg.abort.source {
            AbortCtxSource::EnvSlot => hoist_entry_lines(
                &mut lines,
                &[
                    "  %__ctx.envp = bitcast i8* %__env to i8**".to_owned(),
                    "  %__ctx = load i8*, i8** %__ctx.envp".to_owned(),
                ],
            ),
            AbortCtxSource::LocalAlloca => {
                let init = if is_arith_tag {
                    "{ i64 0, i64 3, i64 2, i64 0, i64 0, void (i8*)* null, i8* null }"
                } else {
                    "zeroinitializer"
                };
                hoist_entry_lines(
                    &mut lines,
                    &[
                        format!("  %__ctx.mem = alloca {ABORT_CTX_TY}"),
                        format!("  store {ABORT_CTX_TY} {init}, {ABORT_CTX_TY}* %__ctx.mem"),
                        format!("  %__ctx = bitcast {ABORT_CTX_TY}* %__ctx.mem to i8*"),
                    ],
                );
            }
            AbortCtxSource::None | AbortCtxSource::Param => {}
        }
    }
    let prepend = cg.abort.source == AbortCtxSource::Param && !c_boundary && !is_wasm(cg);
    let actual_ret = if is_arith_tag {
        super::arith_tag::wrapped_ret_ty(ret)
    } else {
        ret.to_owned()
    };
    (lines, prepend, actual_ret)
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

fn hoist_entry_lines(lines: &mut Vec<String>, extra: &[String]) {
    if lines.first().is_some_and(|l| l == "entry:") {
        let tail = lines.split_off(1);
        lines.extend(extra.iter().cloned());
        lines.extend(tail);
    }
}

pub(super) fn zero_operand(ret: &str) -> &'static str {
    if ret.ends_with('*') {
        "null"
    } else if matches!(ret, "double" | "float" | "half") {
        "0.0"
    } else if ret.starts_with('{') {
        "zeroinitializer"
    } else {
        "0"
    }
}

pub(crate) fn zero_return(ret: &str) -> String {
    if ret == "void" {
        return String::from("ret void");
    }
    format!("ret {ret} {}", zero_operand(ret))
}
