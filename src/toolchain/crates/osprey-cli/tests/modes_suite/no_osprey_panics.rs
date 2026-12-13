//! Osprey has no panic, abort or exit ([FAILURE-EXPLICIT]): no package or example
//! may bind a native function that ends the program in place of returning an
//! error. Every Osprey source under `src/osprey/packages/` and `src/osprey/examples/` is scanned for an
//! `extern` (Default and ML) or `@extern` (Python flavor) declaration of one.

use std::path::{Path, PathBuf};

const ROOTS: [&str; 2] = ["src/osprey/packages", "src/osprey/examples"];
const SOURCE_EXTENSIONS: [&str; 3] = ["osp", "ospml", "py"];
const SKIPPED_DIRECTORIES: [&str; 6] = [
    ".osprey",
    ".deslop",
    "node_modules",
    "target",
    "__pycache__",
    ".git",
];
const ENDING_NAMES: [&str; 4] = ["abort", "exit", "_exit", "quick_exit"];

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..")
}

struct ScanSpec<'a> {
    roots: &'a [&'a str],
    extra_skip: &'a [&'a str],
    extensions: &'a [&'a str],
    include_file: fn(&str) -> bool,
    min_files: usize,
    scan: fn(&Path, &str) -> Vec<String>,
    banner: &'a str,
}

fn collect_sources(
    dir: &Path,
    spec: &ScanSpec<'_>,
    found: &mut Vec<PathBuf>,
) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let path = entry?.path();
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        if path.is_dir() && !SKIPPED_DIRECTORIES.contains(&name) && !spec.extra_skip.contains(&name)
        {
            collect_sources(&path, spec, found)?;
        } else if path.is_file()
            && (spec.include_file)(name)
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| spec.extensions.contains(&e))
        {
            found.push(path);
        }
    }
    Ok(())
}

fn assert_no_violations(spec: &ScanSpec<'_>) -> std::io::Result<()> {
    let mut found = Vec::new();
    for root in spec.roots {
        collect_sources(&repository().join(root), spec, &mut found)?;
    }
    let mut violations = Vec::new();
    for path in &found {
        violations.extend((spec.scan)(path, &std::fs::read_to_string(path)?));
    }
    assert!(
        found.len() > spec.min_files,
        "scanned only {} files",
        found.len()
    );
    assert!(
        violations.is_empty(),
        "{}:\n{}",
        spec.banner,
        violations.join("\n")
    );
    Ok(())
}

/// The name an extern line declares: `extern fn name(`, `extern name ->` or, after
/// a Python `@extern` line, `def name(`.
fn declared_name(line: &str) -> Option<&str> {
    let rest = line.trim_start();
    let rest = rest
        .strip_prefix("extern fn ")
        .or_else(|| rest.strip_prefix("extern "))
        .or_else(|| rest.strip_prefix("def "))?;
    rest.split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .next()
}

fn ends_the_program(name: &str) -> bool {
    name.contains("panic") || ENDING_NAMES.contains(&name)
}

/// Every `file:line name` that binds a program-ending native function.
fn bindings(path: &Path, text: &str) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    lines
        .iter()
        .enumerate()
        .filter(|(i, line)| {
            let python_extern = i
                .checked_sub(1)
                .and_then(|previous| lines.get(previous))
                .is_some_and(|previous| previous.trim() == "@extern");
            line.trim_start().starts_with("extern") || python_extern
        })
        .filter_map(|(i, line)| {
            declared_name(line)
                .filter(|n| ends_the_program(n))
                .map(|n| format!("{}:{} {n}", path.display(), i + 1))
        })
        .collect()
}

#[test]
fn no_package_or_example_binds_a_native_panic_abort_or_exit() -> std::io::Result<()> {
    assert_no_violations(&ScanSpec {
        roots: &ROOTS,
        extra_skip: &[],
        extensions: &SOURCE_EXTENSIONS,
        include_file: |_| true,
        min_files: 100,
        scan: bindings,
        banner: "Osprey code may not panic, abort or exit",
    })
}

#[test]
fn the_scan_recognises_every_flavor_of_binding() {
    let path = Path::new("probe");
    assert_eq!(
        bindings(path, "extern fn osprey_gpu_panic(message: string) -> int").len(),
        1
    );
    assert_eq!(bindings(path, "extern abort -> int").len(), 1);
    assert_eq!(
        bindings(
            path,
            "@extern\ndef osprey_tensor_panic(message: str) -> str: ..."
        )
        .len(),
        1
    );
    assert_eq!(
        bindings(
            path,
            "extern fn puts(text: string) -> int\ndef exit_code(x): ..."
        )
        .len(),
        0
    );
}

const RUNTIME_ROOT: &str = "src/toolchain/compiler/runtime";
const RUNTIME_EXTENSIONS: [&str; 2] = ["c", "h"];
const RUNTIME_BANNED_CALLS: [&str; 2] = ["abort", "exit"];

