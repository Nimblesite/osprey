//! The CLI defaults to managed memory and rejects retired backend spellings.
use super::{osprey, temp_osp};

#[test]
fn an_omitted_memory_flag_links_the_gc_runtime() {
    let source = temp_osp(
        "managed_default",
        "extern fn osp_gc_collections() -> int\nprint(osp_gc_collections())\n",
    );
    let output = osprey()
        .arg(source)
        .args(["--run", "--quiet"])
        .output()
        .expect("run compiler");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"0\n");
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
    let output = osprey()
        .arg(&file)
        .args(["--run", "--quiet"])
        .output()
        .expect("run package witness");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"true\n");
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
