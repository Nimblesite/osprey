//! LLVM IR emission for C struct-by-value `extern` calls ([FFI-STRUCT-VALUE]).
//!
//! Unpacks Osprey heap records into zero-initialized stack C structs before the
//! call, invokes the C symbol with its target ABI signature (`sret`, `byval`,
//! indirect copy, or coerced register pieces), and re-boxes returned C structs
//! into fresh ARC-owned Osprey heap records.

mod memory;

use super::classify::{
    plan_extern_abi, CoercedPart, ExternAbiPlan, ExternParamPlan, ExternRetPlan, ParamPassing,
    ReturnPassing,
};
use super::{CFieldLayout, CStructLayout};
use crate::builder::{Codegen, ImportAbi};
use crate::error::{CodegenError, Result};
use crate::llty::{LType, Value};
use crate::meta::MetaField;

/// Emit an `extern` call when any parameter or return crosses as a C struct by
/// value. Returns `Ok(None)` when `name` uses only scalar/pointer ABI (so the
/// existing fast path handles it unchanged).
pub(crate) fn emit_extern_call(
    cg: &mut Codegen,
    name: &str,
    args: &[Value],
) -> Result<Option<Value>> {
    if cg.import_abi != ImportAbi::Direct || !cg.extern_params.contains_key(name) {
        return Ok(None);
    }
    if let Some(value) = memory::emit(cg, name, args)? {
        return Ok(Some(value));
    }
    let Some(plan) = plan_extern_abi(&cg.prog, cg.c_abi, name)? else {
        return Ok(None);
    };
    if !plan.has_struct {
        return Ok(None);
    }
    emit_planned_call(cg, name, args, &plan).map(Some)
}

fn emit_planned_call(
    cg: &mut Codegen,
    name: &str,
    args: &[Value],
    plan: &ExternAbiPlan,
) -> Result<Value> {
    let mut decl_params = Vec::new();
    let mut call_args = Vec::new();
    let (decl_ret, sret_slot) =
        prepare_return(cg, name, &plan.ret, &mut decl_params, &mut call_args);
    for (param_plan, arg_val) in plan.params.iter().zip(args) {
        prepare_param(
            cg,
            name,
            param_plan,
            arg_val,
            &mut decl_params,
            &mut call_args,
        )?;
    }
    let sig = decl_params.join(", ");
    cg.add_extern(format!("declare {decl_ret} @{name}({sig})"));
    let call_reg = cg.emit_call_result(&decl_ret, name, &call_args.join(", "));
    finish_return(cg, name, &plan.ret, &call_reg, sret_slot.as_deref())
}

fn prepare_return(
    cg: &mut Codegen,
    name: &str,
    ret: &ExternRetPlan,
    decl_params: &mut Vec<String>,
    call_args: &mut Vec<String>,
) -> (String, Option<String>) {
    match ret {
        ExternRetPlan::Scalar => (cg.foreign_return(name), None),
        ExternRetPlan::Struct(_, ReturnPassing::Direct { llvm_ty, .. }) => (llvm_ty.clone(), None),
        ExternRetPlan::Struct(layout, ReturnPassing::SRet { align }) => {
            let raw = alloc_zeroed_slot(cg, layout.total_size, *align);
            let c_ptr = cast_slot_to(cg, &raw, layout.total_size, &layout.llvm_ty);
            let param_ty = format!("{}* sret({}) align {align}", layout.llvm_ty, layout.llvm_ty);
            call_args.push(format!("{param_ty} {c_ptr}"));
            decl_params.push(param_ty);
            (String::from("void"), Some(c_ptr))
        }
    }
}

fn prepare_param(
    cg: &mut Codegen,
    name: &str,
    plan: &ExternParamPlan,
    arg: &Value,
    decl_params: &mut Vec<String>,
    call_args: &mut Vec<String>,
) -> Result<()> {
    match plan {
        ExternParamPlan::Scalar => {
            let pty = cg.foreign_parameter(name, arg);
            call_args.push(format!("{pty} {}", arg.operand));
            decl_params.push(pty);
            Ok(())
        }
        ExternParamPlan::Struct(layout, passing) => {
            emit_struct_param(cg, layout, passing, arg, decl_params, call_args)
        }
    }
}

