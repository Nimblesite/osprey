//! The CLI defaults to managed memory and rejects retired backend spellings.
use super::{osprey, temp_osp};

#[test]
fn an_omitted_memory_flag_links_the_gc_runtime() {
    // osp_gc_free is a shipped GC-only symbol (absent from ARC and ownership).
    let source = temp_osp(
        "managed_default",
        "extern fn osp_gc_free(p: int) -> unit\nlet _ = osp_gc_free(0)\nprint(\"gc\")\n",
    );
    let out = super::finish(osprey().arg(source).args(["--run", "--quiet"]));
    assert_eq!(out.code, Some(0), "{}", out.stderr);
    assert_eq!(out.stdout, "gc\n");
}

#[test]
fn retired_memory_backends_are_rejected_on_native_and_wasm() {
    let source = temp_osp("retired_memory", "print(\"managed memory\")\n");
    for target in ["native", "wasm32"] {
        for backend in ["none", "default"] {
            let output = osprey()
                .arg(&source)
                .args([
                    "--check",
                    &format!("--target={target}"),
                    &format!("--memory={backend}"),
                ])
                .output()
                .expect("run compiler");
            assert!(!output.status.success(), "{target} accepted {backend}");
            assert!(String::from_utf8_lossy(&output.stderr)
                .contains(&format!("unknown memory backend '{backend}'")));
        }
    }
}

/// [MEM-LINT-SELECTION] Check the same declarations under every backend.
#[test]
fn memory_safety_findings_follow_the_selected_backend() {
    let dir = super::temp_dir("memory_safety");
    let source = dir.join("main.osp");
    std::fs::write(&source, "extern fn osp_retain(p: int) -> int\nextern fn osp_mem_immortal(p: int) -> int\nextern fn osp_ownership_share(p: int) -> int\nextern fn osp_mem_scanned_alloc(size: int) -> int\nextern fn osp_release_unique(p: int) -> int\nprint(1)\n").expect("lint fixture");
    for backend in ["gc", "arc", "ownership"] {
        let output = osprey()
            .arg(&source)
            .args(["--check", &format!("--memory={backend}")])
            .output()
            .expect("compiler");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.success(), backend != "arc", "{stderr}");
        assert_eq!(
            stderr.contains("memory-gc-scanned-root"),
            backend == "gc",
            "{stderr}"
        );
        assert_eq!(
            stderr.contains("memory-manual-unique-release"),
            backend == "arc",
            "{stderr}"
        );
        assert!(stderr.contains("memory-permanent-root"), "{stderr}");
        assert_eq!(
            stderr.contains("memory-manual-retain"),
            backend != "gc",
            "{stderr}"
        );
        assert_eq!(
            stderr.contains("memory-manual-share"),
            backend == "ownership",
            "{stderr}"
        );
    }
    for (target, rule) in [
        ("native", "memory-gc-scanned-root"),
        ("wasm32", "memory-manual-unique-release"),
    ] {
        let output = osprey()
            .arg(&source)
            .args(["--check", &format!("--target={target}")])
            .output()
            .expect("compiler");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.success(), target == "native", "{stderr}");
        assert!(stderr.contains(rule), "{stderr}");
        assert!(!stderr.contains("memory-manual-share"), "{stderr}");
    }
    std::fs::remove_dir_all(dir).expect("remove fixture");
}

