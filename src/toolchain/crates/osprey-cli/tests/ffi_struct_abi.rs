//! End-to-end C struct-by-value FFI execution tests ([FFI-STRUCT-VALUE], #795).
//!
//! Compiles `fixtures/ffi_struct_fixture.c` with the host C compiler, archives
//! it into a static library, and runs Default and ML Osprey programs linked
//! against it under both `--memory=gc` and `--memory=arc` (with
//! `OSPREY_ARC_DEBUG=1` verifying zero leaks and zero heap corruption).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(target_os = "linux")]
#[path = "ffi_struct_abi/layouts.rs"]
mod layouts;

fn osprey_bin() -> &'static str {
    env!("CARGO_BIN_EXE_osprey")
}

fn fixture_path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn build_c_fixture_lib(dir: &Path, stem: &str) -> Result<(), String> {
    let ext = if cfg!(windows) { "obj" } else { "o" };
    let obj = dir.join(format!("{stem}.{ext}"));
    run_cmd(
        Command::new("clang")
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-c"])
            .arg(fixture_path(&format!("{stem}.c")))
            .arg("-o")
            .arg(&obj),
    )?;
    let lib = dir.join(format!("lib{stem}.a"));
    let archiver = if cfg!(windows) { "llvm-ar" } else { "ar" };
    run_cmd(Command::new(archiver).args(["rcs"]).arg(&lib).arg(&obj))
}

fn build_fixture_lib(dir: &Path) -> Result<(), String> {
    build_c_fixture_lib(dir, "ffi_struct_fixture")
}

