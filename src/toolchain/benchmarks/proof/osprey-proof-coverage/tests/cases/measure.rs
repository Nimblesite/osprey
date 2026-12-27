//! [PROOF-COVERAGE] `proof-coverage` end to end over fixture repositories:
//! which C, IR and Rust functions count as verified, and how many lines each is.

use super::common::{field, fixture, function, functions, json, picked, run, MEASURE};

pub(crate) const PROOF_MK: &str = "_test_fixture:\n\tbash scripts/proof/rt-gate.sh \"$(abspath $(BIN))\"\n\tbash scripts/proof/prog-gate.sh \"$(abspath $(BIN))\"\n\tbash scripts/proof/model-gate.sh\n";

const RT_GATE: &str = r#"root=$(cd "$(dirname "$0")/../.." && pwd)
out="$root/target/proof/rt-gate"
runtime="$root/lib/rt"
"$cc" -S -emit-llvm -O2 -fno-inline -I "$runtime" "$runtime/core.c" -o "$out/runtime.ll"
"$mlir_bin/llvm-extract" -S --func=add_one --func=via_helper --func=in_header --func=unnamed "$out/runtime.ll" \
  | sed -E 's/x//' > "$out/emitted.ll"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedCore --allow-declared > "$dir/EmittedCore.lean"
prove_module() { LEAN_PATH="$1:$lean_path" lean -DwarningAsError=true -o "$1/CoreProofs.olean" CoreProofs.lean; }
translate "$out/emitted.ll" "$out/emitted"
"#;

const UNRUN_GATE: &str = r#"runtime="$root/lib/rt"
"$cc" -S -emit-llvm "$runtime/core.c" -o "$out/runtime.ll"
"$mlir_bin/llvm-extract" -S --func=lonely "$out/runtime.ll"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedLonely --allow-declared > "$dir/EmittedLonely.lean"
prove_module() { lean -o "$1/LonelyProofs.olean" LonelyProofs.lean; }
"#;

const PROG_GATE: &str = r#"program="$root/progs/demo.osp"
out="$root/target/proof/prog-gate"
"$1" "$program" --llvm --memory=arc > "$out/emitted.ll"
  "$out/ir_lean" "$dir/emitted.mlir" EmittedDemo 'grow$mono' pick > "$dir/EmittedDemo.lean"
prove_module() { LEAN_PATH="$1:$lean_path" lean -o "$1/$2.olean" "$2.lean"; }
translate "$out/emitted.ll" "$out/emitted"
prove_module "$out/emitted" DemoProofs
"#;

const MODEL_GATE: &str = "lake build DemoModel\nexport_and_replay DemoModel demo_holds none\n";

const CORE_PROOFS: &str = "import LlvmSubset
/-- `run` of a function through a helper. -/
def helper (n : Int) := run EmittedCore.«via_helper» [.int n]
/-- A doc comment naming «unnamed» proves nothing. -/
def unusedHelper := run EmittedCore.«unnamed» []

theorem add_one_ok : run EmittedCore.«add_one» [.int 1] = .ok 2 := by rfl
@[simp] theorem helper_ok : helper 3 = .ok 4 := by
  rfl
theorem add_one_every (n : Int) (h : IsInt n) : run EmittedCore.«add_one» [.int n] = .ok (n + 1) := by rfl
private theorem header_ok :
    run EmittedCore.«in_header» [] = .ok 0 := by rfl
";

const LONELY_PROOFS: &str = "theorem lonely_ok : run EmittedLonely.«lonely» [] = .ok 0 := by rfl\n";

const DEMO_PROOFS: &str = "theorem grows : runFn EmittedDemo.«grow(ptr,i64)» [] = 1 := rfl
theorem picks : run EmittedDemo.«pick$mono7» [] = 2 := rfl
theorem stray : run EmittedDemo.«growth» [] = 3 := rfl
theorem refused : run EmittedDemo.«grow$mono5» [] = 4 := rfl
";

const CORE_C: &str = r#"#include "inc.h"
#include <stdio.h>
/* a comment { with braces } */
static const int table[] = { 1, 2, 3 };
struct point { int x; int y; };
#define TWICE(x) ((x) * 2)
#define MAKE_GETTER(name) \
  static int get_##name(void) { \
    return name; \
  }
int add_one(int n) {
  // a { brace in a comment
  const char *s = "}{\"";
  char c = '{';
  return n + 1;
}

__attribute__((constructor)) static void boot(void) {
  return;
}

static int via_helper(int n)
{
  return add_one(n);
}