/// [MEM-LINT-SELECTION] Manifest defaults, explicit flags, and unrelated symbols.
#[test]
fn a_package_memory_setting_controls_linting_and_codegen() {
    let root = super::temp_dir("package_memory");
    let file = root.join("main.osp");
    std::fs::write(&file, "extern fn osp_retain(p: int) -> int\nfn bounded(text: string) = text + \"!\"\nfn grow(s: string) -> string = grow(s + \"!\")\nfn prefix(s: string) -> string = prefix(s: \"xy\" + s)\nfn reset(s: string) -> string = reset(s + \"\")\nfn guarded(s: string, stop: bool) -> string = if stop { s } else { guarded(s + \"!\", true) }\nprint(bounded(\"a\"))\n").expect("source");
    let manifest = root.join("osprey.toml");
    std::fs::write(
        &manifest,
        "[project]\nmemory = \"arc\"\n[lints]\nmemory-manual-retain = \"deny\"\n",
    )
    .expect("manifest");
    for (flags, expected_success) in [
        (vec!["--check"], false),
        (vec!["--check", "--no-warnings"], false),
        (vec!["--check", "--memory=gc"], true),
    ] {
        let output = osprey().arg(&file).args(flags).output().expect("compiler");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.success(), expected_success, "{stderr}");
        assert_eq!(
            stderr.contains("memory-manual-retain"),
            !expected_success,
            "{stderr}"
        );
        assert!(stderr.contains("memory-unbounded-growth"), "{stderr}");
        assert!(
            stderr.contains("function `grow`") && stderr.contains("function `prefix`"),
            "{stderr}"
        );
        for safe in ["bounded", "reset", "guarded"] {
            assert!(
                !stderr.contains(&format!("function `{safe}` retains")),
                "{stderr}"
            );
        }
    }
    std::fs::write(
        &file,
        "extern fn osp_arc_live_objects() -> int\nprint(osp_arc_live_objects() >= 0)\n",
    )
    .expect("ARC witness");
    std::fs::write(&manifest, "[package]\nmemory = \"arc\"\n").expect("package setting");
    let out = super::finish(osprey().arg(&file).args(["--run", "--quiet"]));
    assert_eq!(out.code, Some(0), "{}", out.stderr);
    assert_eq!(out.stdout, "true\n");
    for value in ["allow", "info"] {
        let config =
            format!("[project]\nmemory = \"arc\"\n[lints]\nmemory-manual-retain = \"{value}\"\n");
        std::fs::write(&manifest, config).expect("invalid manifest");
        let output = osprey()
            .arg(&root)
            .arg("--check")
            .output()
            .expect("compiler");
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("requires warn or deny"));
    }
    std::fs::remove_dir_all(root).expect("remove fixture");
}

// [FFI-CHECKED-MEMORY] A C out parameter and records sharing a pointer field (#798).
#[test]
fn checked_foreign_cells_and_capture_arrays() {
    let source = temp_osp(
        "ffi_memory",
        r#"
type Capture = { id: uint32, pattern: uint16, count: uint16, data: Ptr }
extern fn osprey_ffi_null() -> Ptr
extern fn osprey_ffi_is_null(p: Ptr) -> int
extern fn osprey_ffi_free(p: Ptr) -> int
extern fn osprey_ffi_new_offset(n: int, value: uint32) -> Ptr
extern fn osprey_ffi_read_offset(p: Ptr, i: int) -> Result<uint32, string>
extern fn osprey_ffi_new_capture(n: int, value: Capture) -> Ptr
extern fn osprey_ffi_write_capture(p: Ptr, i: int, value: Capture) -> bool
extern fn osprey_ffi_read_capture(p: Ptr, i: int) -> Result<Capture, string>
extern fn osprey_ffi_borrow_capture(p: Ptr, n: int, i: int) -> Result<Capture, string>
extern fn memset(p: Ptr, value: int32, count: int) -> Ptr
fn show(r: Result<Capture, string>) = match r {
    Success { value: c } => "${c.id}:${c.pattern}:${c.count}:${osprey_ffi_is_null(c.data)}"
    Error { message: _ } => "refused"
}
let nil = osprey_ffi_null()
let cell = osprey_ffi_new_offset(1, 0)
let _filled = memset(cell, 1, 4)
let offset = osprey_ffi_read_offset(cell, 0) ?: 0
let first = Capture { id: offset, pattern: 9, count: 3, data: nil }
let second = Capture { id: 7, pattern: 65535, count: 4, data: cell }
let items = osprey_ffi_new_capture(2, first)
let ok = osprey_ffi_write_capture(items, 1, second)
let bad = osprey_ffi_write_capture(items, 2, second)
print("${ok} ${bad} ${show(osprey_ffi_read_capture(items, 0))} ${show(osprey_ffi_borrow_capture(items, 2, 1))}\n${show(osprey_ffi_read_capture(items, -1))} ${show(osprey_ffi_borrow_capture(items, 1, 1))} ${show(osprey_ffi_read_capture(cell, 0))} ${show(osprey_ffi_borrow_capture(nil, 1, 0))}\n${osprey_ffi_free(items)} ${osprey_ffi_free(cell)}")
"#,
    );
    for mode in ["--memory=arc", "--memory=gc"] {
        let out = super::finish(osprey().arg(&source).args(["--run", "--quiet", mode]));
        assert_eq!(out.code, Some(0), "{}", out.stderr);
        assert_eq!(
            out.stdout,
            "true false 16843009:9:3:1 7:65535:4:0\nrefused refused refused refused\n0 0\n"
        );
    }
}

