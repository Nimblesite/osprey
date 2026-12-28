//! The CLI defaults to managed memory and rejects retired backend spellings.
use super::{osprey, temp_osp};

#[test]
fn an_omitted_memory_flag_links_the_gc_runtime() {
    // osp_gc_malloc is a shipped GC-only symbol (absent from ARC and ownership).
    let source = temp_osp(
        "managed_default",
        "extern fn osp_gc_malloc(size: int) -> int\nlet _ = osp_gc_malloc(8)\nprint(\"gc\")\n",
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
    std::fs::write(&source, "extern fn osp_mem_immortal(p: int) -> int\nextern fn osp_ownership_share(p: int) -> int\nextern fn osp_mem_scanned_alloc(size: int) -> int\nprint(1)\n").expect("lint fixture");
    for backend in ["gc", "arc", "ownership"] {
        let output = osprey()
            .arg(&source)
            .args(["--check", &format!("--memory={backend}")])
            .output()
            .expect("compiler");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(output.status.success(), "{stderr}");
        assert_eq!(
            stderr.contains("memory-gc-scanned-root"),
            backend == "gc",
            "{stderr}"
        );
        assert!(stderr.contains("memory-permanent-root"), "{stderr}");
        assert_eq!(
            stderr.contains("memory-manual-share"),
            backend == "ownership",
            "{stderr}"
        );
    }
    for (target, rule, expected) in [
        ("native", "memory-gc-scanned-root", true),
        ("wasm32", "memory-gc-scanned-root", false),
    ] {
        let output = osprey()
            .arg(&source)
            .args(["--check", &format!("--target={target}")])
            .output()
            .expect("compiler");
        let stderr = String::from_utf8_lossy(&output.stderr);
        // wasm32 links no C library, so it lints the externs and then refuses them.
        assert_eq!(output.status.success(), target == "native", "{stderr}");
        assert_eq!(
            stderr.contains("does not support foreign C import"),
            target == "wasm32",
            "{stderr}"
        );
        assert_eq!(stderr.contains(rule), expected, "{stderr}");
        assert!(!stderr.contains("memory-manual-share"), "{stderr}");
    }
    std::fs::remove_dir_all(dir).expect("remove fixture");
}

/// [MEM-LINT-SELECTION] Manifest defaults, explicit flags, and unrelated symbols.
#[test]
fn a_package_memory_setting_controls_linting_and_codegen() {
    let root = super::temp_dir("package_memory");
    let file = root.join("main.osp");
    std::fs::write(&file, "extern fn osp_mem_scanned_alloc(size: int) -> int\nfn bounded(text: string) = text + \"!\"\nfn grow(s: string) -> string = grow(s + \"!\")\nfn prefix(s: string) -> string = prefix(s: \"xy\" + s)\nfn reset(s: string) -> string = reset(s + \"\")\nfn guarded(s: string, stop: bool) -> string = if stop { s } else { guarded(s + \"!\", true) }\nprint(bounded(\"a\"))\n").expect("source");
    let manifest = root.join("osprey.toml");
    std::fs::write(
        &manifest,
        "[project]\nmemory = \"gc\"\n[lints]\nmemory-gc-scanned-root = \"deny\"\n",
    )
    .expect("manifest");
    for (flags, expected_success) in [
        (vec!["--check"], false),
        (vec!["--check", "--no-warnings"], false),
        (vec!["--check", "--memory=arc"], true),
    ] {
        let output = osprey().arg(&file).args(flags).output().expect("compiler");
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.success(), expected_success, "{stderr}");
        assert_eq!(
            stderr.contains("memory-gc-scanned-root"),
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
            format!("[project]\nmemory = \"arc\"\n[lints]\nmemory-permanent-root = \"{value}\"\n");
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

/// [FFI-OWNERSHIP] A program cannot declare what takes or frees the runtime's
/// memory, at top level or inside a module; the documented frees stay open.
#[test]
fn externs_that_own_runtime_memory_are_refused() {
    for name in [
        "fiber_release",
        "osp_retain",
        "osp_release",
        "osp_release_unique",
        "osp_gc_free",
        "osp_arc_free",
        "osp_ownership_free",
        "osp_mem_scanned_free",
        "osprey_list_append_of",
        "osprey_list_prepend_of",
        "osprey_list_append_take",
        "osprey_list_prepend_take",
        "osprey_list_append_take_owned",
        "osprey_list_append_take_owned_cursor",
        "osprey_list_prepend_take_owned",
        "osprey_list_drop_take_owned",
        "osprey_list_concat_take_owned",
        "osprey_list_builder_push_of",
        "osprey_map_builder_put_of",
        "osprey_map_set_of",
        "osprey_gpu_finalize",
        "osprey_map_set_take",
    ] {
        for text in [
            format!("extern fn {name}(p: int) -> int\nprint(1)\n"),
            format!("module Sneaky {{\n    extern fn {name}(p: int) -> int\n}}\nprint(1)\n"),
        ] {
            let source = temp_osp("owned_extern", &text);
            let out = super::finish(osprey().arg(source).args(["--check"]));
            assert_ne!(out.code, Some(0), "accepted {name}");
            assert!(
                out.stderr
                    .contains(&format!("The function `{name}` takes or frees memory")),
                "{}",
                out.stderr
            );
        }
    }
    for name in ["osprey_ffi_free", "json_free", "http_response_free", "free"] {
        let source = temp_osp(
            "open_free",
            &format!("extern fn {name}(p: int) -> int\nprint(1)\n"),
        );
        let out = super::finish(osprey().arg(source).args(["--check"]));
        assert_eq!(out.code, Some(0), "{name}: {}", out.stderr);
    }
}

/// The programs that read freed memory under ARC while a list or a map could be
/// given up through an `extern` [FFI-OWNERSHIP]: `ys` printed a neighbour's text.
#[test]
fn a_list_or_map_cannot_be_given_up_through_an_extern() {
    for (name, text) in [
        ("osprey_list_prepend_take", "extern fn osprey_list_prepend_take(xs: List<string>, v: string, em: int) -> List<string>\nfn made(n: int) -> List<string> = [\"first ${toString(n)}\", \"second ${toString(n)}\"]\nlet xs = made(1)\nlet ys = osprey_list_prepend_take(xs, \"third ${toString(5)}\", 1)\nlet zs = made(7)\nprint(\"${xs} ${ys} ${zs}\")\n"),
        ("osprey_map_set_take", "extern fn osprey_map_set_take(m: Map<string, int>, k: string, v: int, em: int) -> Map<string, int>\nfn made(n: int) -> Map<string, int> = {\"a${toString(n)}\": n}\nlet xs = made(1)\nlet ys = osprey_map_set_take(xs, \"third\", 5, 0)\nlet zs = made(7)\nprint(\"${mapKeys(xs)} ${mapKeys(ys)} ${mapKeys(zs)}\")\n"),
    ] {
        let source = temp_osp("given_up", text);
        for memory in ["gc", "arc"] {
            let out = super::finish(osprey().arg(&source).args(["--run", "--quiet", &format!("--memory={memory}")]));
            assert_ne!(out.code, Some(0), "{name}/{memory}: {}", out.stdout);
            assert_eq!(out.stdout, "", "{name}/{memory}");
            assert!(out.stderr.contains(&format!("The function `{name}` takes or frees memory")), "{}", out.stderr);
        }
    }
}

const FFI_READ_ERR: &str = "Cannot read this C element. Check the pointer, type, count and index.";

// [FFI-CHECKED-MEMORY] A C out parameter, exact bound errors, UAF/double-free
// refusal, and records sharing a pointer field (#798).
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
let ERR = "Cannot read this C element. Check the pointer, type, count and index."
fn show(r: Result<Capture, string>) = match r {
    Success { value: c } => "${c.id}:${c.pattern}:${c.count}:${osprey_ffi_is_null(c.data)}"
    Error { message } => if message == ERR { "exact-err" } else { "wrong:${message}" }
}
let nil = osprey_ffi_null()
let cell = osprey_ffi_new_offset(1, 0)
let badZero = osprey_ffi_new_capture(0, Capture { id: 0, pattern: 0, count: 0, data: nil })
let badNeg = osprey_ffi_new_capture(-5, Capture { id: 0, pattern: 0, count: 0, data: nil })
let badOvf = osprey_ffi_new_capture(4611686018427387904, Capture { id: 0, pattern: 0, count: 0, data: nil })
let _filled = memset(cell, 1, 4)
let offset = osprey_ffi_read_offset(cell, 0) ?: 0
let first = Capture { id: offset, pattern: 9, count: 3, data: nil }
let second = Capture { id: 7, pattern: 65535, count: 4, data: cell }
let items = osprey_ffi_new_capture(2, first)
let ok = osprey_ffi_write_capture(items, 1, second)
let badEnd = osprey_ffi_write_capture(items, 2, second)
let badNegW = osprey_ffi_write_capture(items, -1, second)
let badStrideW = osprey_ffi_write_capture(cell, 0, second)
// [FFI-CHECKED-MEMORY] read copies an element out; borrow copies one from a
// live array whose count the caller states, and may narrow it.
let copies = "${show(osprey_ffi_read_capture(items, 0))} ${show(osprey_ffi_read_capture(items, 1))} ${show(osprey_ffi_borrow_capture(items, 2, 1))} ${show(osprey_ffi_borrow_capture(items, 1, 0))}"
// A refused write returns false and leaves the array unchanged.
let unchanged = "${show(osprey_ffi_read_capture(items, 0))}|${show(osprey_ffi_read_capture(items, 1))}"
// A negative index, an index at or beyond the count, a null address, an
// unrepresentable span and a bound enlarging the allocation each fail.
let reads = "${show(osprey_ffi_read_capture(items, -1))} ${show(osprey_ffi_read_capture(items, 2))} ${show(osprey_ffi_read_capture(items, 9223372036854775807))} ${show(osprey_ffi_read_capture(nil, 0))}"
let borrows = "${show(osprey_ffi_borrow_capture(items, 1, 1))} ${show(osprey_ffi_borrow_capture(items, 2, -1))} ${show(osprey_ffi_borrow_capture(items, 0, 0))} ${show(osprey_ffi_borrow_capture(items, 4611686018427387904, 0))} ${show(osprey_ffi_borrow_capture(items, 3, 0))}"
// A whole record replaces an element and reads back exactly; its copied
// pointer field still borrows `cell`, whose value reads through it.
let replaced = osprey_ffi_write_capture(items, 0, second)
let pointee = match osprey_ffi_read_capture(items, 0) {
    Success { value: c } => osprey_ffi_read_offset(c.data, 0) ?: 0
    Error { message: _ } => 0
}
print("${copies} ${unchanged}")
print("${reads} ${borrows}")
print("${replaced} ${show(osprey_ffi_read_capture(items, 0))} ${pointee}")
let fItems = osprey_ffi_free(items)
let uafRead = show(osprey_ffi_read_capture(items, 0))
let uafWrite = osprey_ffi_write_capture(items, 0, second)
let dblFree = osprey_ffi_free(items)
print("${ok} ${badEnd} ${badNegW} ${badStrideW} ${osprey_ffi_is_null(badZero)} ${osprey_ffi_is_null(badNeg)} ${osprey_ffi_is_null(badOvf)}")
print("${show(osprey_ffi_borrow_capture(nil, 1, 0))} ${show(osprey_ffi_read_capture(cell, 0))} ${fItems} ${uafRead} ${uafWrite} ${dblFree} ${osprey_ffi_free(cell)} ${osprey_ffi_free(nil)}")
"#,
    );
    let expected = concat!(
        "16843009:9:3:1 7:65535:4:0 7:65535:4:0 16843009:9:3:1 16843009:9:3:1|7:65535:4:0\n",
        "exact-err exact-err exact-err exact-err exact-err exact-err exact-err exact-err exact-err\n",
        "true 7:65535:4:0 16843009\n",
        "true false false false 1 1 1\n",
        "exact-err exact-err 0 exact-err false -1 0 0\n",
    );
    for mode in ["--memory=arc", "--memory=gc"] {
        let mut cmd = osprey();
        let _ = cmd.arg(&source).args(["--run", "--quiet", mode]);
        if mode == "--memory=arc" {
            let _ = cmd.env("OSPREY_ARC_DEBUG", "1");
        }
        let out = super::finish(&mut cmd);
        assert_eq!(out.code, Some(0), "{}", out.stderr);
        assert_eq!(out.stdout, expected, "{mode}");
        if mode == "--memory=arc" {
            assert!(
                out.stderr.contains("[osp-arc] exit: 0 live objects,"),
                "ARC leak in ffi_memory:\n{}",
                out.stderr
            );
        }
    }
}

// [FFI-NUMERIC-WIDTH] Cross the real target ABI at all scalar widths with both
// min/max extremes, multi-element indexing, OOB refusals, and ARC zero-leak checks.
#[test]
fn checked_foreign_scalar_widths() {
    use std::fmt::Write as _;
    let mut source = format!(
        "extern fn osprey_ffi_free(p: Ptr) -> int\nlet ERR = \"{FFI_READ_ERR}\"\n\
         fn chkErr(msg: string) = if msg == ERR {{ \"exact-err\" }} else {{ \"bad:\" + msg }}\n"
    );
    let mut expected = String::new();
    for (ty, lo, hi) in [
        ("int8", "-128", "127"),
        ("int16", "-32768", "32767"),
        ("int32", "-2147483648", "2147483647"),
        ("int", "-9000000000000000000", "9000000000000000000"),
        ("uint8", "0", "255"),
        ("uint16", "0", "65535"),
        ("uint32", "0", "4294967295"),
        ("float16", "-1.5", "2.5"),
        ("float32", "-123.25", "456.75"),
        ("float", "-234.5", "9876.25"),
        ("bool", "false", "true"),
    ] {
        source.push_str(&scalar_round_trip(ty, lo, hi));
        writeln!(
            expected,
            "true false false {lo} {hi} {hi} exact-err exact-err exact-err 0 -1"
        )
        .expect("writing to a String");
    }
    for mode in ["--memory=arc", "--memory=gc"] {
        let out = super::run_source("ffi_width", &source, &["--run", "--quiet", mode]);
        assert_eq!(out.code, Some(0), "{}", out.stderr);
        assert_eq!(out.stdout, expected, "{mode}");
    }
}

fn scalar_round_trip(ty: &str, lo: &str, hi: &str) -> String {
    format!(
        r#"
extern fn osprey_ffi_new_{ty}(n: int, value: {ty}) -> Ptr
extern fn osprey_ffi_read_{ty}(p: Ptr, i: int) -> Result<{ty}, string>
extern fn osprey_ffi_write_{ty}(p: Ptr, i: int, value: {ty}) -> bool
extern fn osprey_ffi_borrow_{ty}(p: Ptr, n: int, i: int) -> Result<{ty}, string>
let p{ty} = osprey_ffi_new_{ty}(2, {lo})
let w{ty} = osprey_ffi_write_{ty}(p{ty}, 1, {hi})
let wOob{ty} = osprey_ffi_write_{ty}(p{ty}, 2, {hi})
let wNeg{ty} = osprey_ffi_write_{ty}(p{ty}, -1, {hi})
let v0{ty} = match osprey_ffi_read_{ty}(p{ty}, 0) {{ Success {{ value }} => toString(value) Error {{ message }} => message }}
let v1{ty} = match osprey_ffi_read_{ty}(p{ty}, 1) {{ Success {{ value }} => toString(value) Error {{ message }} => message }}
let b1{ty} = match osprey_ffi_borrow_{ty}(p{ty}, 2, 1) {{ Success {{ value }} => toString(value) Error {{ message }} => message }}
let eHi{ty} = match osprey_ffi_read_{ty}(p{ty}, 2) {{ Success {{ value: _ }} => "ok" Error {{ message }} => chkErr(message) }}
let eNeg{ty} = match osprey_ffi_read_{ty}(p{ty}, -1) {{ Success {{ value: _ }} => "ok" Error {{ message }} => chkErr(message) }}
let eEnl{ty} = match osprey_ffi_borrow_{ty}(p{ty}, 3, 0) {{ Success {{ value: _ }} => "ok" Error {{ message }} => chkErr(message) }}
print("${{w{ty}}} ${{wOob{ty}}} ${{wNeg{ty}}} ${{v0{ty}}} ${{v1{ty}}} ${{b1{ty}}} ${{eHi{ty}}} ${{eNeg{ty}}} ${{eEnl{ty}}} ${{osprey_ffi_free(p{ty})}} ${{osprey_ffi_free(p{ty})}}")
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
    let mut inflated: Vec<i32> = (0..40).collect();
    for _ in 0..70 {
        let prev = inflated.iter().rev().nth(32).copied();
        inflated.extend(prev);
    }
    assert_eq!(inflated.len(), 110, "every predicted byte was found");
    let packed: Vec<i32> = inflated
        .as_chunks::<2>()
        .0
        .iter()
        .map(|[low, high]| low + high * 256)
        .collect();
    for ext in ["osp", "ospml"] {
        let file = fixtures.join(format!("pixel_rows_and_delay_line.{ext}"));
        for mode in ["--memory=arc", "--memory=gc"] {
            let mut cmd = osprey();
            let _ = cmd.arg(&file).args(["--run", "--quiet", mode]);
            if mode == "--memory=arc" {
                let _ = cmd.env("OSPREY_ARC_DEBUG", "1");
            }
            let out = super::finish(&mut cmd);
            assert_eq!(out.code, Some(0), "{ext} {mode} stderr:\n{}", out.stderr);
            if mode == "--memory=arc" {
                assert!(
                    out.stderr.contains("[osp-arc] exit: 0 live objects,"),
                    "ARC leak in {ext}:\n{}",
                    out.stderr
                );
            }
            let mut lines = out.stdout.lines();
            let pixels = (1..=129).flat_map(|row| (1..=65).map(move |col| (row * col) % 256));
            check_samples(lines.next(), pixels);
            check_samples(lines.next(), 4_800..28_800);
            check_samples(lines.next(), 0..24_000);
            check_samples(lines.next(), inflated.iter().copied());
            check_samples(lines.next(), packed.iter().copied());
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