fn is_shipped_runtime_file(name: &str) -> bool {
    !(name.starts_with("test_") || name.contains("_tests.") || name.contains("tests_"))
}

/// Advance past comments/strings on one C line, returning only live C tokens.
fn strip_c_comments_and_strings(line: &str, in_block: &mut bool) -> String {
    let bytes = line.as_bytes();
    let (mut out, mut i, mut in_str) = (String::with_capacity(line.len()), 0, false);
    while let Some(&b) = bytes.get(i) {
        let next = bytes.get(i + 1).copied();
        if *in_block {
            let ended = b == b'*' && next == Some(b'/');
            *in_block = !ended;
            i += if ended { 2 } else { 1 };
        } else if in_str {
            i += if b == b'\\' { 2 } else { 1 };
            in_str = b != b'"';
        } else if b == b'/' && next == Some(b'/') {
            break;
        } else if b == b'/' && next == Some(b'*') {
            *in_block = true;
            i += 2;
        } else {
            in_str = b == b'"';
            out.push(if in_str { ' ' } else { char::from(b) });
            i += 1;
        }
    }
    out
}

fn is_ident_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

fn banned_c_call(code: &str) -> Option<&'static str> {
    let bytes = code.as_bytes();
    for &callee in &RUNTIME_BANNED_CALLS {
        for (start, _) in code.match_indices(callee) {
            let before_ok = start
                .checked_sub(1)
                .and_then(|idx| bytes.get(idx))
                .is_none_or(|&b| !is_ident_byte(b));
            let after_call = code
                .get(start + callee.len()..)
                .is_some_and(|rest| rest.trim_start().starts_with('('));
            if before_ok && after_call {
                return Some(callee);
            }
        }
    }
    None
}

fn update_symbolic_stack(directive: &str, stack: &mut Vec<bool>) {
    if directive.starts_with("ifdef OSP_SYMBOLIC")
        || directive.starts_with("if defined(OSP_SYMBOLIC)")
    {
        stack.push(true);
    } else if directive.starts_with("if") {
        stack.push(false);
    } else if directive.starts_with("else") || directive.starts_with("elif") {
        if let Some(top) = stack.last_mut() {
            *top = false;
        }
    } else if directive.starts_with("endif") {
        let _ = stack.pop();
    }
}

/// Every non-symbolic C runtime call to `abort(...)` or `exit(...)`.
/// `#ifdef OSP_SYMBOLIC` guards KLEE's modeled stop and is permitted; its `#else` is not.
fn runtime_abort_or_exit_calls(path: &Path, text: &str) -> Vec<String> {
    let (mut violations, mut in_block, mut symbolic_stack) = (Vec::new(), false, Vec::new());
    for (idx, raw) in text.lines().enumerate() {
        let code = strip_c_comments_and_strings(raw, &mut in_block);
        if let Some(directive) = code.trim_start().strip_prefix('#').map(str::trim_start) {
            update_symbolic_stack(directive, &mut symbolic_stack);
        } else if !symbolic_stack.iter().any(|&s| s)
            && let Some(callee) = banned_c_call(&code)
        {
            violations.push(format!("{}:{} {callee}()", path.display(), idx + 1));
        }
    }
    violations
}

/// No shipped non-symbolic C runtime unit may call `abort()` or `exit()`
/// ([FAILURE-EXPLICIT]): allocation refusals route through `osp_memory_refusal_stop`
/// and internal invariants through `osp_invariant_stop`, leaving WASI archives free
/// of `abort` imports and keeping KLEE's symbolic stops strictly inside `#ifdef OSP_SYMBOLIC`.
#[test]
fn no_non_symbolic_runtime_c_source_calls_abort_or_exit() -> std::io::Result<()> {
    assert_no_violations(&ScanSpec {
        roots: &[RUNTIME_ROOT],
        extra_skip: &["klee"],
        extensions: &RUNTIME_EXTENSIONS,
        include_file: is_shipped_runtime_file,
        min_files: 50,
        scan: runtime_abort_or_exit_calls,
        banner: "non-symbolic C runtime sources may not call abort() or exit()",
    })
}

#[test]
fn the_runtime_scan_tracks_symbolic_guards_and_distinguishes_exit_names() {
    let path = Path::new("probe.c");
    assert_eq!(runtime_abort_or_exit_calls(path, "abort();").len(), 1);
    assert_eq!(runtime_abort_or_exit_calls(path, "exit(1);").len(), 1);
    assert_eq!(
        runtime_abort_or_exit_calls(
            path,
            "#ifdef OSP_SYMBOLIC\n  abort();\n#else\n  abort();\n#endif\n"
        )
        .len(),
        1
    );
    assert_eq!(
        runtime_abort_or_exit_calls(
            path,
            "#ifdef OSP_SYMBOLIC\n  abort();\n#else\n  _Exit(71);\n#endif\n\
             _exit(127);\npthread_exit(NULL);\n// abort(); exit(1);\nputs(\"abort()\");\n"
        )
        .len(),
        0
    );
}