int lonely(void) { return 0; }
int unnamed(void) { return 1; }
static int (*pick_op(void))(int) { return 0; }
void noreturn_like(void) OSP_NORETURN {
  for (;;) {}
}
"#;

const INC_H: &str =
    "static inline int in_header(void) { return 0; }\nint header_unrequested(void) { return 2; }\n";
const OTHER_H: &str = "static inline int in_header(void) {\n  return 9;\n}\n";
const EXTRA_C: &str = "int add_one(int n) { return n; }\n";
const CORE_TESTS_C: &str = "int add_one_test(void) { return 1; }\n";

/// What the proof guard says of the fixture's proofs [PROOF-COVERAGE-KINDS].
pub(crate) const GUARD_MANIFEST: &str = "src/toolchain/benchmarks/proof/tools/CoreProofs.lean | proves-ir | scripts/proof/rt-gate.sh | _test_fixture
src/toolchain/benchmarks/proof/tools/DemoProofs.lean | proves-ir | scripts/proof/prog-gate.sh | _test_fixture
";

/// What the guard answered for each theorem in its own proof run [PROOF-GUARD-KIND].
pub(crate) const CORE_ANSWER: &str = "shipped\tEmittedCore
about\tadd_one_ok\tEmittedCore.add_one
about\tadd_one_every\tEmittedCore.add_one
about\thelper_ok\tEmittedCore.via_helper
about\theader_ok\tEmittedCore.in_header
";
const DEMO_ANSWER: &str = "shipped\tEmittedDemo\nabout\tpicks\tEmittedDemo.pick$mono7\n";

pub(crate) fn c_repo() -> std::path::PathBuf {
    fixture(&[
        ("scripts/make/proof.mk", PROOF_MK),
        ("scripts/proof/proof-guard/manifest.txt", GUARD_MANIFEST),
        ("target/proof/lemmas/CoreProofs.answer", CORE_ANSWER),
        ("target/proof/lemmas/DemoProofs.answer", DEMO_ANSWER),
        ("scripts/proof/rt-gate.sh", RT_GATE),
        ("scripts/proof/unrun.sh", UNRUN_GATE),
        ("scripts/proof/prog-gate.sh", PROG_GATE),
        ("scripts/proof/model-gate.sh", MODEL_GATE),
        (
            "src/toolchain/benchmarks/proof/tools/CoreProofs.lean",
            CORE_PROOFS,
        ),
        (
            "src/toolchain/benchmarks/proof/tools/LonelyProofs.lean",
            LONELY_PROOFS,
        ),
        (
            "src/toolchain/benchmarks/proof/tools/DemoProofs.lean",
            DEMO_PROOFS,
        ),
        ("lib/rt/core.c", CORE_C),
        ("lib/rt/inc.h", INC_H),
        ("lib/rt/other.h", OTHER_H),
        ("lib/rt/extra.c", EXTRA_C),
        ("lib/rt/core_tests.c", CORE_TESTS_C),
        ("lib/rt/notes.txt", "int not_code(void) { return 0; }\n"),
    ])
}

#[test]
fn c_library_counts_gate_extracted_functions_that_a_theorem_reaches() {
    let repo = c_repo();
    let report = json(&run(MEASURE, &repo, &["c", "lib/rt"]));
    assert_eq!(field(&report, "unit"), "lib/rt");
    assert_eq!(field(&report, "kind"), "c");
    let gate = vec!["rt-gate".to_owned()];
    // Settled for every input; `in_header` takes none, so its one run is all of them.
    assert_eq!(
        function(&report, "add_one"),
        (5, gate.clone()),
        "comment line is not code; the signature is"
    );
    assert_eq!(
        function(&report, "via_helper"),
        (4, Vec::new()),
        "a brace on its own line still counts from the signature, and its theorem runs one input"
    );
    assert_eq!(
        picked(&report),
        [("via_helper".to_owned(), gate.clone())],
        "a proof for an input somebody picked is kept apart"
    );
    let in_header: Vec<_> = functions(&report)
        .into_iter()
        .filter(|(n, _, _)| n == "in_header")
        .collect();
    assert_eq!(in_header.len(), 2, "inc.h and other.h each define one");
    assert_eq!(
        in_header.first().map(|f| f.2.clone()),
        Some(gate),
        "inc.h is included by the compiled file"
    );
    assert_eq!(
        in_header.get(1).map(|f| f.2.clone()),
        Some(Vec::new()),
        "other.h is not included, so its copy is not proved"
    );
    // Extracted but only named in an unused def or a doc comment.
    assert_eq!(function(&report, "unnamed"), (1, Vec::new()));
    // Extracted by a gate CI never runs.
    assert_eq!(function(&report, "lonely"), (1, Vec::new()));
    assert_eq!(
        function(&report, "boot"),
        (3, Vec::new()),
        "an attribute before the signature does not hide it"
    );
    assert_eq!(
        function(&report, "pick_op"),
        (1, Vec::new()),
        "a function returning a function pointer"
    );
    assert_eq!(
        function(&report, "noreturn_like"),
        (3, Vec::new()),
        "an attribute macro after the parameters"
    );
    assert_eq!(
        function(&report, "#define MAKE_GETTER"),
        (4, Vec::new()),
        "macro bodies are code"
    );
    assert_eq!(function(&report, "header_unrequested"), (1, Vec::new()));
    let names: Vec<String> = functions(&report).into_iter().map(|f| f.0).collect();
    for absent in [
        "TWICE",
        "#define TWICE",
        "table",
        "point",
        "add_one_test",
        "not_code",
        "get_",
    ] {
        assert!(
            !names.iter().any(|n| n == absent),
            "{absent} is not a function: {names:?}"
        );
    }
    let extra = functions(&report)
        .into_iter()
        .filter(|(n, _, _)| n == "add_one")
        .count();
    assert_eq!(
        extra, 2,
        "extra.c's add_one is counted, unproved: {names:?}"
    );
    assert_eq!(field(&report, "verified_lines"), 5 + 1);
    assert_eq!(
        field(&report, "total_lines"),
        functions(&report).iter().map(|f| f.1).sum::<u64>()
    );
    let points = 6 * 10_000 / field(&report, "total_lines").as_u64().unwrap_or(1);
    assert_eq!(field(&report, "basis_points"), points);
}

