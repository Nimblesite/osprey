//! Target C ABI classification for struct-by-value parameters and returns
//! ([FFI-STRUCT-VALUE]). Verified against Clang for Apple ARM64, Linux ARM64
//! AAPCS64, Linux x86-64 System V, Windows x64, and wasm32.

use super::{align_up, CAbi, CLeaf, CLeafKind, CStructLayout};
use crate::error::{CodegenError, Result};
use osprey_types::numeric::Numeric;
use osprey_types::{ProgramTypes, Type};

/// One coerced register piece of a direct struct argument or return.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CoercedPart {
    pub(crate) llvm_ty: String,
    pub(crate) byte_offset: u64,
    pub(crate) attr: &'static str,
    pub(crate) is_wasm_bool: bool,
}

/// How one C struct parameter crosses the target C ABI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ParamPassing {
    Direct {
        parts: Vec<CoercedPart>,
        slot_bytes: u64,
        slot_align: u64,
    },
    IndirectCopy {
        slot_align: u64,
    },
    ByVal {
        align: u64,
    },
}

/// How one C struct return crosses the target C ABI.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ReturnPassing {
    Direct {
        llvm_ty: String,
        parts: Vec<CoercedPart>,
        slot_bytes: u64,
        slot_align: u64,
    },
    SRet {
        align: u64,
    },
}

#[derive(Clone, Debug)]
pub(crate) enum ExternParamPlan {
    Scalar,
    Struct(CStructLayout, ParamPassing),
}

#[derive(Clone, Debug)]
pub(crate) enum ExternRetPlan {
    Scalar,
    Struct(CStructLayout, ReturnPassing),
}

#[derive(Clone, Debug)]
pub(crate) struct ExternAbiPlan {
    pub(crate) ret: ExternRetPlan,
    pub(crate) params: Vec<ExternParamPlan>,
    pub(crate) has_struct: bool,
}

/// Build the target C ABI plan for `extern` function `name`.
pub(crate) fn plan_extern_abi(
    prog: &ProgramTypes,
    abi: CAbi,
    name: &str,
) -> Result<Option<ExternAbiPlan>> {
    let Some((param_tys, ret_ty)) = prog.functions.get(name) else {
        return Ok(None);
    };
    let ptr_bytes = abi.pointer_bytes();
    let (ret, has_sret) = match resolve_struct(prog, ret_ty, ptr_bytes, name)? {
        Some(layout) => {
            let passing = classify_return(abi, &layout);
            let sret = matches!(passing, ReturnPassing::SRet { .. });
            (ExternRetPlan::Struct(layout, passing), sret)
        }
        None => (ExternRetPlan::Scalar, false),
    };
    let mut gp: usize = if has_sret { 5 } else { 6 };
    let mut sse: usize = 8;
    let mut params = Vec::with_capacity(param_tys.len());
    let mut has_struct = matches!(ret, ExternRetPlan::Struct(..));
    for ty in param_tys {
        if let Some(layout) = resolve_struct(prog, ty, ptr_bytes, name)? {
            has_struct = true;
            let passing = classify_param(abi, &layout, &mut gp, &mut sse);
            params.push(ExternParamPlan::Struct(layout, passing));
        } else {
            consume_scalar_regs(ty, &mut gp, &mut sse);
            params.push(ExternParamPlan::Scalar);
        }
    }
    Ok(Some(ExternAbiPlan {
        ret,
        params,
        has_struct,
    }))
}

fn resolve_struct(
    prog: &ProgramTypes,
    ty: &Type,
    ptr_bytes: u64,
    extern_name: &str,
) -> Result<Option<CStructLayout>> {
    match ty {
        Type::Record { .. } => Err(CodegenError::invalid(format!(
            "extern `{extern_name}` cannot pass or return anonymous record `{ty}` by value"
        ))),
        Type::Con { name, args } => {
            if prog.unions.contains_key(name) && name != osprey_types::names::RESULT {
                return Err(CodegenError::invalid(format!(
                    "extern `{extern_name}` cannot pass or return union `{ty}` by value"
                )));
            }
            if !args.is_empty() && prog.ctors.get(name).is_some_and(|c| c.owner_is_record) {
                return Err(CodegenError::invalid(format!(
                    "extern `{extern_name}` cannot pass or return generic record `{ty}` by value"
                )));
            }
            CStructLayout::of(prog, name, ptr_bytes)
        }
        _ => Ok(None),
    }
}

fn consume_scalar_regs(ty: &Type, gp: &mut usize, sse: &mut usize) {
    if matches!(
        Numeric::of_type(ty),
        Some(Numeric::FLOAT32 | Numeric::FLOAT)
    ) {
        *sse = sse.saturating_sub(1);
    } else {
        *gp = gp.saturating_sub(1);
    }
}

fn classify_return(abi: CAbi, layout: &CStructLayout) -> ReturnPassing {
    match abi {
        CAbi::AppleArm64 | CAbi::LinuxArm64 => classify_arm64_return(layout),
        CAbi::WindowsX64 => classify_win64_return(layout),
        CAbi::SysVX86_64 => classify_sysv_return(layout),
        CAbi::Wasm32 => classify_wasm_return(layout),
    }
}

