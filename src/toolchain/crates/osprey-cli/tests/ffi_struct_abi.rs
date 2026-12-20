//! End-to-end C struct-by-value FFI execution tests ([FFI-STRUCT-VALUE], #795).
//!
//! Compiles `fixtures/ffi_struct_fixture.c` with the host C compiler, archives
//! it into a static library, and runs Default and ML Osprey programs linked
//! against it under both `--memory=gc` and `--memory=arc` (with
//! `OSPREY_ARC_DEBUG=1` verifying zero leaks and zero heap corruption).

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

fn osprey_bin() -> &'static str {
    env!("CARGO_BIN_EXE_osprey")
}

fn fixture_c() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/ffi_struct_fixture.c")
}

fn build_fixture_lib(dir: &Path) -> Result<(), String> {
    let obj = dir.join(if cfg!(windows) {
        "ffi_struct_fixture.obj"
    } else {
        "ffi_struct_fixture.o"
    });
    run_cmd(
        Command::new("clang")
            .args(["-std=c11", "-Wall", "-Wextra", "-Werror", "-c"])
            .arg(fixture_c())
            .arg("-o")
            .arg(&obj),
    )?;
    let lib = dir.join("libffi_struct_fixture.a");
    let archiver = if cfg!(windows) { "llvm-ar" } else { "ar" };
    run_cmd(Command::new(archiver).args(["rcs"]).arg(&lib).arg(&obj))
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
            !stderr.contains("LEAK") && !stderr.contains("leaked"),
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
}
"#;

fn default_program(lib_dir: &Path) -> String {
    format!(
        "// @linkdir: {}\n// @link: ffi_struct_fixture\n{DEFAULT_BODY}",
        lib_dir.display()
    )
}

fn ml_program(lib_dir: &Path) -> String {
    let dir = lib_dir.display();
    format!(
        r#"// @linkdir: {dir}
// @link: ffi_struct_fixture

type TSPoint =
    row : uint32
    col : uint32

type TSNode =
    c0 : uint32
    c1 : uint32
    c2 : uint32
    c3 : uint32
    id : Ptr
    tree : Ptr

type TSRange =
    startPoint : TSPoint
    endPoint : TSPoint
    startByte : uint32
    endByte : uint32

extern ffi_test_fake_tree -> Ptr
extern ffi_ts_tree_root_node (tree : Ptr) -> TSNode
extern ffi_ts_node_end_byte (node : TSNode) -> uint32
extern ffi_ts_node_named_child (parent : TSNode, index : uint32) -> TSNode
extern ffi_ts_node_eq (a : TSNode, b : TSNode) -> bool
extern ffi_ts_node_type (node : TSNode) -> string
extern ffi_ts_node_range (node : TSNode) -> TSRange
extern ffi_sum_range (r : TSRange) -> int

main () =
    tree = ffi_test_fake_tree ()
    root = ffi_ts_tree_root_node tree
    child = ffi_ts_node_named_child root (toUint32 3)
    rng = ffi_ts_node_range root
    print "ml:${{ffi_ts_node_end_byte root}},${{ffi_ts_node_end_byte child}},${{ffi_ts_node_eq root root}},${{ffi_ts_node_eq root child}},${{ffi_ts_node_type root}},${{ffi_ts_node_type child}},${{ffi_sum_range rng}}"
"#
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
    let expected_ml = "ml:20,50,true,false,module,assignment,34427\n";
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
    for memory in ["gc", "arc"] {
        assert_eq!(
            run_osprey(&query, memory)?,
            "true Success(4000000000) Success(-5) 4294967295 65535 7/20 8/42 refused\n0 0 0\n",
            "borrowed capture mismatch under {memory}"
        );
    }

    drop(fs::remove_dir_all(&dir));
    Ok(())
}

#[test]
fn cli_check_rejects_non_ffi_records_and_unions_in_extern() -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("osprey-ffi-reject-{}", std::process::id()));
    drop(fs::remove_dir_all(&dir));
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let bad = dir.join("bad_extern.osp");
    fs::write(
        &bad,
        "type Bad = { name: string, count: int }\n\
         extern fn consume(x: Bad) -> int\n\
         fn main() = print(\"${consume(Bad { name: \\\"a\\\", count: 1 })}\")\n",
    )
    .map_err(|e| e.to_string())?;
    let out = Command::new(osprey_bin())
        .arg(&bad)
        .arg("--check")
        .output()
        .map_err(|e| e.to_string())?;
    assert!(!out.status.success(), "--check must reject non-FFI record");
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        combined.contains("field `name` has type `string`"),
        "expected diagnostic naming field `name`, got:\n{combined}"
    );
    drop(fs::remove_dir_all(&dir));
    Ok(())
}
