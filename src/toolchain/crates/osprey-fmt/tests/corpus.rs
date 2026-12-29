//! Whole-corpus formatter invariants.
//!
//! Every hand-written example, benchmark, and language test — both `.osp`
//! (Default) and `.ospml` (ML) — is run through the formatter and held to the
//! two guarantees the formatter promises: formatting is **idempotent** (a
//! second pass changes nothing) and **meaning-preserving** (the formatted text
//! reparses to the very same AST). Every corpus file must parse: silently
//! skipping one would leave a formatter regression outside this audit.
//!
//! Both halves are real only because a failed meaning-preservation guard is an
//! error (`osprey_fmt::DECLINED`) rather than the input returned verbatim —
//! until plan 0019 closed that, "declined to format" and "already formatted"
//! were the same observation here.

use std::fs;
use std::path::{Path, PathBuf};

use osprey_fmt::format_for_path;

fn repo_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..")
}

/// Plan 0019 measured the hand-written corpus under `examples` and
/// `benchmarks`; `tests` extends the same audit to the current language corpus.
fn corpus_roots() -> [PathBuf; 3] {
    let repo = repo_dir();
    [
        repo.join("src/osprey/examples"),
        repo.join("src/toolchain/benchmarks"),
        repo.join("src/osprey/tests"),
    ]
}

/// Every hand-written file with extension `ext`, sorted for stable failures.
fn sources(ext: &str) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for root in corpus_roots() {
        collect(&root, ext, &mut out);
    }
    out.sort();
    out
}

fn collect(dir: &Path, ext: &str, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_none_or(|name| name != "build") {
                collect(&path, ext, out);
            }
        } else if path.extension().is_some_and(|e| e == ext) {
            out.push(path);
        }
    }
}

/// Format every corpus source of one extension, collecting **every** file that
/// fails rather than stopping at the first: one run reports the whole blast
/// radius of a formatter regression. Returns `(processed, failures)`.
fn check_extension(ext: &str) -> (usize, Vec<String>) {
    let mut processed = 0;
    let mut failures = Vec::new();
    for path in sources(ext) {
        let display = path.display();
        let Ok(src) = fs::read_to_string(&path) else {
            failures.push(format!("{display}: unreadable"));
            continue;
        };
        processed += 1;
        let key = path.to_string_lossy();
        match format_for_path(&key, &src) {
            Err(errors) => failures.push(format!("{display}: format: {errors:?}")),
            Ok(once) => match format_for_path(&key, &once) {
                Err(errors) => failures.push(format!("{display}: re-format: {errors:?}")),
                Ok(twice) if twice != once => {
                    failures.push(format!("{display}: not idempotent"));
                }
                Ok(_) => {}
            },
        }
    }
    (processed, failures)
}

#[test]
fn default_corpus_formats_idempotently() {
    let (processed, failures) = check_extension("osp");
    assert!(processed > 0, "no .osp sources were processed");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn ml_corpus_formats_idempotently() {
    let paths = sources("ospml");
    for required in [
        "src/toolchain/benchmarks/cases/binarytrees/binarytrees.ospml",
        "src/osprey/examples/wasm/studio.ospml",
        "src/osprey/tests/core/collections/list_basics.test.ospml",
        "src/osprey/tests/core/feature_composition/feature_omnibus.test.ospml",
    ] {
        assert!(
            paths.iter().any(|path| path.ends_with(required)),
            "ML formatter corpus omitted {required}"
        );
    }
    let (processed, failures) = check_extension("ospml");
    assert!(processed > 0, "no .ospml sources were processed");
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn ml_clause_and_match_surface_forms_are_preserved() {
    let src = concat!(
        "type Choice = None | Some int\n",
        "value (Some n) = n\n",
        "value None = 0\n",
        "build n = Some (n + 1)\n",
        "ignore _ = 0\n",
        "recover n = n % 2 ?: -1\n",
        "explicit x = match x\n",
        "  Some n => n\n",
        "  None => 0\n",
        "multi () =\n",
        "  match ([\n",
        "1, 2\n",
        "])\n",
        "      [] => 0\n",
        "      _ => 1\n",
        "applyBody () = apply (\\n =>\n",
        "      doubled = n + n\n",
        "      doubled)\n",
        "(** A fenced example preserves its indentation.\n",
        "```osprey\n",
        "handler Arith\n",
        "    overflow _ _ _ wrapped => wrapped\n",
        "```\n",
        "*)\n",
        "documented () = 0\n",
    );
    let out = format_for_path("forms.ospml", src);
    assert!(out.is_ok(), "forms.ospml did not format: {out:?}");
    let out = out.unwrap_or_default();
    assert!(!out.is_empty(), "forms.ospml did not format");
    assert_ne!(out, src, "the irregular layout must be reformatted");
    assert!(
        out.contains("type Choice = None | Some int"),
        "union changed: {out}"
    );
    assert!(out.contains("value (Some n) = n"), "clause changed: {out}");
    assert!(
        out.contains("build n = Some (n + 1)"),
        "constructor changed: {out}"
    );
    assert!(out.contains("ignore _ = 0"), "wildcard changed: {out}");
    assert!(
        out.contains("recover n = n % 2 ?: -1"),
        "fallback changed: {out}"
    );
    assert!(out.contains("explicit x = match x"), "match changed: {out}");
    assert!(
        out.contains("\n    Some n => n\n"),
        "match layout changed: {out}"
    );
    assert!(
        out.contains("\n    match ([\n    1, 2\n    ])\n        [] => 0\n        _ => 1\n"),
        "the bracket continuation changed match indentation: {out}"
    );
    assert!(
        out.contains("\napplyBody () = apply (\\n =>\n    doubled = n + n\n    doubled)\n"),
        "the bracketed lambda lost its body layout: {out}"
    );
    assert!(
        out.contains("\nhandler Arith\n    overflow _ _ _ wrapped => wrapped\n"),
        "the doc example changed: {out}"
    );
    let twice = format_for_path("forms.ospml", &out).unwrap_or_default();
    assert_eq!(out, twice, "Plan 0019 forms are not idempotent");
}

/// Each path, its text and one that does not parse.
const OWN_FORMATTER: [(&str, &str, &str); 3] = [
    (
        "ledger.clj",
        ";; osprey: flavor=clojure\n(defn  twice\n      [n]\n  (* n   2)) ; doubles\n\n\n(println (twice 3))",
        "(defn twice [n] (* n 2)\n",
    ),
    (
        "ledger.dart",
        "int  twice(int n)   => n*2;\n\n\nvoid main() { print( twice(3) ); }",
        "void main() { print(3 }\n",
    ),
    (
        "ledger.ts",
        "// osprey: flavor=typescript\nconst  total   = 3;\n\n\nconsole.log( total );",
        "// osprey: flavor=typescript\nconst total = ;\n",
    ),
];

/// Clojure, Dart and TypeScript have formatters of their own, so a file keeps
/// every space of its layout. A file that does not parse is still refused.
#[test]
fn a_flavor_with_its_own_formatter_keeps_its_layout() {
    for (path, source, broken) in OWN_FORMATTER {
        assert_eq!(
            format_for_path(path, source),
            Ok(source.to_owned()),
            "{path}"
        );
        let refused = format_for_path(path, broken);
        assert!(
            refused.as_ref().is_err_and(|errors| !errors.is_empty()),
            "{path}: {refused:?}"
        );
    }
}