fn classify_param(
    abi: CAbi,
    layout: &CStructLayout,
    gp: &mut usize,
    sse: &mut usize,
) -> ParamPassing {
    match abi {
        CAbi::AppleArm64 => classify_arm64_param(layout, ""),
        CAbi::LinuxArm64 => classify_arm64_param(layout, "alignstack(8) "),
        CAbi::WindowsX64 => classify_win64_param(layout),
        CAbi::SysVX86_64 => classify_sysv_param(layout, gp, sse),
        CAbi::Wasm32 => classify_wasm_param(layout),
    }
}

/// Homogeneous Floating-point Aggregate (AAPCS64): 1..=4 leaves all of the same
/// IEEE-754 single or double type.
fn arm64_hfa(layout: &CStructLayout) -> Option<(&'static str, u64, u64)> {
    let n = u64::try_from(layout.leaves.len()).ok()?;
    if !(1..=4).contains(&n) {
        return None;
    }
    let first = layout.leaves.first()?.kind;
    if !matches!(first, CLeafKind::Float32 | CLeafKind::Float64) {
        return None;
    }
    if layout.leaves.iter().all(|leaf| leaf.kind == first) {
        let (ty, elem_bytes) = if first == CLeafKind::Float32 {
            ("float", 4)
        } else {
            ("double", 8)
        };
        Some((ty, n, elem_bytes))
    } else {
        None
    }
}

fn classify_arm64_param(layout: &CStructLayout, hfa_attr: &'static str) -> ParamPassing {
    if let Some((ty, n, elem_bytes)) = arm64_hfa(layout) {
        let array_ty = format!("[{n} x {ty}]");
        return ParamPassing::Direct {
            parts: vec![part(array_ty, 0, hfa_attr)],
            slot_bytes: layout.total_size.max(elem_bytes * n),
            slot_align: layout.align.max(elem_bytes),
        };
    }
    if layout.total_size <= 8 {
        return ParamPassing::Direct {
            parts: vec![part(String::from("i64"), 0, "")],
            slot_bytes: 8,
            slot_align: layout.align.max(8),
        };
    }
    if layout.total_size <= 16 {
        return ParamPassing::Direct {
            parts: vec![part(String::from("[2 x i64]"), 0, "")],
            slot_bytes: 16,
            slot_align: layout.align.max(8),
        };
    }
    ParamPassing::IndirectCopy {
        slot_align: layout.align,
    }
}

fn classify_arm64_return(layout: &CStructLayout) -> ReturnPassing {
    if let Some((ty, n, elem_bytes)) = arm64_hfa(layout) {
        let array_ty = format!("[{n} x {ty}]");
        return ReturnPassing::Direct {
            llvm_ty: array_ty.clone(),
            parts: vec![part(array_ty, 0, "")],
            slot_bytes: layout.total_size.max(elem_bytes * n),
            slot_align: layout.align.max(elem_bytes),
        };
    }
    if layout.total_size <= 8 {
        let int_ty = format!("i{}", layout.total_size * 8);
        return ReturnPassing::Direct {
            llvm_ty: int_ty.clone(),
            parts: vec![part(int_ty, 0, "")],
            slot_bytes: 8,
            slot_align: layout.align.max(8),
        };
    }
    if layout.total_size <= 16 {
        return ReturnPassing::Direct {
            llvm_ty: String::from("[2 x i64]"),
            parts: vec![part(String::from("[2 x i64]"), 0, "")],
            slot_bytes: 16,
            slot_align: layout.align.max(8),
        };
    }
    ReturnPassing::SRet {
        align: layout.align,
    }
}

fn classify_win64_param(layout: &CStructLayout) -> ParamPassing {
    if matches!(layout.total_size, 1 | 2 | 4 | 8) {
        let int_ty = format!("i{}", layout.total_size * 8);
        return ParamPassing::Direct {
            parts: vec![part(int_ty, 0, "")],
            slot_bytes: layout.total_size,
            slot_align: layout.align.max(layout.total_size),
        };
    }
    ParamPassing::IndirectCopy {
        slot_align: layout.align,
    }
}

