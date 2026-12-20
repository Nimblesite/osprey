//! Cross-target C struct-by-value ABI IR verification ([FFI-STRUCT-VALUE]).
//!
//! Verifies emitted LLVM IR declarations, calling conventions, register-spill
//! cutoffs, first-class extern forwarders, and defense-in-depth rejection
//! across all five C ABIs: Apple ARM64, Linux ARM64 AAPCS64, x86-64 System V,
//! Windows x64, and wasm32.

use super::CAbi;
use crate::builder::{CodegenOptions, TargetLayout};
use crate::lower::compile_program_with_options;
use crate::testkit::shows;
use osprey_syntax::{parse_program_with_flavor, Flavor};
use std::io::Write;

const MATRIX_SOURCE: &str = r"
type Small1 = { a: int32 }
type SingleBool = { ok: bool }
type Odd3 = { a: uint8, b: uint8, c: uint8 }
type TSPoint = { row: uint32, col: uint32 }
type Pair16 = { a: int, b: Ptr }
type Mixed12 = { a: int, b: uint32 }
type AlignPad = { tag: uint8, val: int }
type Hfa2F = { x: float32, y: float32 }
type Hfa3D = { x: float, y: float, z: float }
type Hfa4D = { a: float, b: float, c: float, d: float }
type Hfa5D = { a: float, b: float, c: float, d: float, e: float }
type MixedIF = { a: int32, b: float32 }
type MixedID = { a: int, b: float }
type MixedFD = { a: float32, b: float }
type TSNode = { c0: uint32, c1: uint32, c2: uint32, c3: uint32, id: Ptr, tree: Ptr }
type TSRange = { startPoint: TSPoint, endPoint: TSPoint, startByte: uint32, endByte: uint32 }

extern fn ret_small() -> Small1
extern fn take_small(x: Small1) -> int
extern fn ret_bool() -> SingleBool
extern fn take_bool(x: SingleBool) -> int
extern fn ret_odd3() -> Odd3
extern fn take_odd3(x: Odd3) -> int
extern fn ret_point() -> TSPoint
extern fn take_point(x: TSPoint) -> int
extern fn ret_pair16() -> Pair16
extern fn take_pair16(x: Pair16) -> int
extern fn ret_mixed12() -> Mixed12
extern fn take_mixed12(x: Mixed12) -> int
extern fn ret_alignpad() -> AlignPad
extern fn take_alignpad(x: AlignPad) -> int
extern fn ret_hfa2f() -> Hfa2F
extern fn take_hfa2f(x: Hfa2F) -> int
extern fn ret_hfa3d() -> Hfa3D
extern fn take_hfa3d(x: Hfa3D) -> int
extern fn ret_hfa4d() -> Hfa4D
extern fn take_hfa4d(x: Hfa4D) -> int
extern fn ret_hfa5d() -> Hfa5D
extern fn take_hfa5d(x: Hfa5D) -> int
extern fn ret_mixedif() -> MixedIF
extern fn take_mixedif(x: MixedIF) -> int
extern fn ret_mixedid() -> MixedID
extern fn take_mixedid(x: MixedID) -> int
extern fn ret_mixedfd() -> MixedFD
extern fn take_mixedfd(x: MixedFD) -> int
extern fn ts_tree_root_node(tree: Ptr) -> TSNode
extern fn ts_node_end_byte(node: TSNode) -> uint32
extern fn ts_node_range(node: TSNode) -> TSRange
extern fn take_range(r: TSRange) -> int
extern fn spill_pair(a: int, b: int, c: int, d: int, e: int, p: Pair16) -> int
extern fn spill_sret(a: int, b: int, c: int, d: int, p: Pair16) -> TSNode
extern fn osprey_ffi_null() -> Ptr

fn apply(f, node: TSNode) -> uint32 = f(node)

fn main() = {
    let _ = take_small(ret_small())
    let _ = take_bool(ret_bool())
    let _ = take_odd3(ret_odd3())
    let _ = take_point(ret_point())
    let p = ret_pair16()
    let _ = take_pair16(p)
    let _ = take_mixed12(ret_mixed12())
    let _ = take_alignpad(ret_alignpad())
    let _ = take_hfa2f(ret_hfa2f())
    let _ = take_hfa3d(ret_hfa3d())
    let _ = take_hfa4d(ret_hfa4d())
    let _ = take_hfa5d(ret_hfa5d())
    let _ = take_mixedif(ret_mixedif())
    let _ = take_mixedid(ret_mixedid())
    let _ = take_mixedfd(ret_mixedfd())
    let root = ts_tree_root_node(osprey_ffi_null())
    let _ = ts_node_end_byte(root)
    let _ = apply(ts_node_end_byte, root)
    let _ = take_range(ts_node_range(root))
    let _ = spill_pair(1, 2, 3, 4, 5, p)
    let _ = ts_node_end_byte(spill_sret(1, 2, 3, 4, p))
}
";