fn emit_struct_param(
    cg: &mut Codegen,
    layout: &CStructLayout,
    passing: &ParamPassing,
    arg: &Value,
    decl_params: &mut Vec<String>,
    call_args: &mut Vec<String>,
) -> Result<()> {
    let (slot_bytes, slot_align) = match passing {
        ParamPassing::Direct {
            slot_bytes,
            slot_align,
            ..
        } => (*slot_bytes, *slot_align),
        ParamPassing::IndirectCopy { slot_align } => (layout.total_size, *slot_align),
        ParamPassing::ByVal { align } => (layout.total_size, *align),
    };
    let raw = alloc_zeroed_slot(cg, slot_bytes, slot_align);
    let c_ptr = cast_slot_to(cg, &raw, slot_bytes, &layout.llvm_ty);
    pack_record_into_slot(cg, layout, &arg.operand, &c_ptr)?;
    match passing {
        ParamPassing::Direct { parts, .. } => {
            let base = cast_slot_to(cg, &raw, slot_bytes, "i8");
            for part in parts {
                emit_direct_param_part(cg, &base, part, decl_params, call_args);
            }
        }
        ParamPassing::IndirectCopy { .. } => {
            let pty = format!("{}*", layout.llvm_ty);
            call_args.push(format!("{pty} {c_ptr}"));
            decl_params.push(pty);
        }
        ParamPassing::ByVal { align } => {
            let pty = format!(
                "{}* byval({}) align {align}",
                layout.llvm_ty, layout.llvm_ty
            );
            call_args.push(format!("{pty} {c_ptr}"));
            decl_params.push(pty);
        }
    }
    Ok(())
}

fn emit_direct_param_part(
    cg: &mut Codegen,
    base_i8: &str,
    part: &CoercedPart,
    decl_params: &mut Vec<String>,
    call_args: &mut Vec<String>,
) {
    let loaded = if part.is_wasm_bool {
        let raw_b = cg.emit_reg(format!("load i8, i8* {base_i8}"));
        cg.emit_reg(format!("icmp ne i8 {raw_b}, 0"))
    } else {
        let addr = byte_offset_ptr(cg, base_i8, part.byte_offset, &part.llvm_ty);
        cg.emit_reg(format!("load {}, {}* {addr}", part.llvm_ty, part.llvm_ty))
    };
    let pty = format!("{} {}", part.llvm_ty, part.attr)
        .trim_end()
        .to_owned();
    call_args.push(format!("{pty} {loaded}"));
    decl_params.push(pty);
}

fn finish_return(
    cg: &mut Codegen,
    name: &str,
    ret: &ExternRetPlan,
    call_reg: &str,
    sret_ptr: Option<&str>,
) -> Result<Value> {
    match ret {
        ExternRetPlan::Scalar => {
            let ret_lty = cg.fn_ret_ltype(name).unwrap_or(LType::I64);
            let v = Value::new(call_reg.to_owned(), ret_lty).with_owner(cg.fn_ret_owner(name));
            if crate::arc::returns_rodata(cg, name) {
                cg.mark_rodata(&v.operand);
            }
            crate::arc::own(cg, &v);
            Ok(v)
        }
        ExternRetPlan::Struct(layout, ReturnPassing::SRet { .. }) => {
            let ptr = sret_ptr.ok_or_else(|| CodegenError::invalid("missing sret slot"))?;
            rebox_slot_to_record(cg, layout, ptr)
        }
        ExternRetPlan::Struct(
            layout,
            ReturnPassing::Direct {
                llvm_ty,
                parts,
                slot_bytes,
                slot_align,
            },
        ) => {
            let raw = alloc_zeroed_slot(cg, *slot_bytes, *slot_align);
            let base = cast_slot_to(cg, &raw, *slot_bytes, "i8");
            store_direct_return(cg, &base, llvm_ty, parts, call_reg);
            let c_ptr = cast_slot_to(cg, &raw, *slot_bytes, &layout.llvm_ty);
            rebox_slot_to_record(cg, layout, &c_ptr)
        }
    }
}

fn store_direct_return(
    cg: &mut Codegen,
    base_i8: &str,
    ret_llvm_ty: &str,
    parts: &[CoercedPart],
    call_reg: &str,
) {
    if let [only] = parts {
        if only.is_wasm_bool {
            let byte = cg.emit_reg(format!("zext i1 {call_reg} to i8"));
            cg.emit(format!("store i8 {byte}, i8* {base_i8}"));
        } else {
            let dst = byte_offset_ptr(cg, base_i8, only.byte_offset, &only.llvm_ty);
            cg.emit(format!(
                "store {} {call_reg}, {}* {dst}",
                only.llvm_ty, only.llvm_ty
            ));
        }
        return;
    }
    for (idx, part) in parts.iter().enumerate() {
        let piece = cg.emit_reg(format!("extractvalue {ret_llvm_ty} {call_reg}, {idx}"));
        let dst = byte_offset_ptr(cg, base_i8, part.byte_offset, &part.llvm_ty);
        cg.emit(format!(
            "store {} {piece}, {}* {dst}",
            part.llvm_ty, part.llvm_ty
        ));
    }
}