fn classify_win64_return(layout: &CStructLayout) -> ReturnPassing {
    if matches!(layout.total_size, 1 | 2 | 4 | 8) {
        let int_ty = format!("i{}", layout.total_size * 8);
        return ReturnPassing::Direct {
            llvm_ty: int_ty.clone(),
            parts: vec![part(int_ty, 0, "")],
            slot_bytes: layout.total_size,
            slot_align: layout.align.max(layout.total_size),
        };
    }
    ReturnPassing::SRet {
        align: layout.align,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum EightbyteClass {
    Int,
    Sse,
}

fn classify_sysv_eightbytes(layout: &CStructLayout) -> Vec<(CoercedPart, EightbyteClass)> {
    let count: usize = if layout.total_size > 8 { 2 } else { 1 };
    let mut out = Vec::with_capacity(count);
    for idx in 0..count {
        let lo = u64::try_from(idx).unwrap_or(0) * 8;
        let hi = (lo + 8).min(layout.total_size);
        let covering: Vec<&CLeaf> = layout
            .leaves
            .iter()
            .filter(|leaf| leaf.offset < hi && leaf.offset + leaf.size > lo)
            .collect();
        let (llvm_ty, class) = sysv_eightbyte_type(&covering, lo, hi);
        out.push((part(llvm_ty, lo, ""), class));
    }
    out
}

fn sysv_eightbyte_type(covering: &[&CLeaf], lo: u64, hi: u64) -> (String, EightbyteClass) {
    let all_sse = !covering.is_empty()
        && covering
            .iter()
            .all(|leaf| matches!(leaf.kind, CLeafKind::Float32 | CLeafKind::Float64));
    if all_sse {
        if covering.iter().any(|leaf| leaf.kind == CLeafKind::Float64) {
            return (String::from("double"), EightbyteClass::Sse);
        }
        if covering.len() >= 2 {
            return (String::from("<2 x float>"), EightbyteClass::Sse);
        }
        return (String::from("float"), EightbyteClass::Sse);
    }
    let active_end = covering
        .iter()
        .map(|leaf| (leaf.offset + leaf.size).min(hi))
        .max()
        .unwrap_or(hi);
    let width = active_end.saturating_sub(lo).max(1);
    (format!("i{}", width * 8), EightbyteClass::Int)
}

fn classify_sysv_param(layout: &CStructLayout, gp: &mut usize, sse: &mut usize) -> ParamPassing {
    if layout.total_size > 16 {
        return ParamPassing::ByVal {
            align: layout.align.max(8),
        };
    }
    let ebs = classify_sysv_eightbytes(layout);
    let need_gp = ebs
        .iter()
        .filter(|(_, c)| *c == EightbyteClass::Int)
        .count();
    let need_sse = ebs
        .iter()
        .filter(|(_, c)| *c == EightbyteClass::Sse)
        .count();
    if *gp < need_gp || *sse < need_sse {
        return ParamPassing::ByVal {
            align: layout.align.max(8),
        };
    }
    *gp -= need_gp;
    *sse -= need_sse;
    let slot_bytes = align_up(
        layout
            .total_size
            .max(u64::try_from(ebs.len()).unwrap_or(2) * 8),
        8,
    )
    .unwrap_or(16);
    ParamPassing::Direct {
        parts: ebs.into_iter().map(|(p, _)| p).collect(),
        slot_bytes,
        slot_align: layout.align.max(8),
    }
}

fn classify_sysv_return(layout: &CStructLayout) -> ReturnPassing {
    if layout.total_size > 16 {
        return ReturnPassing::SRet {
            align: layout.align,
        };
    }
    let parts: Vec<CoercedPart> = classify_sysv_eightbytes(layout)
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    let llvm_ty = match parts.as_slice() {
        [only] => only.llvm_ty.clone(),
        [first, second] => format!("{{ {}, {} }}", first.llvm_ty, second.llvm_ty),
        _ => layout.llvm_ty.clone(),
    };
    let slot_bytes = align_up(
        layout
            .total_size
            .max(u64::try_from(parts.len()).unwrap_or(2) * 8),
        8,
    )
    .unwrap_or(16);
    ReturnPassing::Direct {
        llvm_ty,
        parts,
        slot_bytes,
        slot_align: layout.align.max(8),
    }
}

fn classify_wasm_param(layout: &CStructLayout) -> ParamPassing {
    if let [only] = layout.leaves.as_slice() {
        let is_bool = only.kind == CLeafKind::Bool;
        let llvm_ty = if is_bool { "i1" } else { only.llvm_ty };
        return ParamPassing::Direct {
            parts: vec![CoercedPart {
                llvm_ty: llvm_ty.to_owned(),
                byte_offset: 0,
                attr: "",
                is_wasm_bool: is_bool,
            }],
            slot_bytes: layout.total_size,
            slot_align: layout.align,
        };
    }
    ParamPassing::ByVal {
        align: layout.align,
    }
}

fn classify_wasm_return(layout: &CStructLayout) -> ReturnPassing {
    if let [only] = layout.leaves.as_slice() {
        let is_bool = only.kind == CLeafKind::Bool;
        let llvm_ty = if is_bool { "i1" } else { only.llvm_ty };
        return ReturnPassing::Direct {
            llvm_ty: llvm_ty.to_owned(),
            parts: vec![CoercedPart {
                llvm_ty: llvm_ty.to_owned(),
                byte_offset: 0,
                attr: "",
                is_wasm_bool: is_bool,
            }],
            slot_bytes: layout.total_size,
            slot_align: layout.align,
        };
    }
    ReturnPassing::SRet {
        align: layout.align,
    }
}

fn part(llvm_ty: String, byte_offset: u64, attr: &'static str) -> CoercedPart {
    CoercedPart {
        llvm_ty,
        byte_offset,
        attr,
        is_wasm_bool: false,
    }
}