fn compile_for(src: &str, abi: CAbi) -> String {
    let parsed = parse_program_with_flavor(src, Flavor::Default);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let options = CodegenOptions {
        target_layout: if abi == CAbi::Wasm32 {
            TargetLayout::WasmDirect
        } else {
            TargetLayout::Native
        },
        c_abi: Some(abi),
        ..CodegenOptions::default()
    };
    compile_program_with_options(&parsed.program, options)
        .unwrap_or_else(|e| panic!("{abi:?} codegen failed: {e}"))
}

#[test]
fn apple_arm64_matches_clang_c_struct_abi() {
    let ir = compile_for(MATRIX_SOURCE, CAbi::AppleArm64);
    shows(
        &ir,
        &[
            "declare i32 @ret_small()",
            "declare i64 @take_small(i64)",
            "declare i8 @ret_bool()",
            "declare i64 @take_bool(i64)",
            "declare i24 @ret_odd3()",
            "declare i64 @take_odd3(i64)",
            "declare i64 @ret_point()",
            "declare i64 @take_point(i64)",
            "declare [2 x i64] @ret_pair16()",
            "declare i64 @take_pair16([2 x i64])",
            "declare [2 x i64] @ret_mixed12()",
            "declare i64 @take_mixed12([2 x i64])",
            "declare [2 x float] @ret_hfa2f()",
            "declare i64 @take_hfa2f([2 x float])",
            "declare [3 x double] @ret_hfa3d()",
            "declare i64 @take_hfa3d([3 x double])",
            "declare [4 x double] @ret_hfa4d()",
            "declare i64 @take_hfa4d([4 x double])",
            "declare void @ret_hfa5d({ double, double, double, double, double }* sret({ double, double, double, double, double }) align 8)",
            "declare i64 @take_hfa5d({ double, double, double, double, double }*)",
            "declare void @ts_tree_root_node({ i32, i32, i32, i32, i8*, i8* }* sret({ i32, i32, i32, i32, i8*, i8* }) align 8, i8*)",
            "declare i32 @ts_node_end_byte({ i32, i32, i32, i32, i8*, i8* }*)",
            "declare void @ts_node_range({ { i32, i32 }, { i32, i32 }, i32, i32 }* sret({ { i32, i32 }, { i32, i32 }, i32, i32 }) align 4, { i32, i32, i32, i32, i8*, i8* }*)",
            "declare i64 @take_range({ { i32, i32 }, { i32, i32 }, i32, i32 }*)",
        ],
    );
    assert!(
        !ir.contains("declare i8* @ts_tree_root_node"),
        "TSNode must never degrade to i8*:\n{ir}"
    );
    assert!(
        !ir.contains("declare i32 @ts_node_end_byte(i8*)"),
        "TSNode param must never degrade to i8*:\n{ir}"
    );
}

#[test]
fn linux_arm64_aapcs64_matches_clang_c_struct_abi() {
    let ir = compile_for(MATRIX_SOURCE, CAbi::LinuxArm64);
    shows(
        &ir,
        &[
            "declare i64 @take_hfa2f([2 x float] alignstack(8))",
            "declare i64 @take_hfa3d([3 x double] alignstack(8))",
            "declare i64 @take_hfa4d([4 x double] alignstack(8))",
            "declare void @ts_tree_root_node({ i32, i32, i32, i32, i8*, i8* }* sret({ i32, i32, i32, i32, i8*, i8* }) align 8, i8*)",
            "declare i32 @ts_node_end_byte({ i32, i32, i32, i32, i8*, i8* }*)",
        ],
    );
}