fn run_cmd(cmd: &mut Command) -> Result<(), String> {
    let out = cmd.output().map_err(|e| format!("{cmd:?}: {e}"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "{cmd:?} failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    ))
}

fn run_osprey(file: &Path, memory: &str) -> Result<String, String> {
    let mut cmd = Command::new(osprey_bin());
    let _ = cmd
        .arg(file)
        .args(["--run", "--no-warnings", &format!("--memory={memory}")]);
    if memory == "arc" {
        let _ = cmd.env("OSPREY_ARC_DEBUG", "1");
    }
    let out = cmd.output().map_err(|e| format!("run osprey: {e}"))?;
    assert!(
        out.status.success(),
        "{} ({memory}) failed (status {:?}):\nstdout: {}\nstderr: {}",
        file.display(),
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if memory == "arc" {
        let stderr = String::from_utf8_lossy(&out.stderr);
        assert!(
            stderr.contains("[osp-arc] exit: 0 live objects,"),
            "ARC leak detected in {}:\n{stderr}",
            file.display()
        );
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

const DEFAULT_BODY: &str = r#"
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
type Vec2F = { x: float32, y: float32 }
type NestedHfa4F = { a: Vec2F, b: Vec2F }
type PaddedInner = { tag: uint8, big: int, tail: uint8 }
type PaddedMid = { hdr: uint16, inner: PaddedInner, endB: uint8 }
type DeepNested = { lead: uint8, mid: PaddedMid, score: float, sign: int8 }
type AllScalars = {
    a: int8, b: int16, c: int32, d: int,
    e: uint8, f: uint16, g: uint32, h: float16,
    i: float32, j: float, k: bool, p: Ptr
}

extern fn ffi_test_fake_tree() -> Ptr
extern fn ffi_ts_tree_root_node(tree: Ptr) -> TSNode
extern fn ffi_ts_node_end_byte(node: TSNode) -> uint32 ![]
extern fn ffi_ts_node_named_child(parent: TSNode, index: uint32) -> TSNode
extern fn ffi_ts_node_eq(a: TSNode, b: TSNode) -> bool
extern fn ffi_ts_node_is_null(node: TSNode) -> bool
extern fn ffi_ts_node_type(node: TSNode) -> string
extern fn ffi_ts_node_start_point(node: TSNode) -> TSPoint
extern fn ffi_ts_node_range(node: TSNode) -> TSRange
extern fn ffi_sum_range(r: TSRange) -> int
extern fn ffi_round_small(s: Small1) -> Small1
extern fn ffi_round_bool(b: SingleBool) -> SingleBool
extern fn ffi_round_odd3(o: Odd3) -> Odd3
extern fn ffi_round_point(p: TSPoint) -> TSPoint
extern fn ffi_round_pair16(p: Pair16) -> Pair16
extern fn ffi_check_pair16(p: Pair16) -> int
extern fn ffi_round_mixed12(m: Mixed12) -> Mixed12
extern fn ffi_round_alignpad(x: AlignPad) -> AlignPad
extern fn ffi_round_hfa2f(v: Hfa2F) -> Hfa2F
extern fn ffi_round_hfa3d(v: Hfa3D) -> Hfa3D
extern fn ffi_round_hfa4d(v: Hfa4D) -> Hfa4D
extern fn ffi_round_hfa5d(v: Hfa5D) -> Hfa5D
extern fn ffi_round_mixedif(v: MixedIF) -> MixedIF
extern fn ffi_round_mixedid(v: MixedID) -> MixedID
extern fn ffi_round_mixedfd(v: MixedFD) -> MixedFD
extern fn ffi_spill_pair(a: int, b: int, c: int, d: int, e: int, p: Pair16) -> int
extern fn ffi_spill_sret(a: int, b: int, c: int, d: int, p: Pair16) -> TSNode
extern fn ffi_round_all_scalars(s: AllScalars) -> AllScalars
extern fn ffi_round_nested_hfa4f(v: NestedHfa4F) -> NestedHfa4F
extern fn ffi_round_deep_nested(d: DeepNested) -> DeepNested
extern fn ffi_check_all_scalars_extremes(s: AllScalars) -> int
extern fn ffi_fill_deep_pair(arr: Ptr, count: int) -> bool
extern fn osprey_ffi_new_deep(n: int, initial: DeepNested) -> Ptr
extern fn osprey_ffi_read_deep(p: Ptr, i: int) -> Result<DeepNested, string>
extern fn osprey_ffi_borrow_deep(p: Ptr, n: int, i: int) -> Result<DeepNested, string>
extern fn osprey_ffi_free(p: Ptr) -> int

fn main() = {
    let tree = ffi_test_fake_tree()
    let root = ffi_ts_tree_root_node(tree)
    let end1 = ffi_ts_node_end_byte(root)
    let end2 = ffi_ts_node_end_byte(root)
    let child = ffi_ts_node_named_child(root, toUint32(2))
    let eqSame = ffi_ts_node_eq(root, root)
    let eqDiff = ffi_ts_node_eq(root, child)
    let isNull = ffi_ts_node_is_null(root)
    let rootType = ffi_ts_node_type(root)
    let childType = ffi_ts_node_type(child)
    let sp = ffi_ts_node_start_point(root)
    let rng = ffi_ts_node_range(root)
    let rsum = ffi_sum_range(rng)
    let endFn = ffi_ts_node_end_byte
    let viaFnVal = endFn(child)
    let mapped = mapList([root, child], ffi_ts_node_end_byte)
    let m0 = listGet(mapped, 0) ?: toUint32(0)
    let m1 = listGet(mapped, 1) ?: toUint32(0)
    print("node:${end1},${end2},${root.c1},${child.c0},${child.c1},${eqSame},${eqDiff},${isNull},${rootType},${childType}")
    print("pt:${sp.row},${sp.col} rng:${rng.startPoint.row},${rng.endPoint.col},${rsum} fnval:${viaFnVal},${m0},${m1}")

    let s1 = ffi_round_small(Small1 { a: toInt32(35) })
    let sb = ffi_round_bool(SingleBool { ok: true })
    let o3 = ffi_round_odd3(Odd3 { a: toUint8(10), b: toUint8(20), c: toUint8(30) })
    let pt = ffi_round_point(TSPoint { row: toUint32(7), col: toUint32(8) })
    let p16 = ffi_round_pair16(Pair16 { a: 42, b: tree })
    let p16chk = ffi_check_pair16(p16)
    let m12 = ffi_round_mixed12(Mixed12 { a: 5, b: toUint32(6) })
    let ap = ffi_round_alignpad(AlignPad { tag: toUint8(4), val: 21 })
    print("small:${s1.a},${sb.ok},${o3.a},${o3.b},${o3.c},${pt.row},${pt.col},${p16.a},${p16chk},${m12.a},${m12.b},${ap.tag},${ap.val}")

    let h2 = ffi_round_hfa2f(Hfa2F { x: toFloat32(1.0), y: toFloat32(2.0) })
    let h3 = ffi_round_hfa3d(Hfa3D { x: 1.0, y: 2.0, z: 3.0 })
    let h4 = ffi_round_hfa4d(Hfa4D { a: 1.0, b: 2.0, c: 3.0, d: 4.0 })
    let h5 = ffi_round_hfa5d(Hfa5D { a: 1.0, b: 2.0, c: 3.0, d: 4.0, e: 5.0 })
    let mif = ffi_round_mixedif(MixedIF { a: toInt32(3), b: toFloat32(2.0) })
    let mid = ffi_round_mixedid(MixedID { a: 11, b: 2.5 })
    let mfd = ffi_round_mixedfd(MixedFD { a: toFloat32(1.5), b: 3.0 })
    print("hfa:${h2.x},${h2.y},${h3.x},${h3.z},${h4.a},${h4.d},${h5.a},${h5.e},${mif.a},${mif.b},${mid.a},${mid.b},${mfd.a},${mfd.b}")

    let sp1 = ffi_spill_pair(1, 2, 3, 4, 5, p16)
    let sp2 = ffi_spill_sret(10, 20, 30, 40, p16)
    let all = ffi_round_all_scalars(AllScalars {
        a: toInt8(1), b: toInt16(2), c: toInt32(3), d: 4,
        e: toUint8(5), f: toUint16(6), g: toUint32(7), h: toFloat16(1.0),
        i: toFloat32(2.0), j: 3.0, k: false, p: tree
    })
    print("spill:${sp1},${sp2.c0},${sp2.c1},${ffi_ts_node_end_byte(sp2)} all:${all.a},${all.b},${all.c},${all.d},${all.e},${all.f},${all.g},${all.i},${all.j},${all.k}")
    let nh = ffi_round_nested_hfa4f(NestedHfa4F { a: Vec2F { x: toFloat32(-1.0), y: toFloat32(2.0) }, b: Vec2F { x: toFloat32(-3.0), y: toFloat32(4.0) } })
    let seed = DeepNested { lead: toUint8(10), mid: PaddedMid { hdr: toUint16(500), inner: PaddedInner { tag: toUint8(9), big: -123456789, tail: toUint8(200) }, endB: toUint8(55) }, score: -7.5, sign: toInt8(-10) }
    let dn = ffi_round_deep_nested(seed)
    let extMask = ffi_check_all_scalars_extremes(AllScalars {
        a: toInt8(-127), b: toInt16(-32767), c: toInt32(-2147483647), d: -9000000000000,
        e: toUint8(254), f: toUint16(65534), g: toUint32(4294967294), h: toFloat16(-1.5),
        i: toFloat32(-42.25), j: -1024.75, k: true, p: tree
    })
    let dArr = osprey_ffi_new_deep(2, seed)
    let dOk = ffi_fill_deep_pair(dArr, 2)
    let d0 = match osprey_ffi_read_deep(dArr, 0) {
        Success { value: v } => "${v.lead}/${v.mid.hdr}/${v.mid.inner.tag}/${v.mid.inner.big}/${v.mid.inner.tail}/${v.mid.endB}/${v.score}/${v.sign}"
        Error { message } => message
    }
    let d1 = match osprey_ffi_borrow_deep(dArr, 2, 1) {
        Success { value: v } => "${v.lead}/${v.mid.hdr}/${v.mid.inner.tag}/${v.mid.inner.big}/${v.mid.inner.tail}/${v.mid.endB}/${v.score}/${v.sign}"
        Error { message } => message
    }
    print("ext:${extMask} nhfa:${nh.a.x},${nh.a.y},${nh.b.x},${nh.b.y} deep:${dn.lead},${dn.mid.hdr},${dn.mid.inner.tag},${dn.mid.inner.big},${dn.mid.inner.tail},${dn.mid.endB},${dn.score},${dn.sign},${seed.mid.inner.big}")
    print("dmem:${dOk} [${d0}] [${d1}] ${osprey_ffi_free(dArr)}")
}
"#;

fn default_program(lib_dir: &Path) -> String {
    format!(
        "// @linkdir: {}\n// @link: ffi_struct_fixture\n{DEFAULT_BODY}",
        lib_dir.display()
    )
}

fn ml_program(lib_dir: &Path) -> String {
    format!(
        "// @linkdir: {}\n// @link: ffi_struct_fixture\n{}",
        lib_dir.display(),
        include_str!("fixtures/ffi_struct_ml.ospml")
    )
}

#[test]
fn c_struct_by_value_ffi_runs_in_default_and_ml_under_gc_and_arc() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("osprey-ffi-struct-abi-{}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    build_fixture_lib(&dir)?;

    let osp = dir.join("abi_default.osp");
    fs::write(&osp, default_program(&dir)).map_err(|e| e.to_string())?;
    let expected_default = concat!(
        "node:20,20,20,12,40,true,false,false,module,assignment\n",
        "pt:30,40 rng:30,47,34427 fnval:40,20,40\n",
        "small:42,false,11,22,33,10,12,142,143,15,26,5,42\n",
        "hfa:2.5,4.5,2.0,6.0,2.0,8.0,2.0,10.0,8,2.5,20,3.75,1.75,5.5\n",
        "spill:164,30,212,212 all:2,4,6,8,10,12,14,2.5,4.5,true\n",
        "ext:0 nhfa:-0.5,3.5,-0.5,7.5 deep:11,502,12,-123456889,204,60,-7.25,-11,-123456789\n",
        "dmem:true [11/60000/200/-5000000000/250/77/-12.5/-120] [22/65535/255/7000000000/1/88/99.75/127] 0\n",
    );
    for memory in ["gc", "arc"] {
        assert_eq!(
            run_osprey(&osp, memory)?,
            expected_default,
            "default mismatch under {memory}"
        );
    }

    let ml = dir.join("abi_ml.ospml");
    fs::write(&ml, ml_program(&dir)).map_err(|e| e.to_string())?;
    let expected_ml = concat!(
        "ml:20,50,true,false,module,assignment,34427\n",
        "ml-pad:251,-154 hfa:-0.5,3.5,-0.5,7.5 ext:0\n",
        "ml-deep:11,502,12,-123456889,204,60,-7.25,-11 orig:-123456789\n",
        "ml-mem:true [11/60000/200/-5000000000/250/77/-12.5/-120] [22/65535/255/7000000000/1/88/99.75/127] exact-err exact-err exact-err 0 exact-err -1\n",
    );
    for memory in ["gc", "arc"] {
        assert_eq!(
            run_osprey(&ml, memory)?,
            expected_ml,
            "ml mismatch under {memory}"
        );
    }

    let query = dir.join("query.osp");
    fs::write(
        &query,
        format!(
            "// @linkdir: {}\n// @link: ffi_struct_fixture\n{}",
            dir.display(),
            include_str!("fixtures/ffi_query.osp")
        ),
    )
    .map_err(|e| e.to_string())?;
    let expected_query = concat!(
        "true Success(4000000000) Success(-5) 4294967295 65535 7/20 8/42 exact-err exact-err exact-err exact-err\n",
        "alloc:1,1,1 narrow:4294967295 exact-err exact-err\n",
        "uaf:0,exact-err,false,-1,0 free:0,0\n",
    );
    for memory in ["gc", "arc"] {
        assert_eq!(
            run_osprey(&query, memory)?,
            expected_query,
            "borrowed capture mismatch under {memory}"
        );
    }

    drop(fs::remove_dir_all(&dir));
    Ok(())
}

fn assert_rejected(dir: &Path, filename: &str, source: &str, expected: &str) -> Result<(), String> {
    let path = dir.join(filename);
    fs::write(&path, source).map_err(|e| e.to_string())?;
    let out = Command::new(osprey_bin())
        .arg(&path)
        .arg("--check")
        .output()
        .map_err(|e| e.to_string())?;
    assert!(!out.status.success(), "--check must reject {filename}");
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        combined.contains(expected),
        "{filename}: expected diagnostic containing `{expected}`, got:\n{combined}"
    );
    Ok(())
}

#[test]
fn cli_check_rejects_non_ffi_records_and_unions_in_extern() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("osprey-ffi-reject-{}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let cases = [
        (
            "bad_direct.osp",
            "type Bad = { name: string, count: int }\nextern fn consume(x: Bad) -> int\nfn main() = print(\"${consume(Bad { name: \\\"a\\\", count: 1 })}\")\n",
            "field `name` has type `string`",
        ),
        (
            "bad_nested.osp",
            "type Inner = { label: string }\ntype Outer = { id: int, inner: Inner }\nextern fn take_outer(o: Outer) -> int\nfn main() = print(\"${take_outer(Outer { id: 1, inner: Inner { label: \\\"x\\\" } })}\")\n",
            "label",
        ),
        (
            "bad_list.osp",
            "type HasList = { items: List<int> }\nextern fn take_list(h: HasList) -> int\nfn main() = print(\"${take_list(HasList { items: [1] })}\")\n",
            "items",
        ),
        (
            "bad_union.osp",
            "type Choice = A | B { x: int }\nextern fn take_choice(c: Choice) -> int\nfn main() = print(\"${take_choice(A)}\")\n",
            "Choice",
        ),
        (
            "bad_nested.ospml",
            "type Inner =\n    label : string\ntype Outer =\n    id : int\n    inner : Inner\nextern take_outer (o : Outer) -> int\nmain () = print \"${take_outer { id = 1, inner = { label = \"x\" } }}\"\n",
            "label",
        ),
        (
            "bad_list.ospml",
            "type HasList =\n    items : List<int>\nextern take_list (h : HasList) -> int\nmain () = print \"${take_list { items = [1] }}\"\n",
            "items",
        ),
    ];
    for (name, src, expected) in cases {
        assert_rejected(&dir, name, src, expected)?;
    }
    drop(fs::remove_dir_all(&dir));
    Ok(())
}

// [FLAVOR-ML-EXTERN] [FFI-NUMERIC-WIDTH] (#796) Spec-driven E2E verifying
// 0..6 params, comma-separated + curried + trailing comma, ALL FFI types
// (int8..uint32, float16/32/64, bool, Ptr, string, record-by-value), omitted
// return type, and `![]` total extern across Default + ML under GC and ARC.
#[test]
fn ml_extern_multi_param_all_ffi_types_run_in_default_and_ml_under_gc_and_arc() -> Result<(), String>
{
    let dir = std::env::temp_dir().join(format!("osprey-ml-extern-{}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    build_c_fixture_lib(&dir, "ml_extern_params_fixture")?;
    let header = format!(
        "// @linkdir: {}\n// @link: ml_extern_params_fixture\n",
        dir.display()
    );
    let expected = concat!(
        "101,202|-11750,-11750,-29935000|14294966790|",
        "15871991015,-48640008985|6111112273|965432,965432|142789|165|0,0,0,0|0\n",
    );
    for (name, src) in [
        (
            "ml_extern_params.osp",
            include_str!("fixtures/ml_extern_params.osp"),
        ),
        (
            "ml_extern_params.ospml",
            include_str!("fixtures/ml_extern_params.ospml"),
        ),
    ] {
        let path = dir.join(name);
        fs::write(&path, format!("{header}{src}")).map_err(|e| e.to_string())?;
        for memory in ["gc", "arc"] {
            assert_eq!(run_osprey(&path, memory)?, expected, "{name} ({memory})");
        }
    }
    drop(fs::remove_dir_all(&dir));
    Ok(())
}
