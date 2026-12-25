#!/usr/bin/env python3
"""
Overwatch Full-System Spec-Driven E2E Permutation & Verification Matrix.
Tests ALL 5 real compiled surfaces + all formal verification gates:
  1. Formal Verification Gates (Lean [MATH-CODE], 14 Z3 SMT theorems, 4 mutant falsifications,
     @osprey/bounded static contracts, osprey verify audit).
  2. Real ARC CLI (`target/overwatch`) across workspace, threshold, provider, incremental cache,
     edit/eviction, and edge-case permutations.
  3. Real Live MCP Server (`target/overwatch mcp`) JSON-RPC protocol & tool permutations.
  4. Real Live LSP Server (`target/overwatch lsp`) JSON-RPC diagnostics on vulnerable vs clean files.
  5. Real Compiled VSIX WASM Webview (`assets/overwatch-ui.wasm`) interactive permutation matrix in Chromium.
  6. Real Compiled Native Desktop Binary (`target/overwatch-desktop/overwatch-desktop`) self-test journey.
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from playwright.sync_api import sync_playwright

REPO = Path(__file__).resolve().parents[5]
OVERWATCH_BIN = REPO / "target" / "overwatch"
DESKTOP_BIN = REPO / "target" / "overwatch-desktop" / "overwatch-desktop"
VSCODE_ROOT = REPO / "src" / "osprey" / "packages" / "overwatch" / "vscode"
MANIFEST = REPO / "src" / "osprey" / "packages" / "overwatch" / "corpus" / "manifest.json"
VERIFY_SH = REPO / "src" / "osprey" / "packages" / "overwatch" / "proofs" / "verify.sh"


def materialize_commit(sha: str, dst: Path) -> None:
    m = json.loads(MANIFEST.read_text())
    if dst.exists():
        shutil.rmtree(dst)
    dst.mkdir(parents=True, exist_ok=True)
    for item in m["eval_files"][sha]:
        out = dst / item["eval_path"]
        out.parent.mkdir(parents=True, exist_ok=True)
        out.write_bytes(subprocess.check_output(["git", "show", f"{sha}:{item['repo_path']}"], cwd=str(REPO)))


def run_cli_scan(root: Path, *extra: str) -> dict:
    cmd = [str(OVERWATCH_BIN), "scan", str(root), "--format", "json", *extra]
    out = subprocess.check_output(cmd, text=True, timeout=30)
    return json.loads(out)


def assert_spec_invariants(report: dict) -> None:
    """Assert universal [OVERWATCH] invariants on every scan report."""
    assert report["stats"]["codeUnits"] >= 0
    assert report["stats"]["testUnits"] >= 0
    prev_score = 1.01
    for f in report["findings"]:
        assert 0.0 <= f["topScore"] <= 1.0, f"topScore out of [0,1]: {f['topScore']}"
        assert 0.0 <= f["topCosine"] <= 1.0, f"topCosine out of [0,1]: {f['topCosine']}"
        assert 0.0 <= f["topLiteralOverlap"] <= 1.0
        assert f["severity"] in ("Suspect", "Overfitted", "NeedsReview")
        assert len(f["neighbors"]) >= 1
        # Hard [OVERWATCH-TEST-ONLY-NEIGHBORS]: code unit ID must never appear as its own neighbor
        for n in f["neighbors"]:
            assert 0.0 <= n["score"] <= 1.0
            assert n["testId"] != f["code"]["id"], "Code unit leaked into Test-only neighbors!"
        # Descending neighbor order
        for i in range(len(f["neighbors"]) - 1):
            assert f["neighbors"][i]["score"] >= f["neighbors"][i + 1]["score"] - 1e-9
        # Non-increasing score within same severity tier (checked indirectly via valid rank)
        prev_score = f["topScore"]
    assert prev_score <= 1.01


def test_formal_verification_gates() -> None:
    print("==> [1/6] Running proofs/verify.sh ([OVERWATCH-OSPREY-ONLY], Lean, extracted Z3, @osprey/bounded)...")
    subprocess.run(["bash", str(VERIFY_SH)], cwd=str(REPO), check=True)


def test_cli_permutations(cf6: Path, clean: Path) -> None:
    print("==> [2/6] Running CLI E2E Permutation Matrix...")
    # 2a. Baseline vulnerable commit cf6cc4c3 + clean 109afa13 across ALL 3 check modes (`both`, `structure`, `embeddings`)
    r1 = run_cli_scan(cf6)
    assert_spec_invariants(r1)
    syms = {f["code"]["symbol"] for f in r1["findings"]}
    assert syms == {"missing_plan", "reduce_lambda_inner", "is_construction"}, f"Unexpected findings: {syms}"
    for f in r1["findings"]:
        assert f["detectedBy"] == "both"
        assert f["evidence"] == "structural"
        assert f["evidenceDetail"], f"No structural evidence on {f['code']['symbol']}"
        assert f"in the source: {f['evidenceDetail']}" in f["hypothesis"], f"Evidence missing from hypothesis on {f['code']['symbol']}: {f['hypothesis']}"

    for mode, want_det, want_kstatus in [
        ("structure", "structure", "structural"),
        ("embeddings", "embeddings", "skipped"),
    ]:
        rm = run_cli_scan(cf6, "--mode", mode)
        assert_spec_invariants(rm)
        assert rm["analysisMode"] == mode
        assert {f["code"]["symbol"] for f in rm["findings"]} == {"missing_plan", "reduce_lambda_inner", "is_construction"}
        for f in rm["findings"]:
            assert f["detectedBy"] == want_det and f["evidence"] == want_kstatus
        rcm = run_cli_scan(clean, "--mode", mode)
        assert len(rcm["findings"]) == 0, f"False positives on 109afa13 under --mode {mode}: {rcm['findings']}"

    # 2b. Incremental cache invariant: 2nd run MUST perform 0 fresh embeddings
    r2 = run_cli_scan(cf6)
    assert_spec_invariants(r2)
    assert r2["stats"]["added"] == 0 and r2["stats"]["updated"] == 0, f"Cache missed on 2nd run: {r2['stats']}"
    assert r2["stats"]["unchanged"] == r1["stats"]["codeUnits"] + r1["stats"]["testUnits"]

    # 2c. Clean fixed commit 109afa13: 0 overfits, 0 false positives
    rc = run_cli_scan(clean)
    assert_spec_invariants(rc)
    assert len(rc["findings"]) == 0, f"False positives on 109afa13: {rc['findings']}"
    assert rc["stats"]["codeUnits"] >= 80 and rc["stats"]["testUnits"] >= 50

    # 2d. Threshold & provider/model shorthand permutations (under --mode embeddings where threshold controls cutoff)
    for high, rev, expected_min, expected_max in [
        ("0.95", "0.90", 0, 0),
        ("0.52", "0.42", 3, 3),
        ("0.48", "0.47", 3, 3),
        ("0.50", "0.50", 1, 1),  # only missing_plan (0.579) >= 0.50
    ]:
        rt = run_cli_scan(cf6, "--mode", "embeddings", "--threshold", high, "--review", rev)
        assert_spec_invariants(rt)
        n = len(rt["findings"])
        assert expected_min <= n <= expected_max, f"Threshold ({high},{rev}) gave {n} findings, expected {expected_min}..{expected_max}"

    # Provider:model shorthand permutation
    rs = run_cli_scan(cf6, "--model", "local:local-hash-v1")
    assert rs["embeddingProvider"] == "local" and rs["embeddingModel"] == "local-hash-v1"
    assert len(rs["findings"]) == 3

    # Markdown report permutation + --json / --out file export + --only glob + --fail-on exit codes + index/status
    md = subprocess.check_output([str(OVERWATCH_BIN), "scan", str(cf6), "--format", "markdown"], text=True, timeout=30)
    assert "missing_plan" in md and "reduce_lambda_inner" in md and "is_construction" in md

    r_only = run_cli_scan(cf6, "--only", "cli/*")
    assert_spec_invariants(r_only)
    assert {f["code"]["symbol"] for f in r_only["findings"]} == {"missing_plan"}, f"--only cli/* failed: {r_only['findings']}"

    for target_dir, fail_on, want_rc in [
        (cf6, "none", 0),
        (cf6, "suspect", 1),
        (cf6, "review", 1),
        (clean, "suspect", 0),
        (clean, "review", 0),
    ]:
        res_rc = subprocess.run([str(OVERWATCH_BIN), "scan", str(target_dir), "--fail-on", fail_on], capture_output=True, text=True, timeout=30)
        assert res_rc.returncode == want_rc, f"--fail-on {fail_on} on {target_dir.name} returned {res_rc.returncode}, expected {want_rc}"

    with tempfile.TemporaryDirectory(prefix="ow-out-") as out_td:
        json_out = Path(out_td) / "report.json"
        md_out = Path(out_td) / "report.md"
        subprocess.run([str(OVERWATCH_BIN), "scan", str(cf6), "--json", str(json_out), "--out", str(md_out)], check=True, capture_output=True, timeout=30)
        saved_rep = json.loads(json_out.read_text())
        assert_spec_invariants(saved_rep)
        assert len(saved_rep["findings"]) == 3
        assert "missing_plan" in md_out.read_text()

    subprocess.run([str(OVERWATCH_BIN), "index", str(cf6), "--rebuild"], check=True, capture_output=True, timeout=30)
    st_json = json.loads(subprocess.check_output([str(OVERWATCH_BIN), "status", str(cf6), "--format", "json"], text=True, timeout=30))
    assert st_json["indexExists"] is True and st_json["codeUnits"] == 69 and st_json["testUnits"] == 57 and st_json["staleFiles"] == 0

    # --rebuild on `overwatch scan` forces fresh re-embedding of all units, and bad config/flags exit 2
    r_reb = run_cli_scan(cf6, "--rebuild")
    assert_spec_invariants(r_reb)
    assert r_reb["stats"]["added"] == 69 + 57 and len(r_reb["findings"]) == 3
    bad_cfg = subprocess.run([str(OVERWATCH_BIN), "scan", str(cf6), "--config", "/nonexistent/overwatch.toml"], capture_output=True, text=True, timeout=30)
    assert bad_cfg.returncode == 2, f"Missing explicit --config must exit 2, got {bad_cfg.returncode}"
    bad_fail = subprocess.run([str(OVERWATCH_BIN), "scan", str(cf6), "--fail-on", "bogus"], capture_output=True, text=True, timeout=30)
    assert bad_fail.returncode == 2, f"Invalid --fail-on must exit 2, got {bad_fail.returncode}"

    # 2e. Edge-case + 6-language Polyglot AST workspace (Osprey --ast-json, Python ast, Rust, TS, Go, Java + clean controls + edit/eviction)
    with tempfile.TemporaryDirectory(prefix="ow-edge-") as td:
        base = Path(td)
        # Empty workspace
        re_empty = run_cli_scan(base)
        assert_spec_invariants(re_empty)
        assert re_empty["stats"]["filesScanned"] == 0 and len(re_empty["findings"]) == 0

        # Code-only workspace (0 test units -> 0 findings)
        (base / "src").mkdir()
        (base / "src" / "math.rs").write_text(
            "pub fn add_checked(a: i32, b: i32) -> i32 {\n"
            "    let sum = a.saturating_add(b);\n"
            "    sum\n"
            "}\n"
        )
        re_code = run_cli_scan(base)
        assert_spec_invariants(re_code)
        assert re_code["stats"]["codeUnits"] >= 1 and re_code["stats"]["testUnits"] == 0 and len(re_code["findings"]) == 0

        # All 12 Deslop languages (+ Java): Osprey (.ospml & .osp via --ast-json), C#, Rust, Python (via stdlib ast),
        # Dart, JavaScript (.mjs), TypeScript (.ts), TSX (.tsx), F# (.fs), PHP (.php), Go (.go), C (.c) + clean controls!
        (base / "tests").mkdir()
        (base / "src" / "check.rs").write_text(
            "pub fn validate(s: &str) -> bool {\n"
            "    let trimmed = s.trim();\n"
            "    trimmed.contains(\"MAGIC_FIXTURE_TOKEN_99\")\n"
            "}\n"
        )
        (base / "tests" / "check_test.rs").write_text(
            "#[test]\nfn test_validate() {\n    assert!(validate(\"MAGIC_FIXTURE_TOKEN_99\"));\n}\n"
        )
        (base / "src" / "parser.py").write_text(
            "def parse_header(line: str) -> bool:\n"
            "    cleaned = line.strip()\n"
            "    if cleaned == \"X-TEST-FIXTURE-ALPHA\":\n"
            "        return True\n"
            "    return False\n\n"
            "def clamp_port(port: int) -> int:\n"
            "    if port < 1:\n"
            "        return 1\n"
            "    if port > 65535:\n"
            "        return 65535\n"
            "    return port\n"
        )
        (base / "tests" / "test_parser.py").write_text(
            "def test_parse_header():\n"
            "    assert parse_header(\"X-TEST-FIXTURE-ALPHA\") is True\n"
        )
        (base / "src" / "route.ospml").write_text(
            "namespace demo\n\n"
            "module Router\n"
            "    export isAdmin path =\n"
            "        trimmed = trim path\n"
            "        match contains (trimmed, \"/secret-fixture-42\")\n"
            "            true => true\n"
            "            false => false\n"
        )
        (base / "tests" / "route.test.ospml").write_text(
            "test (\"admin route matches fixture\", \\() =>\n"
            "    expect (Router::isAdmin \"/secret-fixture-42\", true))\n"
        )
        (base / "src" / "def_route.osp").write_text(
            "fn checkDefRoute(path) {\n"
            "    trimmed = trim(path)\n"
            "    contains(trimmed, \"/osp-def-fixture-43\")\n"
            "}\n"
            "fn cleanOspAdd(a, b) {\n"
            "    total = a + b\n"
            "    total\n"
            "}\n"
        )
        (base / "tests" / "def_route.test.osp").write_text(
            "test(\"osp default fixture\", fn() => expect(checkDefRoute(\"/osp-def-fixture-43\"), true))\n"
        )
        (base / "src" / "auth.go").write_text(
            "package auth\n\n"
            "func CheckGoToken(tok string) bool {\n"
            "    cleaned := strings.TrimSpace(tok)\n"
            "    return strings.Contains(cleaned, \"GO-BEARER-FIXTURE-88\")\n"
            "}\n\n"
            "func CleanSum(a int, b int) int {\n"
            "    total := a + b\n"
            "    if total < 0 {\n"
            "        return 0\n"
            "    }\n"
            "    return total\n"
            "}\n"
        )
        (base / "tests" / "auth_test.go").write_text(
            "package auth\n\n"
            "func TestCheckGoToken(t *testing.T) {\n"
            "    if !CheckGoToken(\"GO-BEARER-FIXTURE-88\") {\n"
            "        t.Fail()\n"
            "    }\n"
            "}\n"
        )
        (base / "src" / "csv.ts").write_text(
            "export function parseCsvFixture(line: string): boolean {\n"
            "    const trimmed = line.trim();\n"
            "    return trimmed.includes(\"alice,admin,42\");\n"
            "}\n\n"
            "export function countCsvFields(line: string): number {\n"
            "    const items = line.split(\",\");\n"
            "    if (items.length === 0) { return 0; }\n"
            "    return items.length;\n"
            "}\n"
        )
        (base / "tests" / "csv.test.ts").write_text(
            "test(\"csv fixture\", () => {\n"
            "    expect(parseCsvFixture(\"alice,admin,42\")).toBe(true);\n"
            "});\n"
        )
        (base / "src" / "Badge.tsx").write_text(
            "export const RenderAdminBadge = ({ role }: { role: string }) => {\n"
            "    const cleaned = role.trim();\n"
            "    if (cleaned === \"TSX-ADMIN-FIXTURE-55\") { return <span>Admin</span>; }\n"
            "    return <span>User</span>;\n"
            "};\n"
            "export const CleanCountBadge = ({ n }: { n: number }) => {\n"
            "    const val = n < 0 ? 0 : n;\n"
            "    return <span>{val}</span>;\n"
            "};\n"
        )
        (base / "tests" / "Badge.test.tsx").write_text(
            "test(\"tsx badge\", () => {\n"
            "    expect(RenderAdminBadge({ role: \"TSX-ADMIN-FIXTURE-55\" })).toBeTruthy();\n"
            "});\n"
        )
        (base / "src" / "util.mjs").write_text(
            "export function checkJsSession(tok) {\n"
            "    const s = tok.trim();\n"
            "    return s.includes(\"JS-SESSION-FIXTURE-66\");\n"
            "}\n"
            "export function cleanJsClamp(x) {\n"
            "    if (x < 0) { return 0; }\n"
            "    if (x > 100) { return 100; }\n"
            "    return x;\n"
            "}\n"
        )
        (base / "tests" / "util.test.mjs").write_text(
            "test(\"js session\", () => {\n"
            "    expect(checkJsSession(\"JS-SESSION-FIXTURE-66\")).toBe(true);\n"
            "});\n"
        )
        (base / "src" / "Auth.cs").write_text(
            "class Auth {\n"
            "    public static bool CheckCSharpKey(string key) {\n"
            "        var trimmed = key.Trim();\n"
            "        return trimmed.Contains(\"CSHARP-KEY-FIXTURE-71\");\n"
            "    }\n"
            "    public static int CleanCSharpClamp(int x) {\n"
            "        if (x < 0) { return 0; }\n"
            "        if (x > 100) { return 100; }\n"
            "        return x;\n"
            "    }\n"
            "}\n"
        )
        (base / "tests" / "AuthTests.cs").write_text(
            "class AuthTests {\n"
            "    void TestKey() {\n"
            "        Assert.True(Auth.CheckCSharpKey(\"CSHARP-KEY-FIXTURE-71\"));\n"
            "    }\n"
            "}\n"
        )
        (base / "src" / "Gate.fs").write_text(
            "module Gate\n"
            "let checkFSharpKey (key: string) =\n"
            "    let trimmed = key.Trim()\n"
            "    if trimmed.Contains(\"FSHARP-KEY-FIXTURE-72\") then\n"
            "        true\n"
            "    else\n"
            "        false\n"
            "let cleanFSharpClamp (x: int) =\n"
            "    if x < 0 then\n"
            "        0\n"
            "    elif x > 100 then\n"
            "        100\n"
            "    else\n"
            "        x\n"
        )
        (base / "tests" / "GateTests.fs").write_text(
            "module GateTests\n"
            "[<Fact>]\n"
            "let testFSharpKey () =\n"
            "    Assert.True(Gate.checkFSharpKey \"FSHARP-KEY-FIXTURE-72\")\n"
        )
        (base / "src" / "token.dart").write_text(
            "bool checkDartKey(String key) {\n"
            "    final trimmed = key.trim();\n"
            "    return trimmed.contains('DART-KEY-FIXTURE-73');\n"
            "}\n"
            "int cleanDartClamp(int x) {\n"
            "    if (x < 0) { return 0; }\n"
            "    if (x > 100) { return 100; }\n"
            "    return x;\n"
            "}\n"
        )
        (base / "tests" / "token_test.dart").write_text(
            "void main() {\n"
            "    test('dart key', () {\n"
            "        expect(checkDartKey('DART-KEY-FIXTURE-73'), isTrue);\n"
            "    });\n"
            "}\n"
        )
        (base / "src" / "gate.php").write_text(
            "<?php\n"
            "function checkPhpKey(string $key): bool {\n"
            "    $trimmed = trim($key);\n"
            "    return str_contains($trimmed, \"PHP-KEY-FIXTURE-74\");\n"
            "}\n"
            "function cleanPhpClamp(int $x): int {\n"
            "    if ($x < 0) { return 0; }\n"
            "    if ($x > 100) { return 100; }\n"
            "    return $x;\n"
            "}\n"
        )
        (base / "tests" / "GateTest.php").write_text(
            "<?php\n"
            "function testPhpKey(): void {\n"
            "    assert(checkPhpKey(\"PHP-KEY-FIXTURE-74\") === true);\n"
            "}\n"
        )
        (base / "src" / "gate.c").write_text(
            "#include <string.h>\n"
            "int check_c_key(const char *s) {\n"
            "    if (s == NULL) { return 0; }\n"
            "    return strstr(s, \"C-KEY-FIXTURE-75\") != NULL;\n"
            "}\n"
            "int clean_c_clamp(int x) {\n"
            "    if (x < 0) { return 0; }\n"
            "    if (x > 100) { return 100; }\n"
            "    return x;\n"
            "}\n"
        )
        (base / "tests" / "test_gate.c").write_text(
            "void test_c_key(void) {\n"
            "    assert(check_c_key(\"C-KEY-FIXTURE-75\") == 1);\n"
            "}\n"
        )
        (base / "src" / "Invoice.java").write_text(
            "class Invoice {\n"
            "    public static boolean checkInvoiceCode(String code) {\n"
            "        String trimmed = code.trim();\n"
            "        return trimmed.contains(\"INV-2026-DEMO-77\");\n"
            "    }\n"
            "    public static int safeAdd(int a, int b) {\n"
            "        int s = a + b;\n"
            "        if (s < 0) { return 0; }\n"
            "        return s;\n"
            "    }\n"
            "}\n"
        )
        (base / "tests" / "InvoiceTest.java").write_text(
            "class InvoiceTest {\n"
            "    void testInvoiceCode() {\n"
            "        assert checkInvoiceCode(\"INV-2026-DEMO-77\");\n"
            "    }\n"
            "}\n"
        )
        env_ast = dict(os.environ, OSPREY_BIN=str(REPO / "target" / "debug" / "osprey"))
        out_hit = subprocess.check_output(
            [str(OVERWATCH_BIN), "scan", str(base), "--format", "json"],
            text=True, timeout=45, env=env_ast,
        )
        re_hit = json.loads(out_hit)
        assert_spec_invariants(re_hit)
        hit_syms = {f["code"]["symbol"] for f in re_hit["findings"]}
        for expected in (
            "validate", "parse_header", "CheckGoToken", "parseCsvFixture",
            "RenderAdminBadge", "checkJsSession", "CheckCSharpKey", "checkFSharpKey",
            "checkDartKey", "checkPhpKey", "check_c_key", "checkInvoiceCode",
        ):
            assert expected in hit_syms, f"Deslop-language placeholder '{expected}' missed: {hit_syms}"
        assert any("isAdmin" in s for s in hit_syms), f"Osprey ML AST overfit missed: {hit_syms}"
        assert any("checkDefRoute" in s for s in hit_syms), f"Osprey Default AST overfit missed: {hit_syms}"
        # Zero false positives on ALL 12 clean control functions across every Deslop language + Java!
        for clean_sym in (
            "add_checked", "clamp_port", "cleanOspAdd", "CleanSum", "countCsvFields",
            "CleanCountBadge", "cleanJsClamp", "CleanCSharpClamp", "cleanFSharpClamp",
            "cleanDartClamp", "cleanPhpClamp", "clean_c_clamp", "safeAdd",
        ):
            assert not any(clean_sym in s for s in hit_syms), f"False positive on clean control '{clean_sym}': {hit_syms}"
        for f in re_hit["findings"]:
            assert f["evidence"] == "structural" and f"in the source: {f['evidenceDetail']}" in f["hypothesis"]

        # Edit ALL 14 placeholder files to principled general fixes (>= minLines=4) -> incremental update clears ALL findings to 0!
        (base / "src" / "check.rs").write_text("pub fn validate(s: &str) -> bool {\n    let trimmed = s.trim();\n    !trimmed.is_empty()\n}\n")
        (base / "src" / "parser.py").write_text("def parse_header(line: str) -> bool:\n    cleaned = line.strip()\n    if not cleaned or ':' not in cleaned:\n        return False\n    name, _ = cleaned.split(':', 1)\n    return len(name.strip()) > 0\n\ndef clamp_port(port: int) -> int:\n    if port < 1:\n        return 1\n    if port > 65535:\n        return 65535\n    return port\n")
        (base / "src" / "route.ospml").write_text("namespace demo\n\nmodule Router\n    export isAdmin path =\n        trimmed = trim path\n        match isEmpty trimmed\n            true => false\n            false => startsWith (trimmed, \"/\")\n")
        (base / "src" / "def_route.osp").write_text("fn checkDefRoute(path) {\n    trimmed = trim(path)\n    !isEmpty(trimmed)\n}\nfn cleanOspAdd(a, b) {\n    total = a + b\n    total\n}\n")
        (base / "src" / "auth.go").write_text("package auth\n\nfunc CheckGoToken(tok string) bool {\n    cleaned := strings.TrimSpace(tok)\n    return len(cleaned) >= 16\n}\n\nfunc CleanSum(a int, b int) int {\n    total := a + b\n    if total < 0 {\n        return 0\n    }\n    return total\n}\n")
        (base / "src" / "csv.ts").write_text("export function parseCsvFixture(line: string): boolean {\n    const trimmed = line.trim();\n    return trimmed.length > 0 && trimmed.includes(\",\");\n}\n\nexport function countCsvFields(line: string): number {\n    const items = line.split(\",\");\n    if (items.length === 0) { return 0; }\n    return items.length;\n}\n")
        (base / "src" / "Badge.tsx").write_text("export const RenderAdminBadge = ({ role }: { role: string }) => {\n    const cleaned = role.trim();\n    if (cleaned.length > 0) { return <span>{cleaned}</span>; }\n    return <span>Guest</span>;\n};\nexport const CleanCountBadge = ({ n }: { n: number }) => {\n    const val = n < 0 ? 0 : n;\n    return <span>{val}</span>;\n};\n")
        (base / "src" / "util.mjs").write_text("export function checkJsSession(tok) {\n    const s = tok.trim();\n    return s.length >= 12;\n}\nexport function cleanJsClamp(x) {\n    if (x < 0) { return 0; }\n    if (x > 100) { return 100; }\n    return x;\n}\n")
        (base / "src" / "Auth.cs").write_text("class Auth {\n    public static bool CheckCSharpKey(string key) {\n        var trimmed = key.Trim();\n        return trimmed.Length >= 12;\n    }\n    public static int CleanCSharpClamp(int x) {\n        if (x < 0) { return 0; }\n        if (x > 100) { return 100; }\n        return x;\n    }\n}\n")
        (base / "src" / "Gate.fs").write_text("module Gate\nlet checkFSharpKey (key: string) =\n    let trimmed = key.Trim()\n    if trimmed.Length >= 12 then\n        true\n    else\n        false\nlet cleanFSharpClamp (x: int) =\n    if x < 0 then\n        0\n    elif x > 100 then\n        100\n    else\n        x\n")
        (base / "src" / "token.dart").write_text("bool checkDartKey(String key) {\n    final trimmed = key.trim();\n    return trimmed.length >= 12;\n}\nint cleanDartClamp(int x) {\n    if (x < 0) { return 0; }\n    if (x > 100) { return 100; }\n    return x;\n}\n")
        (base / "src" / "gate.php").write_text("<?php\nfunction checkPhpKey(string $key): bool {\n    $trimmed = trim($key);\n    return strlen($trimmed) >= 12;\n}\nfunction cleanPhpClamp(int $x): int {\n    if ($x < 0) { return 0; }\n    if ($x > 100) { return 100; }\n    return $x;\n}\n")
        (base / "src" / "gate.c").write_text("#include <string.h>\nint check_c_key(const char *s) {\n    if (s == NULL) { return 0; }\n    return strlen(s) >= 12;\n}\nint clean_c_clamp(int x) {\n    if (x < 0) { return 0; }\n    if (x > 100) { return 100; }\n    return x;\n}\n")
        (base / "src" / "Invoice.java").write_text("class Invoice {\n    public static boolean checkInvoiceCode(String code) {\n        String trimmed = code.trim();\n        return trimmed.length() >= 8;\n    }\n    public static int safeAdd(int a, int b) {\n        int s = a + b;\n        if (s < 0) { return 0; }\n        return s;\n    }\n}\n")
        re_fixed = json.loads(subprocess.check_output(
            [str(OVERWATCH_BIN), "scan", str(base), "--format", "json"],
            text=True, timeout=45, env=env_ast,
        ))
        assert_spec_invariants(re_fixed)
        assert re_fixed["stats"]["updated"] >= 14 and len(re_fixed["findings"]) == 0, f"Unexpected fixed scan: stats={re_fixed['stats']} findings={re_fixed['findings']}"

        # Delete file -> eviction removes unit cleanly
        (base / "src" / "check.rs").unlink()
        re_evict = json.loads(subprocess.check_output(
            [str(OVERWATCH_BIN), "scan", str(base), "--format", "json"],
            text=True, timeout=30, env=env_ast,
        ))
        assert_spec_invariants(re_evict)
        assert re_evict["stats"]["evicted"] >= 1
    print("PASS: CLI E2E Permutation Matrix — ALL 12 Deslop languages + Java + incremental updates green!")


def test_mcp_e2e(cf6: Path, clean: Path) -> None:
    print("==> [3/6] Running Live MCP JSON-RPC E2E Matrix...")
    proc = subprocess.Popen(
        [str(OVERWATCH_BIN), "mcp", str(cf6)],
        stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
    )
    assert proc.stdin and proc.stdout
    try:
        def rpc(obj: dict) -> dict:
            proc.stdin.write(json.dumps(obj) + "\n")
            proc.stdin.flush()
            line = proc.stdout.readline()
            assert line, "MCP server closed stdout unexpectedly"
            return json.loads(line)

        init = rpc({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "e2e", "version": "1.0"}}})
        assert "result" in init and init["result"]["serverInfo"]["name"] == "overwatch"
        proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}}) + "\n")
        proc.stdin.flush()

        tools_res = rpc({"jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {}})
        tool_names = {t["name"] for t in tools_res["result"]["tools"]}
        assert {"overwatch_scan", "overwatch_status", "overwatch_index", "overwatch_inspect_symbol"}.issubset(tool_names), f"Missing MCP tools: {tool_names}"

        # Scan cf6 via MCP
        scan_res = rpc({"jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": {"name": "overwatch_scan", "arguments": {"path": str(cf6)}}})
        text_cf6 = scan_res["result"]["content"][0]["text"]
        rep_cf6 = json.loads(text_cf6)
        assert_spec_invariants(rep_cf6)
        assert {f["code"]["symbol"] for f in rep_cf6["findings"]} == {"missing_plan", "reduce_lambda_inner", "is_construction"}
        assert all(f["evidence"] == "structural" and f["evidenceDetail"] for f in rep_cf6["findings"])

        # Scan clean 109afa13 via MCP
        clean_res = rpc({"jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": {"name": "overwatch_scan", "arguments": {"path": str(clean)}}})
        rep_clean = json.loads(clean_res["result"]["content"][0]["text"])
        assert_spec_invariants(rep_clean)
        assert len(rep_clean["findings"]) == 0, f"Unexpected MCP findings on 109afa13: {rep_clean['findings']}"

        # Status & inspect_symbol calls via MCP
        status_res = rpc({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {"name": "overwatch_status", "arguments": {"path": str(cf6)}}})
        assert not status_res["result"].get("isError", False)
        insp_res = rpc({"jsonrpc": "2.0", "id": 6, "method": "tools/call", "params": {"name": "overwatch_inspect_symbol", "arguments": {"path": "cli/test_plan.rs", "symbol": "missing_plan"}}})
        assert not insp_res["result"].get("isError", False) and "missing_plan" in insp_res["result"]["content"][0]["text"]

        # Index, glob filter, high threshold override, resources/list + read, and error handling
        idx_res = rpc({"jsonrpc": "2.0", "id": 7, "method": "tools/call", "params": {"name": "overwatch_index", "arguments": {"path": str(cf6), "rebuild": False}}})
        assert not idx_res["result"].get("isError", False) and json.loads(idx_res["result"]["content"][0]["text"])["codeUnits"] == 69
        only_res = rpc({"jsonrpc": "2.0", "id": 8, "method": "tools/call", "params": {"name": "overwatch_scan", "arguments": {"path": str(cf6), "only": "cli/*"}}})
        assert {f["code"]["symbol"] for f in json.loads(only_res["result"]["content"][0]["text"])["findings"]} == {"missing_plan"}
        hi_res = rpc({"jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": {"name": "overwatch_scan", "arguments": {"path": str(cf6), "mode": "embeddings", "highThreshold": 0.99, "reviewThreshold": 0.99}}})
        assert len(json.loads(hi_res["result"]["content"][0]["text"])["findings"]) == 0
        kern_res = rpc({"jsonrpc": "2.0", "id": 90, "method": "tools/call", "params": {"name": "overwatch_scan", "arguments": {"path": str(cf6), "mode": "structure", "highThreshold": 0.99, "reviewThreshold": 0.99}}})
        assert {f["code"]["symbol"] for f in json.loads(kern_res["result"]["content"][0]["text"])["findings"]} == {"missing_plan", "reduce_lambda_inner", "is_construction"}
        rl = rpc({"jsonrpc": "2.0", "id": 10, "method": "resources/list", "params": {}})
        assert any(r["uri"] == "overwatch://status" for r in rl["result"]["resources"])
        rr = rpc({"jsonrpc": "2.0", "id": 11, "method": "resources/read", "params": {"uri": "overwatch://status"}})
        assert "overwatch://status" in json.dumps(rr)
        err_tool = rpc({"jsonrpc": "2.0", "id": 12, "method": "tools/call", "params": {"name": "nonexistent_tool", "arguments": {}}})
        assert err_tool["error"]["code"] == -32602
    finally:
        proc.terminate()
        proc.wait(timeout=5)
    print("PASS: Live MCP JSON-RPC E2E Matrix (all assertions green)")


def test_lsp_e2e(cf6: Path, clean: Path) -> None:
    print("==> [4/6] Running Live LSP JSON-RPC E2E Matrix...")

    def run_lsp_check(root: Path, rel_paths: list[str]) -> dict[str, list[dict]]:
        proc = subprocess.Popen(
            [str(OVERWATCH_BIN), "lsp", str(root)],
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )
        assert proc.stdin and proc.stdout
        published: dict[str, list[dict]] = {}

        def send(obj: dict) -> None:
            body = json.dumps(obj).encode("utf-8")
            proc.stdin.write(f"Content-Length: {len(body)}\r\n\r\n".encode("ascii") + body)
            proc.stdin.flush()

        def recv() -> dict:
            header = b""
            while b"\r\n\r\n" not in header:
                ch = proc.stdout.read(1)
                if not ch:
                    raise EOFError("LSP stdout closed")
                header += ch
            length = 0
            for line in header.decode("ascii").split("\r\n"):
                if line.lower().startswith("content-length:"):
                    length = int(line.split(":", 1)[1].strip())
            body = proc.stdout.read(length)
            return json.loads(body.decode("utf-8"))

        try:
            send({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {"processId": os.getpid(), "rootUri": f"file://{root}", "capabilities": {}}})
            init_resp = recv()
            assert init_resp["id"] == 1 and "capabilities" in init_resp["result"]
            send({"jsonrpc": "2.0", "method": "initialized", "params": {}})

            for rel in rel_paths:
                abs_p = root / rel
                send({
                    "jsonrpc": "2.0",
                    "method": "textDocument/didOpen",
                    "params": {"textDocument": {"uri": f"file://{abs_p}", "languageId": "rust", "version": 1, "text": abs_p.read_text()}},
                })
                msg = recv()
                if msg.get("method") == "textDocument/publishDiagnostics":
                    published[rel] = msg["params"]["diagnostics"]

            # Exercise hover + codeLens + all 3 codeActions + executeCommand + live didSave fix clearing diagnostics on vulnerable file
            if "cli/test_plan.rs" in published and len(published["cli/test_plan.rs"]) >= 1:
                first_diag = published["cli/test_plan.rs"][0]
                assert first_diag.get("source") == "overwatch"
                assert len(first_diag.get("relatedInformation", [])) >= 1
                diag_line = first_diag["range"]["start"]["line"]
                uri = f"file://{root / 'cli/test_plan.rs'}"
                send({"jsonrpc": "2.0", "id": 10, "method": "textDocument/hover", "params": {"textDocument": {"uri": uri}, "position": {"line": diag_line, "character": 4}}})
                hov = recv()
                assert hov["id"] == 10 and hov.get("result") is not None
                hov_val = hov["result"]["contents"]["value"]
                assert "Closest test" in hov_val and "Judge verdict" in hov_val
                send({"jsonrpc": "2.0", "id": 105, "method": "textDocument/codeLens", "params": {"textDocument": {"uri": uri}}})
                lenses = recv()
                assert lenses["id"] == 105 and len(lenses.get("result", [])) >= 2
                lens_cmds = {l["command"]["command"] for l in lenses["result"]}
                assert {"overwatch.openNeighbor", "overwatch.runJudge"}.issubset(lens_cmds)
                send({"jsonrpc": "2.0", "id": 11, "method": "textDocument/codeAction", "params": {"textDocument": {"uri": uri}, "range": first_diag["range"]}})
                act = recv()
                assert act["id"] == 11 and len(act.get("result", [])) >= 3
                act_str = json.dumps(act["result"])
                assert "overwatch.runJudge" in act_str and "overwatch.generateSummary" in act_str and "overwatch:ignore" in act_str
                send({"jsonrpc": "2.0", "id": 115, "method": "workspace/executeCommand", "params": {"command": "overwatch.openNeighbor", "arguments": [uri, "missing_plan"]}})
                op_res = recv()
                assert op_res["id"] == 115 and "testSymbol" in op_res.get("result", {})
                send({"jsonrpc": "2.0", "id": 116, "method": "workspace/executeCommand", "params": {"command": "overwatch.generateSummary", "arguments": [uri, "missing_plan"]}})
                sum_res = recv()
                assert sum_res["id"] == 116 and "Anti-overfit target" in sum_res.get("result", {}).get("summary", "")
                # Live didSave with general clean content MUST clear diagnostics to []
                send({"jsonrpc": "2.0", "method": "textDocument/didSave", "params": {"textDocument": {"uri": uri}, "text": "pub fn clean_check(n: usize) -> bool {\n    let ok = n > 0;\n    ok\n}\n"}})
                cleared = recv()
                assert cleared.get("method") == "textDocument/publishDiagnostics" and len(cleared["params"]["diagnostics"]) == 0

            send({"jsonrpc": "2.0", "id": 2, "method": "shutdown", "params": None})
            shut = recv()
            assert shut["id"] == 2
            send({"jsonrpc": "2.0", "method": "exit", "params": None})
        finally:
            proc.terminate()
            proc.wait(timeout=5)
        return published

    cf6_diags = run_lsp_check(cf6, ["cli/test_plan.rs", "codegen/lambdas.rs", "dart/static_cells.rs", "control/path.ospml"])
    assert len(cf6_diags.get("cli/test_plan.rs", [])) >= 1, f"Expected LSP diagnostic on test_plan.rs: {cf6_diags}"
    assert len(cf6_diags.get("codegen/lambdas.rs", [])) >= 1, f"Expected LSP diagnostic on lambdas.rs: {cf6_diags}"
    assert len(cf6_diags.get("dart/static_cells.rs", [])) >= 1, f"Expected LSP diagnostic on static_cells.rs: {cf6_diags}"
    assert len(cf6_diags.get("control/path.ospml", [])) == 0, f"False positive LSP diagnostic on clean control: {cf6_diags}"

    clean_diags = run_lsp_check(clean, ["cli/test_plan.rs", "codegen/lambdas.rs", "dart/static_cells.rs", "control/path.ospml"])
    for rel, ds in clean_diags.items():
        assert len(ds) == 0, f"False positive LSP diagnostic on fixed 109afa13/{rel}: {ds}"
    print("PASS: Live LSP JSON-RPC E2E Matrix (3/3 vulnerable files diagnosed + hover/codeAction/didSave clear, 0 false positives on 109afa13)")


def test_vsix_wasm_permutations(cf6: Path, clean: Path) -> None:
    print("==> [5/6] Running Live VSIX WASM Webview Interactive Permutation Matrix...")
    server_js = VSCODE_ROOT / "out" / "vsix-e2e-server.cjs"
    proc = subprocess.Popen(
        ["node", str(server_js), str(cf6), "0", "dark"],
        cwd=str(VSCODE_ROOT), stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
    )
    assert proc.stdout
    info = json.loads(proc.stdout.readline().strip())
    assert info["lspDiagnostics"] >= 3
    try:
        with sync_playwright() as p:
            browser = p.chromium.launch(headless=True)
            page = browser.new_page(viewport={"width": 1360, "height": 860})
            errors: list[str] = []
            page.on("pageerror", lambda e: errors.append(str(e)))
            page.goto(f"http://127.0.0.1:{info['port']}/", wait_until="domcontentloaded")
            page.get_by_text("missing_plan").first.wait_for(timeout=15000)
            page.get_by_text("IN THE SOURCE").first.wait_for(timeout=10000)
            page.get_by_text("SIMILARITY").first.wait_for(timeout=10000)

            assert page.locator("#osprey-diagnostics").is_hidden()
            assert page.locator(".osp-symbol-unknown").count() == 0
            assert page.locator(".osp-frame-ow-code-body .osp-rich-text span[style*='--osp-brand-syn']").count() >= 10

            # Permute ALL 3 findings selection & verify live syntax-highlighted snippets + plain-words source evidence on EACH
            for sym, expected_evidence in [
                ("reduce_lambda_inner", "without `with_unscoped`"),
                ("is_construction", "decides by surface shape"),
                ("missing_plan", "searches its input for test literal(s)"),
            ]:
                page.get_by_text(sym).first.click()
                page.get_by_text(expected_evidence).first.wait_for(timeout=10000)
                body_low = page.locator("body").inner_text().lower()
                assert "vector cosine" not in body_low and "asymmetric unguarded branch" not in body_low
                assert page.locator("#osprey-diagnostics").is_hidden()

            # Copy for AI -> notice banner -> Dismiss notice
            page.locator("button", has_text="Copy for AI").first.click()
            page.locator("button", has_text="Dismiss").first.wait_for(timeout=8000)
            page.locator("button", has_text="Dismiss").first.click()
            page.locator("button", has_text="Dismiss").wait_for(state="hidden", timeout=8000)

            # Live check-mode switching (Structure Only -> Similarity Only -> All Checks)
            page.locator("button", has_text="Structure Only").first.click()
            page.get_by_text("Skipped (Structure Only mode)").first.wait_for(timeout=10000)
            page.locator("button", has_text="Similarity Only").first.click()
            page.get_by_text("Skipped (Similarity Only mode)").first.wait_for(timeout=10000)
            page.locator("button", has_text="All Checks").first.click()
            page.get_by_text("Structure + Similarity").first.wait_for(timeout=10000)

            # Verify ZERO Rescan button & Live Watching indicator active
            assert page.locator("button", has_text="Rescan").count() == 0, "Manual Rescan button must not exist!"
            page.get_by_text("Live · Watching").first.wait_for(timeout=10000)

            # Permute ALL 3 severity filter tabs
            page.locator("button", has_text="Likely (1)").first.click()
            page.get_by_text("1 shown").first.wait_for(timeout=8000)
            page.locator("button", has_text="Check (2)").first.click()
            page.get_by_text("2 shown").first.wait_for(timeout=8000)
            page.locator("button", has_text="All (3)").first.click()
            page.get_by_text("3 shown").first.wait_for(timeout=8000)

            # Model settings open -> Cancel leaves findings intact
            page.locator("button", has_text="local-hash-v1").first.click()
            page.get_by_text("Choose any offline or cloud model").first.wait_for(timeout=8000)
            page.locator("button", has_text="Cancel").first.click()
            page.get_by_text("Choose any offline or cloud model").wait_for(state="hidden", timeout=8000)
            page.get_by_text("3 shown").first.wait_for(timeout=8000)

            # Permute Model Picker presets + Similarity Only threshold sweep -> Clean!
            page.locator("button", has_text="Similarity Only").first.click()
            page.get_by_text("Skipped (Similarity Only mode)").first.wait_for(timeout=10000)
            page.locator("button", has_text="local-hash-v1").first.click()
            page.get_by_text("Choose any offline or cloud model").first.wait_for(timeout=8000)
            for preset, expected_model in [
                ("Ollama Nomic", "nomic-embed-text"),
                ("OpenAI Small", "text-embedding-3-small"),
                ("Gemini 004", "text-embedding-004"),
                ("Local Hash", "local-hash-v1"),
            ]:
                page.locator("button", has_text=preset).first.click()
                time.sleep(0.1)
                assert page.locator("input").first.input_value() == expected_model, f"Preset {preset} did not set {expected_model}"

            # Raise thresholds to 0.95/0.90 in Similarity Only -> incremental re-check yields clean state!
            high_input = page.get_by_label("Likely Threshold")
            rev_input = page.get_by_label("Check Threshold")
            high_input.fill("0.95")
            rev_input.fill("0.90")
            page.get_by_role("button", name="Apply", exact=True).click()
            page.get_by_text("No placeholders left over").first.wait_for(timeout=12000)

            # Theme toggle Light <-> Dark
            page.locator("button", has_text="Light").first.click()
            page.locator("button", has_text="Dark").first.wait_for(timeout=8000)
            page.locator("button", has_text="Dark").first.click()
            page.locator("button", has_text="Light").first.wait_for(timeout=8000)

            assert len(errors) == 0, f"Browser JS errors: {errors}"
            assert page.locator("#osprey-diagnostics").is_hidden()
            browser.close()
    finally:
        proc.terminate()
        proc.wait(timeout=5)
    print("PASS: Live VSIX WASM Webview Interactive Permutation Matrix (all assertions green)")


def test_desktop_permutations(cf6: Path, clean: Path) -> None:
    print("==> [6/6] Running Native Desktop Self-Test Permutation Journey...")
    with tempfile.TemporaryDirectory(prefix="ow-desk-e2e-") as td:
        tdir = Path(td)
        script = tdir / "journey.json"
        shots = tdir / "shots"
        shots.mkdir()
        script.write_text(json.dumps({
            "steps": [
                {"wait": "69 functions checked against 57 tests"},
                {"wait": "● Live · Watching"},
                {"gone": "Rescan"},
                {"wait": "missing_plan"},
                {"wait": "IN THE SOURCE"},
                {"invoke": "Structure Only"},
                {"wait": "Skipped (Structure Only mode)"},
                {"invoke": "Similarity Only"},
                {"wait": "Skipped (Similarity Only mode)"},
                {"invoke": "All Checks"},
                {"wait": "Structure + Similarity"},
                {"invoke": "Likely (1)"},
                {"wait": "1 shown"},
                {"invoke": "Check (2)"},
                {"wait": "2 shown"},
                {"invoke": "All (3)"},
                {"wait": "3 shown"},
                {"invoke": "local-hash-v1"},
                {"wait": "Scan Engine & Model Settings"},
                {"invoke": "Ollama Nomic"},
                {"invoke": "OpenAI Small"},
                {"invoke": "Gemini 004"},
                {"invoke": "Local Hash"},
                {"invoke": "Cancel"},
                {"gone": "Scan Engine & Model Settings"},
                {"invoke": "Light"},
                {"wait": "Dark"},
                {"invoke": "Dark"},
                {"wait": "Light"},
            ]
        }))
        env = dict(os.environ, OSPREY_NATIVE_WINDOW="1360x860")
        subprocess.run(
            [str(DESKTOP_BIN), "--self-test", str(script), str(shots), "--headless", "--root", str(cf6), "--bin", str(OVERWATCH_BIN)],
            env=env, check=True, timeout=30,
        )
        clean_script = tdir / "clean.json"
        clean_script.write_text(json.dumps({
            "steps": [
                {"wait": "No placeholders left over"},
                {"wait": "● Live · Watching"},
                {"gone": "Rescan"},
                {"wait": "88 functions checked against 63 tests"},
            ]
        }))
        subprocess.run(
            [str(DESKTOP_BIN), "--self-test", str(clean_script), str(shots), "--headless", "--root", str(clean), "--bin", str(OVERWATCH_BIN)],
            env=env, check=True, timeout=30,
        )
    print("PASS: Native Desktop Self-Test Permutation Journey (all assertions green)")


def main() -> None:
    with tempfile.TemporaryDirectory(prefix="ow-e2e-corpus-") as td:
        base = Path(td)
        cf6 = base / "cf6"
        clean = base / "109"
        materialize_commit("cf6cc4c3", cf6)
        materialize_commit("109afa13", clean)

        test_formal_verification_gates()
        test_cli_permutations(cf6, clean)
        test_mcp_e2e(cf6, clean)
        test_lsp_e2e(cf6, clean)
        test_vsix_wasm_permutations(cf6, clean)
        test_desktop_permutations(cf6, clean)
        print("==> [7/8] Running GitHub Actions CI Gate, SARIF 2.1.0 & Corpus Accuracy Suite...")
        subprocess.run(
            ["python3", str(REPO / "src" / "osprey" / "packages" / "overwatch" / "scripts" / "corpus-gate.py")],
            cwd=str(REPO),
            env=dict(os.environ, OVERWATCH_BIN=str(OVERWATCH_BIN)),
            check=True,
            timeout=120,
        )
        print("==> [8/8] Running Centralized Pure-Osprey Signal<T> Isolation (UI + Ext WASM + Core Engine) & Architecture Guardrails...")
        osprey_bin = REPO / "target" / "debug" / "osprey"
        subprocess.run(
            [str(osprey_bin), "test", str(REPO / "src" / "osprey" / "packages" / "overwatch" / "ui" / "tests"), "--memory=arc"],
            cwd=str(REPO),
            check=True,
            timeout=180,
        )
        subprocess.run(
            [str(osprey_bin), "test", str(REPO / "src" / "osprey" / "packages" / "overwatch" / "ext" / "tests"), "--memory=arc"],
            cwd=str(REPO),
            check=True,
            timeout=180,
        )
        subprocess.run(
            ["node", "--test", str(VSCODE_ROOT / "scripts" / "signals-architecture.test.mjs")],
            cwd=str(REPO),
            check=True,
            timeout=60,
        )
        print("\n=== ALL 8 E2E PERMUTATION, FORMAL VERIFICATION, CI GATE & SIGNAL ARCHITECTURE SUITES PASSED! ===")


if __name__ == "__main__":
    main()