#[test]
fn sysv_x86_64_matches_clang_c_struct_abi_and_register_spill() {
    let ir = compile_for(MATRIX_SOURCE, CAbi::SysVX86_64);
    shows(
        &ir,
        &[
            "declare i32 @ret_small()",
            "declare i64 @take_small(i32)",
            "declare i8 @ret_bool()",
            "declare i64 @take_bool(i8)",
            "declare i24 @ret_odd3()",
            "declare i64 @take_odd3(i24)",
            "declare i64 @ret_point()",
            "declare i64 @take_point(i64)",
            "declare { i64, i64 } @ret_pair16()",
            "declare i64 @take_pair16(i64, i64)",
            "declare { i64, i32 } @ret_mixed12()",
            "declare i64 @take_mixed12(i64, i32)",
            "declare { i8, i64 } @ret_alignpad()",
            "declare i64 @take_alignpad(i8, i64)",
            "declare <2 x float> @ret_hfa2f()",
            "declare i64 @take_hfa2f(<2 x float>)",
            "declare void @ret_hfa3d({ double, double, double }* sret({ double, double, double }) align 8)",
            "declare i64 @take_hfa3d({ double, double, double }* byval({ double, double, double }) align 8)",
            "declare i64 @ret_mixedif()",
            "declare { i64, double } @ret_mixedid()",
            "declare i64 @take_mixedid(i64, double)",
            "declare { float, double } @ret_mixedfd()",
            "declare i64 @take_mixedfd(float, double)",
            "declare void @ts_tree_root_node({ i32, i32, i32, i32, i8*, i8* }* sret({ i32, i32, i32, i32, i8*, i8* }) align 8, i8*)",
            "declare i32 @ts_node_end_byte({ i32, i32, i32, i32, i8*, i8* }* byval({ i32, i32, i32, i32, i8*, i8* }) align 8)",
            "declare i64 @spill_pair(i64, i64, i64, i64, i64, { i64, i8* }* byval({ i64, i8* }) align 8)",
            "declare void @spill_sret({ i32, i32, i32, i32, i8*, i8* }* sret({ i32, i32, i32, i32, i8*, i8* }) align 8, i64, i64, i64, i64, { i64, i8* }* byval({ i64, i8* }) align 8)",
        ],
    );
}

#[test]
fn windows_x64_matches_clang_c_struct_abi() {
    let ir = compile_for(MATRIX_SOURCE, CAbi::WindowsX64);
    shows(
        &ir,
        &[
            "declare i32 @ret_small()",
            "declare i64 @take_small(i32)",
            "declare i8 @ret_bool()",
            "declare i64 @take_bool(i8)",
            "declare void @ret_odd3({ i8, i8, i8 }* sret({ i8, i8, i8 }) align 1)",
            "declare i64 @take_odd3({ i8, i8, i8 }*)",
            "declare i64 @ret_point()",
            "declare i64 @take_point(i64)",
            "declare void @ret_pair16({ i64, i8* }* sret({ i64, i8* }) align 8)",
            "declare i64 @take_pair16({ i64, i8* }*)",
            "declare i64 @ret_hfa2f()",
            "declare i64 @take_hfa2f(i64)",
            "declare void @ts_tree_root_node({ i32, i32, i32, i32, i8*, i8* }* sret({ i32, i32, i32, i32, i8*, i8* }) align 8, i8*)",
            "declare i32 @ts_node_end_byte({ i32, i32, i32, i32, i8*, i8* }*)",
        ],
    );
}

#[test]
fn wasm32_matches_clang_c_struct_abi() {
    let ir = compile_for(MATRIX_SOURCE, CAbi::Wasm32);
    shows(
        &ir,
        &[
            "declare i32 @ret_small()",
            "declare i64 @take_small(i32)",
            "declare i1 @ret_bool()",
            "declare i64 @take_bool(i1)",
            "declare void @ret_point({ i32, i32 }* sret({ i32, i32 }) align 4)",
            "declare i64 @take_point({ i32, i32 }* byval({ i32, i32 }) align 4)",
            "declare void @ts_tree_root_node({ i32, i32, i32, i32, i8*, i8* }* sret({ i32, i32, i32, i32, i8*, i8* }) align 4, i8*)",
            "declare i32 @ts_node_end_byte({ i32, i32, i32, i32, i8*, i8* }* byval({ i32, i32, i32, i32, i8*, i8* }) align 4)",
        ],
    );
}