#[test]
fn c_library_errors_are_reported_not_hidden() {
    let repo = c_repo();
    let missing = run(MEASURE, &repo, &["c", "lib/nowhere"]);
    assert_eq!(missing.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("lib/nowhere"));
    let broken = fixture(&[
        ("scripts/make/proof.mk", "\tbash scripts/proof/two.sh\n"),
        ("scripts/proof/two.sh", "runtime=\"$root/lib\"\ncc -emit-llvm \"$runtime/a.c\"\ncc -emit-llvm \"$runtime/b.c\"\nllvm-extract --func=f\n  \"$out/ir_lean\" \"$dir/emitted.mlir\" M > x\n"),
        ("lib/a.c", "int f(void) { return 0; }\n"),
    ]);
    let refused = run(MEASURE, &broken, &["c", "lib"]);
    assert_eq!(refused.status.code(), Some(2));
    let message = String::from_utf8_lossy(&refused.stderr);
    assert!(
        message.contains("two.sh") && message.contains("2 compiled runtime files"),
        "{message}"
    );
    let no_proof = fixture(&[
        ("scripts/make/proof.mk", "\tbash scripts/proof/bare.sh\n"),
        ("scripts/proof/bare.sh", "program=\"$root/p.osp\"\n\"$1\" \"$program\" --llvm --memory=gc > x\n  \"$out/ir_lean\" \"$dir/emitted.mlir\" M f > x\n"),
        ("lib/a.c", "int f(void) { return 0; }\n"),
    ]);
    let unproved = run(MEASURE, &no_proof, &["c", "lib"]);
    assert!(String::from_utf8_lossy(&unproved.stderr).contains("no prove_module"));
}

/// What `ir_lean --coverage` prints: instructions, translated, symbol, signature name.
pub(crate) const DEMO_ROWS: &str = "IR-LEAN-COVERAGE\t2\t1\tgrow$mono0\tgrow(ptr,i64)
IR-LEAN-COVERAGE\t1\t1\tgrow$mono1\tgrow(ptr,ptr)
IR-LEAN-COVERAGE\t4\t0\tgrow$mono5\t
IR-LEAN-COVERAGE\t2\t1\tpick$mono7\tpick(i64,other)
IR-LEAN-COVERAGE\t1\t0\tgrowth\tgrowth(i64)
IR-LEAN-COVERAGE\t1\t0\tmain\tmain()

";

