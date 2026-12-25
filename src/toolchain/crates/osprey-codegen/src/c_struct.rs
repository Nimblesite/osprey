//! C struct-by-value layout and platform ABI lowering ([FFI-STRUCT-VALUE]).
//!
//! Osprey records live on the managed heap behind an `i8*` pointing at a
//! leading `i64` tag word (`[16B ARC hdr][8B tag][fields…]`). C structs passed
//! or returned by value have no tag, no ARC header, natural C alignment, and
//! target-specific register/stack conventions (Apple ARM64, Linux ARM64
//! AAPCS64, x86-64 System V, Windows x64, wasm32). This module bridges the two
//! at `extern` call boundaries and never lets a non-FFI record degrade to `i8*`.

mod classify;
mod emit;
#[cfg(test)]
mod lean_cases;
#[cfg(test)]
mod tests;

pub(crate) use emit::emit_extern_call;

use crate::builder::TargetLayout;
use crate::error::{CodegenError, Result};
use osprey_types::numeric::ffi::FfiFieldKind;
use osprey_types::numeric::Numeric;
use osprey_types::ProgramTypes;

/// Target C calling convention for `extern` boundaries ([FFI-NUMERIC-WIDTH],
/// [FFI-STRUCT-VALUE]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "each host OS/arch constructs its own variant; tests exercise all five ABIs"
    )
)]
pub(crate) enum CAbi {
    /// macOS / iOS ARM64 (Apple Darwin AAPCS64).
    AppleArm64,
    /// Linux / Android ARM64 (standard AAPCS64).
    LinuxArm64,
    /// x86-64 System V (Linux, macOS x86-64, Android x86-64).
    SysVX86_64,
    /// Windows x64 (MSVC / MinGW).
    WindowsX64,
    /// WebAssembly 32-bit C ABI.
    Wasm32,
}

impl CAbi {
    /// Select the C ABI for the host architecture/OS or wasm32 layout.
    pub(crate) const fn host(target_layout: TargetLayout) -> Self {
        if !matches!(target_layout, TargetLayout::Native) {
            return Self::Wasm32;
        }
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        {
            Self::AppleArm64
        }
        #[cfg(all(not(target_os = "macos"), target_arch = "aarch64"))]
        {
            Self::LinuxArm64
        }
        #[cfg(all(target_os = "windows", not(target_arch = "aarch64")))]
        {
            Self::WindowsX64
        }
        #[cfg(all(not(target_os = "windows"), not(target_arch = "aarch64")))]
        {
            Self::SysVX86_64
        }
    }

    /// Pointer size in bytes under this C ABI.
    pub(crate) fn pointer_bytes(self) -> u64 {
        crate::meta::pointer_bytes_for(self == Self::Wasm32)
    }

    /// Whether narrow C scalar parameters/returns carry `signext`/`zeroext`
    /// ([FFI-NUMERIC-WIDTH]).
    pub(crate) const fn uses_scalar_extensions(self) -> bool {
        matches!(self, Self::AppleArm64 | Self::SysVX86_64 | Self::Wasm32)
    }
}

/// Scalar leaf kind inside a flattened C struct layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CLeafKind {
    Int,
    Bool,
    Ptr,
    Float32,
    Float64,
}

/// One flattened scalar leaf with its byte offset from the start of the outer
/// C struct.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CLeaf {
    pub(crate) offset: u64,
    pub(crate) size: u64,
    pub(crate) kind: CLeafKind,
    pub(crate) llvm_ty: &'static str,
}

/// Layout of one field inside a C struct (either scalar or nested C struct).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CFieldLayout {
    Numeric(Numeric),
    Bool,
    Ptr,
    Record(CStructLayout),
}

/// One named field inside a C struct layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CField {
    pub(crate) kind: CFieldLayout,
}

/// Exact C99/C11 natural-alignment layout of an FFI-safe Osprey record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CStructLayout {
    pub(crate) name: String,
    pub(crate) fields: Vec<CField>,
    pub(crate) leaves: Vec<CLeaf>,
    pub(crate) total_size: u64,
    pub(crate) align: u64,
    pub(crate) llvm_ty: String,
}

