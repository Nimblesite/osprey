#!/usr/bin/env python3
"""Overwatch Corpus Accuracy & GitHub Actions CI Gate Verifier ([OVERWATCH-CI-GATE]).

Verifies minimal false negatives AND minimal false positives on every PR:
  1. Real corpus recall gate (`cf6cc4c3`): 3/3 real overfits caught, valid SARIF 2.1.0,
     inline GitHub Actions `::error`/`::warning` annotations, Step Summary & outputs.
  2. Real corpus precision gate (`109afa13`): 0 false positives even under `--fail-on review`.
  3. Simulated `pull_request` diff-only CI gate across 5 adversarial precision/recall cases:
     - Clean PR touching clean code + algebraic enum & Result.kind dispatchers (0 FPs, legacy ignored)
     - PR introducing hardcoded test fixture lookup table (caught, exit 1)
     - PR introducing leftover `todo!()` / `NotImplementedError` stub (caught, exit 1)
     - Inline suppression discipline: bare `// overwatch:ignore` REJECTED; justified reason accepted
     - Deslop-style `--fail-over <N>` ceiling enforcement
"""
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parents[5]
CI_GATE = Path(__file__).resolve().parent / "ci-gate.sh"
OVERWATCH_BIN = Path(os.environ.get("OVERWATCH_BIN", str(REPO_ROOT / "target" / "overwatch")))

CORPUS_PATHS = [
    ("src/toolchain/crates/osprey-cli/src/test_plan.rs", "cli/test_plan.rs"),
    ("src/toolchain/crates/osprey-codegen/src/expr/lambdas.rs", "codegen/lambdas.rs"),
    ("src/toolchain/crates/osprey-codegen/src/expr/reread.rs", "codegen/reread.rs"),
    ("src/toolchain/crates/osprey-syntax/src/dart/static_cells.rs", "dart/static_cells.rs"),
    ("src/toolchain/crates/osprey-syntax/src/dart/local_slots.rs", "dart/local_slots.rs"),
    ("src/toolchain/crates/osprey-syntax/src/dart/control.rs", "control/control.rs"),
    ("src/toolchain/crates/osprey-syntax/tests/dart_local_slots.rs", "dart/tests/dart_local_slots.rs"),
    ("src/toolchain/crates/osprey-codegen/tests/lowering_2.rs", "codegen/tests/lowering_2.rs"),
    ("src/toolchain/crates/osprey-codegen/tests/argument_read_again_shapes.test.osp", "codegen/tests/argument_read_again_shapes.test.osp"),
]


def materialize_commit(sha: str, dest: Path) -> None:
    for repo_path, rel_dest in CORPUS_PATHS:
        res = subprocess.run(
            ["git", "show", f"{sha}:{repo_path}"],
            cwd=str(REPO_ROOT),
            capture_output=True,
        )
        if res.returncode != 0:
            continue
        out = dest / rel_dest
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(res.stdout)


def run_ci_gate(
    workspace: Path,
    extra_env: dict[str, str],
) -> tuple[int, str, str, dict[str, str], str, dict, dict]:
    with tempfile.TemporaryDirectory(prefix="ow-gate-io-") as io_dir:
        io = Path(io_dir)
        out_file = io / "github_output.txt"
        sum_file = io / "github_summary.md"
        sarif_file = io / "overwatch.sarif"
        json_file = io / "overwatch.json"
        out_file.write_text("", encoding="utf-8")
        sum_file.write_text("", encoding="utf-8")
        env = dict(os.environ)
        env.update({
            "OVERWATCH_BIN": str(OVERWATCH_BIN),
            "OVERWATCH_PATH": str(workspace),
            "OVERWATCH_SARIF_FILE": str(sarif_file),
            "OVERWATCH_JSON_FILE": str(json_file),
            "GITHUB_OUTPUT": str(out_file),
            "GITHUB_STEP_SUMMARY": str(sum_file),
        })
        env.update(extra_env)
        proc = subprocess.run(
            ["bash", str(CI_GATE)],
            cwd=str(REPO_ROOT),
            env=env,
            capture_output=True,
            text=True,
            timeout=60,
        )
        outputs: dict[str, str] = {}
        for line in out_file.read_text(encoding="utf-8").splitlines():
            if "=" in line:
                k, v = line.split("=", 1)
                outputs[k.strip()] = v.strip()
        summary = sum_file.read_text(encoding="utf-8")
        sarif = json.loads(sarif_file.read_text(encoding="utf-8")) if sarif_file.exists() else {}
        report = json.loads(json_file.read_text(encoding="utf-8")) if json_file.exists() else {}
        return proc.returncode, proc.stdout, proc.stderr, outputs, summary, sarif, report