#[test]
fn ir_module_counts_what_ir_lean_translated_and_a_theorem_names() {
    let repo = c_repo();
    let write = |file: &str, text: &str| std::fs::write(repo.join(file), text).expect("write rows");
    write("demo.txt", DEMO_ROWS);
    write(
        "all.txt",
        &DEMO_ROWS
            .replace("\t0\tgrowth", "\t1\tgrowth")
            .replace("\t0\tgrow$mono5", "\t1\tgrow$mono5"),
    );
    let ir = |file: &str, memory: &str| {
        json(&run(
            MEASURE,
            &repo,
            &[
                "ir",
                file,
                "--program",
                "progs/demo.osp",
                "--memory",
                memory,
            ],
        ))
    };
    let report = ir("demo.txt", "arc");
    assert_eq!(field(&report, "unit"), "progs/demo.osp (--memory=arc)");
    assert_eq!(field(&report, "kind"), "ir");
    let gate = vec!["prog-gate".to_owned()];
    assert_eq!(
        function(&report, "grow$mono0"),
        (2, gate.clone()),
        "named by its signature name"
    );
    assert_eq!(
        function(&report, "grow$mono1"),
        (1, Vec::new()),
        "translated, but no theorem names it"
    );
    assert_eq!(
        function(&report, "grow$mono5"),
        (4, Vec::new()),
        "a theorem names it but ir_lean refused it"
    );
    assert_eq!(
        function(&report, "pick$mono7"),
        (2, gate),
        "named by its symbol"
    );
    assert_eq!(
        function(&report, "growth"),
        (1, Vec::new()),
        "named, but not translated"
    );
    assert_eq!(function(&report, "main"), (1, Vec::new()));
    assert_eq!(functions(&report).len(), 6, "blank lines are not rows");
    assert_eq!(
        (
            field(&report, "verified_lines").as_u64(),
            field(&report, "total_lines").as_u64()
        ),
        (Some(4), Some(11))
    );
    assert_eq!(field(&report, "basis_points"), 3636);
    let widened = ir("all.txt", "arc");
    assert_eq!(
        function(&widened, "growth").1,
        Vec::<String>::new(),
        "translated outside every gate prefix still counts for nothing"
    );
    assert_eq!(
        function(&widened, "grow$mono5").1,
        vec!["prog-gate".to_owned()],
        "translated, selected and named"
    );
    let other_backend = ir("demo.txt", "ownership");
    assert_eq!(
        field(&other_backend, "verified_lines"),
        0,
        "the gate proves the arc build only"
    );
}

#[test]
fn ir_rows_that_are_not_ir_lean_coverage_rows_are_refused() {
    let repo = c_repo();
    let write = |file: &str, text: &str| std::fs::write(repo.join(file), text).expect("write rows");
    write("demo.txt", DEMO_ROWS);
    for (bad, why) in [
        (
            "IR-LEAN-FAILED demo.mlir: unexpected token\n",
            "ir_lean's failure line",
        ),
        ("IR-LEAN-COVERAGE\t2\t1\tf\n", "a missing field"),
        (
            "IR-LEAN-COVERAGE\tx\t1\tf\t\n",
            "a count that is not a number",
        ),
        (
            "IR-LEAN-COVERAGE\t2\t2\tf\t\n",
            "a translated flag that is not 0 or 1",
        ),
        ("IR-LEAN-COVERAGE\t2\t1\t\t\n", "no symbol"),
    ] {
        write("bad.txt", bad);
        let refused = run(
            MEASURE,
            &repo,
            &[
                "ir",
                "bad.txt",
                "--program",
                "progs/demo.osp",
                "--memory",
                "arc",
            ],
        );
        assert_eq!(refused.status.code(), Some(2), "{why}");
        assert!(
            String::from_utf8_lossy(&refused.stderr).contains("not an IR-LEAN-COVERAGE row"),
            "{why}"
        );
    }
    let unknown = run(
        MEASURE,
        &repo,
        &["ir", "demo.txt", "--program", "progs/demo.osp"],
    );
    assert_eq!(unknown.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("missing --memory"));
    let partial = run(
        MEASURE,
        &repo,
        &["repo", "--osprey", "osprey", "--out", "x"],
    );
    assert!(
        String::from_utf8_lossy(&partial.stderr).contains("missing --ir-lean"),
        "repo needs ir_lean to measure emitted IR"
    );
}

#[test]
fn usage_errors_exit_two_with_the_usage() {
    let repo = c_repo();
    for args in [
        &[][..],
        &["nonsense"],
        &["rust"],
        &["c", "a", "b"],
        &["repo", "--out", "x"],
    ] {
        let output = run(MEASURE, &repo, args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("usage: proof-coverage"),
            "{args:?}"
        );
    }
    let outside = run(MEASURE, &std::env::temp_dir(), &["c", "."]);
    assert_eq!(outside.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&outside.stderr).contains("pass --repo"));
    let explicit = run(
        MEASURE,
        &std::env::temp_dir(),
        &[
            "--repo",
            repo.to_str().unwrap_or_default(),
            "c",
            repo.join("lib/rt").to_str().unwrap_or_default(),
        ],
    );
    assert_eq!(field(&json(&explicit), "unit"), "lib/rt");
}