/// Unpack Osprey heap record `osp_handle` (`i8*` → `{ i64, f0, ... }*`) into
/// stack C struct `c_ptr` (`{ c_f0, ... }*`).
pub(crate) fn pack_record_into_slot(
    cg: &mut Codegen,
    layout: &CStructLayout,
    osp_handle: &str,
    c_ptr: &str,
) -> Result<()> {
    let osp_ty = cg
        .ctor_struct_ty(&layout.name)
        .ok_or_else(|| CodegenError::unknown(&layout.name))?;
    let osp_ptr = cg.emit_reg(format!("bitcast i8* {osp_handle} to {osp_ty}*"));
    for (i, field) in layout.fields.iter().enumerate() {
        let dst = cg.emit_reg(format!(
            "getelementptr {}, {}* {c_ptr}, i32 0, i32 {i}",
            layout.llvm_ty, layout.llvm_ty
        ));
        let src_gep = cg.emit_reg(format!(
            "getelementptr {osp_ty}, {osp_ty}* {osp_ptr}, i32 0, i32 {}",
            i + 1
        ));
        pack_one_field(cg, &field.kind, &src_gep, &dst)?;
    }
    Ok(())
}

fn pack_one_field(cg: &mut Codegen, kind: &CFieldLayout, src_gep: &str, dst: &str) -> Result<()> {
    match kind {
        CFieldLayout::Numeric(num) => {
            let ty = num.llvm();
            let val = cg.emit_reg(format!("load {ty}, {ty}* {src_gep}"));
            cg.emit(format!("store {ty} {val}, {ty}* {dst}"));
        }
        CFieldLayout::Bool => {
            let val = cg.emit_reg(format!("load i1, i1* {src_gep}"));
            let byte = cg.emit_reg(format!("zext i1 {val} to i8"));
            cg.emit(format!("store i8 {byte}, i8* {dst}"));
        }
        CFieldLayout::Ptr => {
            let val = cg.emit_reg(format!("load i8*, i8** {src_gep}"));
            cg.emit(format!("store i8* {val}, i8** {dst}"));
        }
        CFieldLayout::Record(sub) => {
            let handle = cg.emit_reg(format!("load i8*, i8** {src_gep}"));
            pack_record_into_slot(cg, sub, &handle, dst)?;
        }
    }
    Ok(())
}

/// Re-box stack C struct `c_ptr` into a fresh ARC-owned Osprey heap record.
pub(crate) fn rebox_slot_to_record(
    cg: &mut Codegen,
    layout: &CStructLayout,
    c_ptr: &str,
) -> Result<Value> {
    let mut values = Vec::with_capacity(layout.fields.len());
    for (i, field) in layout.fields.iter().enumerate() {
        let src = cg.emit_reg(format!(
            "getelementptr {}, {}* {c_ptr}, i32 0, i32 {i}",
            layout.llvm_ty, layout.llvm_ty
        ));
        values.push(rebox_one_field(cg, &field.kind, &src)?);
    }
    crate::aggregate::materialize_values(cg, &layout.name, &values)
}

fn rebox_one_field(cg: &mut Codegen, kind: &CFieldLayout, src: &str) -> Result<(Value, MetaField)> {
    match kind {
        CFieldLayout::Numeric(num) => {
            let ty = num.llvm();
            let lty = LType::Num(*num);
            let val = cg.emit_reg(format!("load {ty}, {ty}* {src}"));
            Ok((Value::new(val, lty), MetaField::of_lty(lty)))
        }
        CFieldLayout::Bool => {
            let raw = cg.emit_reg(format!("load i8, i8* {src}"));
            let val = cg.emit_reg(format!("icmp ne i8 {raw}, 0"));
            Ok((Value::new(val, LType::I1), MetaField::Byte))
        }
        CFieldLayout::Ptr => {
            let val = cg.emit_reg(format!("load i8*, i8** {src}"));
            Ok((Value::new(val, LType::Ptr), MetaField::PtrOpaque))
        }
        CFieldLayout::Record(sub) => {
            let rec = rebox_slot_to_record(cg, sub, src)?;
            Ok((rec, MetaField::PtrManaged))
        }
    }
}

fn alloc_zeroed_slot(cg: &mut Codegen, bytes: u64, align: u64) -> String {
    let slot = cg.emit_reg(format!("alloca [{bytes} x i8], align {align}"));
    cg.emit(format!(
        "store [{bytes} x i8] zeroinitializer, [{bytes} x i8]* {slot}, align {align}"
    ));
    slot
}

fn cast_slot_to(cg: &mut Codegen, slot: &str, bytes: u64, target_ty: &str) -> String {
    cg.emit_reg(format!("bitcast [{bytes} x i8]* {slot} to {target_ty}*"))
}

fn byte_offset_ptr(cg: &mut Codegen, base_i8: &str, offset: u64, target_ty: &str) -> String {
    let ptr = if offset == 0 {
        base_i8.to_owned()
    } else {
        cg.emit_reg(format!("getelementptr i8, i8* {base_i8}, i64 {offset}"))
    };
    if target_ty == "i8" {
        ptr
    } else {
        cg.emit_reg(format!("bitcast i8* {ptr} to {target_ty}*"))
    }
}