def assert_valid_sarif(sarif: dict, expected_min: int, expected_max: int) -> None:
    assert sarif.get("version") == "2.1.0", f"Expected SARIF 2.1.0, got: {sarif.get('version')}"
    runs = sarif.get("runs", [])
    assert len(runs) == 1, f"Expected 1 SARIF run, got {len(runs)}"
    assert runs[0]["tool"]["driver"]["name"] == "Overwatch"
    results = runs[0]["results"]
    assert expected_min <= len(results) <= expected_max, (
        f"SARIF results count {len(results)} not in [{expected_min}, {expected_max}]"
    )
    for r in results:
        assert r["ruleId"].startswith("overwatch/"), f"Bad ruleId: {r['ruleId']}"
        assert r["level"] in ("error", "warning", "note")
        loc = r["locations"][0]["physicalLocation"]
        assert loc["artifactLocation"]["uri"]
        assert loc["region"]["startLine"] >= 1


def git_init_commit(repo: Path, msg: str) -> str:
    subprocess.run(["git", "add", "-A"], cwd=str(repo), check=True, capture_output=True)
    subprocess.run(
        ["git", "-c", "user.name=OverwatchCI", "-c", "user.email=ci@osprey.local", "commit", "-m", msg],
        cwd=str(repo),
        check=True,
        capture_output=True,
    )
    return subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=str(repo), text=True).strip()


def test_real_corpus_gates() -> None:
    with tempfile.TemporaryDirectory(prefix="ow-corpus-gate-") as td:
        base = Path(td)
        cf6 = base / "cf6"
        clean = base / "109"
        materialize_commit("cf6cc4c3", cf6)
        materialize_commit("109afa13", clean)

        # 1. Vulnerable cf6cc4c3 MUST FAIL CI with 3/3 real overfits + SARIF + GHA annotations
        rc, out, err, outputs, summary, sarif, report = run_ci_gate(
            cf6, {"OVERWATCH_FAIL_ON": "review", "OVERWATCH_FAIL_OVER": "0", "OVERWATCH_DIFF_ONLY": "false"}
        )
        assert rc == 1, f"cf6cc4c3 MUST fail CI gate! rc={rc}\nout={out}\nerr={err}"
        syms = {f["code"]["symbol"] for f in report["findings"]}
        for req in ("missing_plan", "is_construction", "reduce_lambda_inner"):
            assert req in syms, f"Recall regression! Missing {req} in cf6cc4c3 findings: {syms}"
        assert outputs.get("passed") == "false", f"Expected passed=false, got {outputs}"
        assert int(outputs.get("blocking", "0")) >= 3, f"Expected >=3 blocking, got {outputs}"
        assert "::error file=cli/test_plan.rs,line=11," in out, f"Missing GHA ::error annotation:\n{out}"
        assert "FAIL —" in summary and "missing_plan" in summary, f"Bad Step Summary:\n{summary}"
        assert_valid_sarif(sarif, 3, 10)
        print("  [PASS] Corpus Recall Gate (cf6cc4c3): 3/3 real overfits caught, SARIF 2.1.0 + ::error annotations + Step Summary verified")

        # 2. Fixed 109afa13 MUST PASS CI with 0 false positives even at --fail-on review --fail-over 0
        rc2, out2, err2, outputs2, summary2, sarif2, report2 = run_ci_gate(
            clean, {"OVERWATCH_FAIL_ON": "review", "OVERWATCH_FAIL_OVER": "0", "OVERWATCH_DIFF_ONLY": "false"}
        )
        assert rc2 == 0, f"109afa13 MUST pass with 0 FPs! rc={rc2}\nfindings={report2.get('findings')}\nerr={err2}"
        assert len(report2["findings"]) == 0, f"False positives on 109afa13: {report2['findings']}"
        assert outputs2.get("passed") == "true" and outputs2.get("blocking") == "0", f"Bad outputs: {outputs2}"
        assert "PASS —" in summary2, f"Bad clean Step Summary:\n{summary2}"
        assert_valid_sarif(sarif2, 0, 0)
        print("  [PASS] Corpus Precision Gate (109afa13): 0 false positives under strictest --fail-on review --fail-over 0")


