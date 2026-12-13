//! Emitted LLVM IR lookup helper for `OspAbortCtx` user-abort handler chains
//! [ERR-MODEL-SEVEN].

use crate::builder::Codegen;

use super::abort_ctx::{wasm_target_address, ABORT_CTX_TY, ABORT_HANDLER_TY, MOD_LOOKUP_FN};

pub(super) const LOOKUP_FN: &str = "__osprey_abort_lookup";

pub(crate) fn ensure_lookup_fn(cg: &mut Codegen) {
    if !cg.abort_mod.take_once(MOD_LOOKUP_FN) {
        return;
    }
    let (field_pointer, target_address) = match wasm_target_address(cg) {
        Some(address) => (String::new(), address),
        None => (
            format!(
                "  %tgt_p = getelementptr {ABORT_CTX_TY}, {ABORT_CTX_TY}* %ctx, i32 0, i32 0\n"
            ),
            "i64* %tgt_p",
        ),
    };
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
{field_pointer}  store i64 %act, {target_address}\n\
  %cop_p = getelementptr {ABORT_CTX_TY}, {ABORT_CTX_TY}* %ctx, i32 0, i32 3\n\
  store i64 %arm64, i64* %cop_p\n\
  ret i64 %act\n\
miss:\n\
  ret i64 0\n\
}}"
    ));
}