// [FFI-NUMERIC-WIDTH] Cross the real target ABI at all widths in one program.
#[test]
fn checked_foreign_scalar_widths() {
    use std::fmt::Write as _;
    let mut source = String::from("extern fn osprey_ffi_free(p: Ptr) -> int\n");
    let mut expected = String::new();
    for (ty, value) in [
        ("int8", "-120"),
        ("int16", "-32767"),
        ("int32", "-2000000000"),
        ("int", "-5000000000"),
        ("uint8", "255"),
        ("uint16", "65535"),
        ("uint32", "4294967295"),
        ("float16", "1.5"),
        ("float32", "-123.25"),
        ("float", "-234.5"),
        ("bool", "true"),
    ] {
        source.push_str(&scalar_round_trip(ty, value));
        writeln!(expected, "true {value} 0").expect("writing to a String");
    }
    for mode in ["--memory=arc", "--memory=gc"] {
        let out = super::run_source("ffi_width", &source, &["--run", "--quiet", mode]);
        assert_eq!(out.code, Some(0), "{}", out.stderr);
        assert_eq!(out.stdout, expected);
    }
}

fn scalar_round_trip(ty: &str, value: &str) -> String {
    format!(
        r#"
extern fn osprey_ffi_new_{ty}(n: int, value: {ty}) -> Ptr
extern fn osprey_ffi_read_{ty}(p: Ptr, i: int) -> Result<{ty}, string>
extern fn osprey_ffi_write_{ty}(p: Ptr, i: int, value: {ty}) -> bool
let p{ty} = osprey_ffi_new_{ty}(2, {value})
let w{ty} = osprey_ffi_write_{ty}(p{ty}, 1, {value})
let v{ty} = match osprey_ffi_read_{ty}(p{ty}, 1) {{
    Success {{ value }} => toString(value)
    Error {{ message }} => message
}}
print("${{w{ty}}} ${{v{ty}}} ${{osprey_ffi_free(p{ty})}}")
"#
    )
}

#[test]
fn checked_foreign_memory_refuses_invalid_signatures() {
    for (decl, reason) in [
        ("read_x(p: Ptr) -> int", "wrong signature"),
        ("new_x(n: int, value: string) -> Ptr", "cannot copy"),
        (
            "borrow_x(p: Ptr, n: int, i: int) -> Result<List<int>, string>",
            "cannot copy",
        ),
        ("write_x(p: Ptr, i: int, x: int) -> int", "wrong signature"),
    ] {
        let source = format!("extern fn osprey_ffi_{decl}\n");
        super::run_source("bad_memory", &source, &["--check"]).expect_rejected(&[reason]);
    }
}

// [BUILTIN-LIST-APPEND] [BUILTIN-LIST-CONCAT] Check every reconstructed
// byte and delay-line element against independent sequences (#619, #565).
#[test]
fn png_predictors_and_sliding_audio_preserve_every_sample() {
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    for ext in ["osp", "ospml"] {
        let file = fixtures.join(format!("pixel_rows_and_delay_line.{ext}"));
        for mode in ["--memory=arc", "--memory=gc"] {
            let out = super::run_file(&file, &["--run", "--quiet", mode]);
            assert_eq!(out.code, Some(0), "{}", out.stderr);
            let mut lines = out.stdout.lines();
            let pixels = (1..=129).flat_map(|row| (1..=65).map(move |col| (row * col) % 256));
            check_samples(lines.next(), pixels);
            check_samples(lines.next(), 4_800..28_800);
            check_samples(lines.next(), 0..24_000);
            assert_eq!(lines.next(), None);
        }
    }
}

fn check_samples(line: Option<&str>, expected: impl Iterator<Item = i32>) {
    let mut values = line.into_iter().flat_map(|row| row.split(','));
    for (index, value) in expected.enumerate() {
        assert_eq!(
            values.next(),
            Some(value.to_string().as_str()),
            "sample {index}"
        );
    }
    assert_eq!(values.next(), None);
}