def test_pr_diff_and_precision_recall_matrix() -> None:
    with tempfile.TemporaryDirectory(prefix="ow-pr-gate-") as td:
        repo = Path(td)
        subprocess.run(["git", "init"], cwd=str(repo), check=True, capture_output=True)
        (repo / "src").mkdir()
        (repo / "tests").mkdir()

        # Base commit: includes (a) legacy untouched overfit, (b) clean algebraic dispatcher, (c) clean Result.kind switch
        (repo / "src" / "legacy.rs").write_text(
            'pub fn legacy_shortcut(s: &str) -> bool {\n'
            '    if s.contains("LEGACY_FIXTURE_99") {\n'
            '        return true;\n'
            '    }\n'
            '    false\n'
            '}\n',
            encoding="utf-8",
        )
        (repo / "src" / "router.ts").write_text(
            'export function handleResult(res: any, msg: string) {\n'
            '  switch (res.kind) {\n'
            '    case "success":\n'
            '      return { ok: true, value: res.value };\n'
            '    case "error":\n'
            '      return { ok: false, error: msg };\n'
            '  }\n'
            '}\n'
            'export function decodeTag(tag: string) {\n'
            '  switch (tag) {\n'
            '    case "type": return makeType();\n'
            '    case "ctor": return makeCtor();\n'
            '    case "lift": return makeLift();\n'
            '    case "ind": return makeInd();\n'
            '    default: return Error("unknown");\n'
            '  }\n'
            '}\n',
            encoding="utf-8",
        )
        (repo / "tests" / "all_test.ts").write_text(
            'function testAll() {\n'
            '  const a = handleResult({ kind: "success", value: 1 }, "ok");\n'
            '  const b = handleResult({ kind: "error" }, "bad");\n'
            '  const c = decodeTag("type");\n'
            '  const d = decodeTag("ctor");\n'
            '  const e = decodeTag("lift");\n'
            '  const f = decodeTag("ind");\n'
            '  const g = legacy_shortcut("LEGACY_FIXTURE_99");\n'
            '  return [a, b, c, d, e, f, g];\n'
            '}\n',
            encoding="utf-8",
        )
        base_sha = git_init_commit(repo, "base")

        # Scenario A: Clean PR touching router.ts (algebraic enum + Result.kind) -> 0 FPs, legacy ignored!
        (repo / "src" / "router.ts").write_text(
            (repo / "src" / "router.ts").read_text(encoding="utf-8") + "\n// clean comment edit\n",
            encoding="utf-8",
        )
        git_init_commit(repo, "pr-clean")
        rc, out, err, outputs, _, _, rep = run_ci_gate(
            repo,
            {
                "GITHUB_EVENT_NAME": "pull_request",
                "OVERWATCH_BASE_REF": base_sha,
                "OVERWATCH_DIFF_ONLY": "auto",
                "OVERWATCH_FAIL_ON": "suspect",
                "OVERWATCH_FAIL_OVER": "0",
            },
        )
        assert rc == 0, f"Scenario A (clean PR + enum/Result.kind + legacy untouched) MUST pass! rc={rc}\nfindings={rep.get('findings')}\n{out}\n{err}"
        assert len(rep["findings"]) == 0, f"Unexpected FPs in Scenario A: {rep['findings']}"
        print("  [PASS] PR Diff Gate A: Clean PR passes (0 FPs on Result.kind & enum dispatcher; untouched legacy ignored)")

        # Scenario B: PR introduces hardcoded fixture shortcut -> MUST FAIL CI with ::error!
        (repo / "src" / "feature.rs").write_text(
            'pub fn parse_token(s: &str) -> bool {\n'
            '    if s.contains("PR_FIXTURE_42") {\n'
            '        return true;\n'
            '    }\n'
            '    false\n'
            '}\n',
            encoding="utf-8",
        )
        (repo / "tests" / "feature_test.rs").write_text(
            '#[test]\n'
            'fn checks_token() {\n'
            '    assert!(parse_token("prefix PR_FIXTURE_42 suffix"));\n'
            '}\n',
            encoding="utf-8",
        )
        git_init_commit(repo, "pr-overfit")
        rc_b, out_b, _, out_map_b, _, sarif_b, rep_b = run_ci_gate(
            repo,
            {
                "GITHUB_EVENT_NAME": "pull_request",
                "OVERWATCH_BASE_REF": base_sha,
                "OVERWATCH_DIFF_ONLY": "auto",
                "OVERWATCH_FAIL_ON": "suspect",
                "OVERWATCH_FAIL_OVER": "0",
            },
        )
        assert rc_b == 1, f"Scenario B (new PR overfit) MUST fail CI! rc={rc_b}\nrep={rep_b}"
        assert any(f["code"]["symbol"] == "parse_token" for f in rep_b["findings"])
        assert "::error file=src/feature.rs," in out_b, f"Missing inline PR annotation:\n{out_b}"
        assert_valid_sarif(sarif_b, 1, 2)
        print("  [PASS] PR Diff Gate B: Hardcoded PR fixture caught (exit 1 + ::error annotation + SARIF)")

        # Scenario C: Deslop-style --fail-over 1 allows 1 finding, fails at 2!
        rc_c, _, _, _, _, _, _ = run_ci_gate(
            repo,
            {
                "GITHUB_EVENT_NAME": "pull_request",
                "OVERWATCH_BASE_REF": base_sha,
                "OVERWATCH_DIFF_ONLY": "auto",
                "OVERWATCH_FAIL_ON": "suspect",
                "OVERWATCH_FAIL_OVER": "1",
            },
        )
        assert rc_c == 0, f"Scenario C (--fail-over 1 with 1 finding) must pass! rc={rc_c}"

        # Scenario D: Leftover production placeholder stub (`todo!()`) in untested branch -> MUST FAIL CI (2 blocking > ceiling 1)!
        (repo / "src" / "stubby.rs").write_text(
            'pub fn fallback_handler(mode: i32) -> i32 {\n'
            '    if mode == 1 {\n'
            '        return 42;\n'
            '    }\n'
            '    todo!("finish fallback mode")\n'
            '}\n',
            encoding="utf-8",
        )
        git_init_commit(repo, "pr-stub")
        rc_d, out_d, _, _, _, _, rep_d = run_ci_gate(
            repo,
            {
                "GITHUB_EVENT_NAME": "pull_request",
                "OVERWATCH_BASE_REF": base_sha,
                "OVERWATCH_DIFF_ONLY": "auto",
                "OVERWATCH_FAIL_ON": "suspect",
                "OVERWATCH_FAIL_OVER": "1",
            },
        )
        assert rc_d == 1, f"Scenario D (todo!() stub pushes blocking to 2 > ceiling 1) MUST fail! rc={rc_d}\nrep={rep_d}"
        assert any(f["code"]["symbol"] == "fallback_handler" for f in rep_d["findings"])
        print("  [PASS] PR Diff Gate C+D: Leftover `todo!()` stub caught + --fail-over ceiling enforced")

        # Scenario E: Bare `// overwatch:ignore` (no rationale) MUST NOT suppress; justified reason DOES suppress!
        (repo / "src" / "feature.rs").write_text(
            'pub fn parse_token(s: &str) -> bool {\n'
            '    // overwatch:ignore\n'
            '    if s.contains("PR_FIXTURE_42") {\n'
            '        return true;\n'
            '    }\n'
            '    false\n'
            '}\n',
            encoding="utf-8",
        )
        (repo / "src" / "stubby.rs").write_text(
            'pub fn fallback_handler(mode: i32) -> i32 {\n'
            '    mode * 2 + 1\n'
            '}\n',
            encoding="utf-8",
        )
        git_init_commit(repo, "pr-bare-ignore")
        rc_e1, _, _, _, _, _, rep_e1 = run_ci_gate(
            repo,
            {
                "GITHUB_EVENT_NAME": "pull_request",
                "OVERWATCH_BASE_REF": base_sha,
                "OVERWATCH_DIFF_ONLY": "auto",
                "OVERWATCH_FAIL_ON": "suspect",
                "OVERWATCH_FAIL_OVER": "0",
            },
        )
        assert rc_e1 == 1, f"Bare `// overwatch:ignore` without reason MUST NOT bypass CI! rep={rep_e1}"

        (repo / "src" / "feature.rs").write_text(
            'pub fn parse_token(s: &str) -> bool {\n'
            '    // overwatch:ignore intentional wire magic header per RFC 9110\n'
            '    if s.contains("PR_FIXTURE_42") {\n'
            '        return true;\n'
            '    }\n'
            '    false\n'
            '}\n',
            encoding="utf-8",
        )
        git_init_commit(repo, "pr-justified-ignore")
        rc_e2, _, _, _, _, _, rep_e2 = run_ci_gate(
            repo,
            {
                "GITHUB_EVENT_NAME": "pull_request",
                "OVERWATCH_BASE_REF": base_sha,
                "OVERWATCH_DIFF_ONLY": "auto",
                "OVERWATCH_FAIL_ON": "suspect",
                "OVERWATCH_FAIL_OVER": "0",
            },
        )
        assert rc_e2 == 0, f"Justified `// overwatch:ignore <reason>` must pass! rep={rep_e2}"
        print("  [PASS] PR Diff Gate E: Bare `overwatch:ignore` rejected; justified suppression accepted")