#[test]
fn emitted_ir_compiles_cleanly_under_clang_for_all_native_targets() {
    let clang = std::process::Command::new("clang")
        .arg("--version")
        .output();
    let Ok(ok) = clang else {
        return;
    };
    if !ok.status.success() {
        return;
    }
    let targets = [
        (CAbi::AppleArm64, "aarch64-apple-darwin"),
        (CAbi::LinuxArm64, "aarch64-unknown-linux-gnu"),
        (CAbi::SysVX86_64, "x86_64-unknown-linux-gnu"),
        (CAbi::WindowsX64, "x86_64-pc-windows-msvc"),
    ];
    for (abi, triple) in targets {
        let ir = compile_for(MATRIX_SOURCE, abi);
        let mut child = std::process::Command::new("clang")
            .args([
                "-x",
                "ir",
                "-S",
                "-O1",
                &format!("--target={triple}"),
                "-o",
                "-",
                "-",
            ])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("spawn clang");
        child
            .stdin
            .take()
            .expect("stdin")
            .write_all(ir.as_bytes())
            .expect("write ir");
        let output = child.wait_with_output().expect("wait clang");
        assert!(
            output.status.success(),
            "clang failed for {triple}:\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

#[test]
fn codegen_refuses_non_ffi_record_as_defense_in_depth() {
    let parsed = parse_program_with_flavor(
        "type Bad = { name: string }\nextern fn consume(b: Bad) -> int\nfn main() = { let _ = consume(Bad { name: \"x\" }) }\n",
        Flavor::Default,
    );
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let err = crate::compile_program(&parsed.program)
        .expect_err("codegen must never lower a non-FFI record to i8*");
    assert!(
        err.to_string().contains("invalid FFI record `Bad`"),
        "unexpected error: {err}"
    );
}

// [FFI-STRUCT-VALUE] Compare the compiler's layout of the actual extern
// records with the equations checked by the Osprey kernel (#795).
#[test]
fn emitted_record_layouts_match_kernel_examples() -> Result<(), String> {
    let parsed = parse_program_with_flavor(MATRIX_SOURCE, Flavor::Default);
    assert!(parsed.errors.is_empty(), "{:?}", parsed.errors);
    let types = osprey_types::infer_program(&parsed.program);
    for (name, width, theorem, offsets) in [
        (
            "TSNode",
            8,
            "ts_node_layout_exact",
            &[0, 4, 8, 12, 16, 24][..],
        ),
        (
            "TSNode",
            4,
            "wasm32_ts_node_layout_exact",
            &[0, 4, 8, 12, 16, 20],
        ),
        (
            "TSRange",
            8,
            "ts_range_layout_exact",
            &[0, 4, 8, 12, 16, 20],
        ),
        ("Mixed12", 8, "mixed12_tail_padded_exact", &[0, 8]),
        ("AlignPad", 8, "align_pad_layout_exact", &[0, 8]),
        ("Odd3", 8, "odd3_layout_exact", &[0, 1, 2]),
    ] {
        let layout = super::CStructLayout::of(&types, name, width)
            .map_err(|err| err.to_string())?
            .ok_or_else(|| format!("missing record {name}"))?;
        let actual: Vec<_> = layout.leaves.iter().map(|leaf| leaf.offset).collect();
        assert_eq!(actual, offsets, "{name} with {width}-byte pointers");
        check_layout_equation(theorem, &layout, width)?;
    }
    Ok(())
}

fn check_layout_equation(
    theorem: &str,
    layout: &super::CStructLayout,
    width: u64,
) -> Result<(), String> {
    use super::CFieldLayout;
    let proofs = include_str!("../../../../benchmarks/proof/error-model/FfiStructAbiProofs.lean");
    let fields: Vec<_> = layout
        .fields
        .iter()
        .map(|field| match &field.kind {
            CFieldLayout::Record(inner) => (inner.total_size, inner.align),
            CFieldLayout::Numeric(num) => (u64::from(num.bits / 8), u64::from(num.bits / 8)),
            CFieldLayout::Bool => (1, 1),
            CFieldLayout::Ptr => (width, width),
        })
        .collect();
    let (_, statement) = proofs
        .split_once(&format!("theorem {theorem} "))
        .ok_or_else(|| format!("missing layout theorem {theorem}"))?;
    let equation = format!(
        "structLayout {fields:?} = ({}, {})",
        layout.total_size, layout.align
    );
    let statement = statement.split(":=").next().unwrap_or_default();
    assert_eq!(
        statement.trim().trim_start_matches(':').trim(),
        equation,
        "{theorem}"
    );
    Ok(())
}

#[test]
fn align_up_rejects_u64_overflow() {
    assert!(super::align_up(u64::MAX, 8).is_err());
    assert!(super::align_up(u64::MAX - 2, 8).is_err());
    assert_eq!(super::align_up(u64::MAX - 7, 8).ok(), Some(u64::MAX - 7));
    assert_eq!(super::align_up(u64::MAX, 1).ok(), Some(u64::MAX));
    assert_eq!(super::align_up(0, 8).ok(), Some(0));
}