impl CStructLayout {
    /// Compute the C struct layout of declared record `name`, or `Ok(None)` if
    /// `name` is not a declared record.
    pub(crate) fn of(prog: &ProgramTypes, name: &str, ptr_bytes: u64) -> Result<Option<Self>> {
        let Some(fields) = prog.ffi_record_fields(name).map_err(|err| {
            CodegenError::invalid(format!("invalid FFI record `{name}`: {err:?}"))
        })?
        else {
            return Ok(None);
        };
        Self::build(prog, name, &fields, ptr_bytes).map(Some)
    }

    fn build(
        prog: &ProgramTypes,
        name: &str,
        raw_fields: &[(String, FfiFieldKind)],
        ptr_bytes: u64,
    ) -> Result<Self> {
        let mut offset = 0u64;
        let mut max_align = 1u64;
        let mut fields = Vec::with_capacity(raw_fields.len());
        let mut leaves = Vec::new();
        let mut llvm_fields = Vec::with_capacity(raw_fields.len());
        for (_, kind) in raw_fields {
            let (field_layout, size, align, llvm) = lower_field(prog, kind, ptr_bytes)?;
            offset = align_up(offset, align)?;
            push_leaves(&field_layout, offset, size, &mut leaves)?;
            offset = offset
                .checked_add(size)
                .ok_or_else(|| CodegenError::invalid("C struct layout overflow"))?;
            max_align = max_align.max(align);
            llvm_fields.push(llvm);
            fields.push(CField { kind: field_layout });
        }
        Ok(Self {
            name: name.to_owned(),
            fields,
            leaves,
            total_size: align_up(offset, max_align)?,
            align: max_align,
            llvm_ty: format!("{{ {} }}", llvm_fields.join(", ")),
        })
    }
}

fn lower_field(
    prog: &ProgramTypes,
    kind: &FfiFieldKind,
    ptr_bytes: u64,
) -> Result<(CFieldLayout, u64, u64, String)> {
    match kind {
        FfiFieldKind::Numeric(num) => {
            let bytes = u64::from(num.bits / 8);
            Ok((
                CFieldLayout::Numeric(*num),
                bytes,
                bytes,
                num.llvm().to_owned(),
            ))
        }
        FfiFieldKind::Bool => Ok((CFieldLayout::Bool, 1, 1, String::from("i8"))),
        FfiFieldKind::Ptr => Ok((CFieldLayout::Ptr, ptr_bytes, ptr_bytes, String::from("i8*"))),
        FfiFieldKind::Record(sub_name) => {
            let sub = CStructLayout::of(prog, sub_name, ptr_bytes)?
                .ok_or_else(|| CodegenError::unknown(sub_name))?;
            let (size, align, llvm) = (sub.total_size, sub.align, sub.llvm_ty.clone());
            Ok((CFieldLayout::Record(sub), size, align, llvm))
        }
    }
}

fn push_leaves(field: &CFieldLayout, base: u64, size: u64, out: &mut Vec<CLeaf>) -> Result<()> {
    match field {
        CFieldLayout::Numeric(num) => {
            let kind = match *num {
                Numeric::FLOAT32 => CLeafKind::Float32,
                Numeric::FLOAT => CLeafKind::Float64,
                _ => CLeafKind::Int,
            };
            out.push(CLeaf {
                offset: base,
                size,
                kind,
                llvm_ty: num.llvm(),
            });
        }
        CFieldLayout::Bool => out.push(CLeaf {
            offset: base,
            size: 1,
            kind: CLeafKind::Bool,
            llvm_ty: "i8",
        }),
        CFieldLayout::Ptr => out.push(CLeaf {
            offset: base,
            size,
            kind: CLeafKind::Ptr,
            llvm_ty: "i8*",
        }),
        CFieldLayout::Record(sub) => {
            for leaf in &sub.leaves {
                let offset = base
                    .checked_add(leaf.offset)
                    .ok_or_else(|| CodegenError::invalid("C struct leaf offset overflow"))?;
                out.push(CLeaf {
                    offset,
                    size: leaf.size,
                    kind: leaf.kind,
                    llvm_ty: leaf.llvm_ty,
                });
            }
        }
    }
    Ok(())
}

/// Round `value` up to a multiple of `align` (a power of two >= 1), failing
/// cleanly on `u64` overflow instead of wrapping.
pub(crate) fn align_up(value: u64, align: u64) -> Result<u64> {
    if align <= 1 {
        return Ok(value);
    }
    let rem = value % align;
    if rem == 0 {
        Ok(value)
    } else {
        value
            .checked_add(align - rem)
            .ok_or_else(|| CodegenError::invalid("C struct layout overflow"))
    }
}