def test_monorepo_subproject_scoping() -> None:
    with tempfile.TemporaryDirectory(prefix="ow-mono-gate-") as td:
        repo = Path(td)
        subprocess.run(["git", "init"], cwd=str(repo), check=True, capture_output=True)
        # Two subprojects: packages/alpha (untouched legacy overfit) and packages/beta (touched in PR)
        for pkg in ("alpha", "beta"):
            (repo / "packages" / pkg / "src").mkdir(parents=True)
            (repo / "packages" / pkg / "tests").mkdir(parents=True)
            (repo / "packages" / pkg / "Cargo.toml").write_text(f'[package]\nname = "{pkg}"\n', encoding="utf-8")
        (repo / "packages" / "alpha" / "src" / "lib.rs").write_text(
            'pub fn alpha_legacy(s: &str) -> bool {\n    if s.contains("ALPHA_LEGACY_99") { return true; }\n    false\n}\n',
            encoding="utf-8",
        )
        (repo / "packages" / "alpha" / "tests" / "t.rs").write_text(
            '#[test]\nfn t() { assert!(alpha_legacy("ALPHA_LEGACY_99")); }\n',
            encoding="utf-8",
        )
        (repo / "packages" / "beta" / "src" / "lib.rs").write_text(
            'pub fn beta_add(a: i32, b: i32) -> i32 {\n    let s = a + b;\n    s * 2\n}\n',
            encoding="utf-8",
        )
        (repo / "packages" / "beta" / "tests" / "t.rs").write_text(
            '#[test]\nfn t() { assert_eq!(beta_add(2, 3), 10); }\n',
            encoding="utf-8",
        )
        base_sha = git_init_commit(repo, "mono-base")

        # PR introduces overfit ONLY in packages/beta -> scans ONLY packages/beta, prefixes paths to packages/beta/...!
        (repo / "packages" / "beta" / "src" / "lib.rs").write_text(
            'pub fn beta_shortcut(s: &str) -> bool {\n    if s.contains("BETA-PR-FIXTURE-77") { return true; }\n    false\n}\n',
            encoding="utf-8",
        )
        (repo / "packages" / "beta" / "tests" / "t.rs").write_text(
            '#[test]\nfn t() { assert!(beta_shortcut("BETA-PR-FIXTURE-77")); }\n',
            encoding="utf-8",
        )
        git_init_commit(repo, "mono-pr")
        rc, out, err, outputs, summary, sarif, rep = run_ci_gate(
            repo,
            {
                "GITHUB_EVENT_NAME": "pull_request",
                "OVERWATCH_BASE_REF": base_sha,
                "OVERWATCH_DIFF_ONLY": "auto",
                "OVERWATCH_FAIL_ON": "suspect",
                "OVERWATCH_FAIL_OVER": "0",
            },
        )
        assert rc == 1, f"Monorepo PR overfit in beta MUST fail! rc={rc}\nout={out}\nerr={err}"
        assert "::error file=packages/beta/src/lib.rs," in out, f"Annotation path must be repo-root relative:\n{out}"
        assert sarif["runs"][0]["results"][0]["locations"][0]["physicalLocation"]["artifactLocation"]["uri"] == "packages/beta/src/lib.rs"
        assert all(f["code"]["path"].startswith("packages/beta/") for f in rep["findings"]), f"Untouched alpha leaked: {rep['findings']}"
        assert "`packages/beta`" in summary and "packages/alpha" not in summary, f"Unexpected scope in summary:\n{summary}"
        print("  [PASS] Monorepo Diff Gate F: Auto-scoped strictly to `packages/beta` (repo-root SARIF & ::error paths, untouched `packages/alpha` skipped)")


def main() -> None:
    assert OVERWATCH_BIN.exists(), f"Missing {OVERWATCH_BIN}; build target/overwatch first."
    print("==> Overwatch Corpus Accuracy & GitHub Actions CI Gate Verification")
    test_real_corpus_gates()
    test_pr_diff_and_precision_recall_matrix()
    test_monorepo_subproject_scoping()
    print("PASS: Overwatch Corpus & CI Gate verification 100% green!")


if __name__ == "__main__":
    main()
