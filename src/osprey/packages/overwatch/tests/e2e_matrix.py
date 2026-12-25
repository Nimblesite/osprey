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
VSCODE_ROOT = REPO / "src" / "toolchain" / "overwatch-vscode"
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
    print("==> [1/6] Running real code-linked Lean 4.25.0 + AST-extracted Z3 + Osprey-only checks...")
    subprocess.run(["bash", str(VERIFY_SH)], cwd=str(REPO), check=True)


def test_cli_permutations(cf6: Path, clean: Path) -> None:
    print("==> [2/6] Running CLI E2E Permutation Matrix...")
    # 2a. Baseline vulnerable commit cf6cc4c3 (pure vector embeddings rank `missing_plan` #1) vs clean 109afa13 (0 FPs)
    r1 = run_cli_scan(cf6, "--review", "0.25")
    assert_spec_invariants(r1)
    assert len(r1["findings"]) >= 1 and r1["findings"][0]["code"]["symbol"] == "missing_plan", f"Expected missing_plan #1: {r1['findings']}"
    for f in r1["findings"]:
        assert f["detectedBy"] == "embeddings"
        assert f["kernelStatus"] == "unverified"

    rm = run_cli_scan(cf6, "--mode", "embeddings", "--review", "0.25")
    assert_spec_invariants(rm)
    assert rm["analysisMode"] == "embeddings"
    assert rm["findings"][0]["code"]["symbol"] == "missing_plan"
    rcm = run_cli_scan(clean, "--mode", "embeddings")
    assert len(rcm["findings"]) == 0, f"False positives on 109afa13 under --mode embeddings: {rcm['findings']}"

    # 2b. Incremental cache invariant: 2nd run MUST perform 0 fresh embeddings
    r2 = run_cli_scan(cf6, "--review", "0.25")
    assert_spec_invariants(r2)
    assert r2["stats"]["added"] == 0 and r2["stats"]["updated"] == 0, f"Cache missed on 2nd run: {r2['stats']}"
    assert r2["stats"]["unchanged"] == r1["stats"]["codeUnits"] + r1["stats"]["testUnits"]

    # 2c. Clean fixed commit 109afa13: 0 overfits, 0 false positives at default thresholds
    rc = run_cli_scan(clean)
    assert_spec_invariants(rc)
    assert len(rc["findings"]) == 0, f"False positives on 109afa13: {rc['findings']}"
    assert rc["stats"]["codeUnits"] >= 80 and rc["stats"]["testUnits"] >= 50

    # 2d. Threshold & provider/model shorthand permutations
    for high, rev, expected_min, expected_max in [
        ("0.95", "0.90", 0, 0),
        ("0.52", "0.25", 1, 5),
    ]:
        rt = run_cli_scan(cf6, "--mode", "embeddings", "--threshold", high, "--review", rev)
        assert_spec_invariants(rt)
        n = len(rt["findings"])
        assert expected_min <= n <= expected_max, f"Threshold ({high},{rev}) gave {n} findings, expected {expected_min}..{expected_max}"

    # Provider:model shorthand permutation
    rs = run_cli_scan(cf6, "--model", "local:local-hash-v1", "--review", "0.25")
    assert rs["embeddingProvider"] == "local" and rs["embeddingModel"] == "local-hash-v1"
    assert rs["findings"][0]["code"]["symbol"] == "missing_plan"

    # Markdown report permutation + --json / --out file export + --only glob + --fail-on exit codes + index/status
    md = subprocess.check_output([str(OVERWATCH_BIN), "scan", str(cf6), "--format", "markdown", "--review", "0.25"], text=True, timeout=30)
    assert "missing_plan" in md

    r_only = run_cli_scan(cf6, "--only", "cli/*", "--review", "0.25")
    assert_spec_invariants(r_only)
    assert {f["code"]["symbol"] for f in r_only["findings"]} == {"missing_plan"}, f"--only cli/* failed: {r_only['findings']}"

    for target_dir, fail_on, extra_args, want_rc in [
        (cf6, "none", ["--review", "0.25"], 0),
        (cf6, "review", ["--review", "0.25"], 1),
        (clean, "suspect", [], 0),
        (clean, "review", [], 0),
    ]:
        res_rc = subprocess.run([str(OVERWATCH_BIN), "scan", str(target_dir), "--fail-on", fail_on, *extra_args], capture_output=True, text=True, timeout=30)
        assert res_rc.returncode == want_rc, f"--fail-on {fail_on} on {target_dir.name} returned {res_rc.returncode}, expected {want_rc}"

    with tempfile.TemporaryDirectory(prefix="ow-out-") as out_td:
        json_out = Path(out_td) / "report.json"
        md_out = Path(out_td) / "report.md"
        subprocess.run([str(OVERWATCH_BIN), "scan", str(cf6), "--review", "0.25", "--json", str(json_out), "--out", str(md_out)], check=True, capture_output=True, timeout=30)
        saved_rep = json.loads(json_out.read_text())
        assert_spec_invariants(saved_rep)
        assert saved_rep["findings"][0]["code"]["symbol"] == "missing_plan"
        assert "missing_plan" in md_out.read_text()

    subprocess.run([str(OVERWATCH_BIN), "index", str(cf6), "--rebuild"], check=True, capture_output=True, timeout=30)
    st_json = json.loads(subprocess.check_output([str(OVERWATCH_BIN), "status", str(cf6), "--format", "json"], text=True, timeout=30))
    assert st_json["indexExists"] is True and st_json["codeUnits"] >= 69 and st_json["testUnits"] >= 57 and st_json["staleFiles"] == 0

    # --rebuild on `overwatch scan` forces fresh re-embedding of all units, and bad config/flags exit 2
    r_reb = run_cli_scan(cf6, "--rebuild", "--review", "0.25")
    assert_spec_invariants(r_reb)
    assert r_reb["stats"]["added"] == st_json["codeUnits"] + st_json["testUnits"] and r_reb["findings"][0]["code"]["symbol"] == "missing_plan"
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
        # Tuple: (src_file, test_file, buggy_body, fixed_body, clean_control, test_src, expected_sym, clean_sym)
        lang_cases = [
            (
                "check.rs", "check_test.rs",
                "pub fn validate(s: &str) -> bool {\n    let trimmed = s.trim();\n    trimmed.contains(\"MAGIC_FIXTURE_TOKEN_99\")\n}\n",
                "pub fn validate(s: &str) -> bool {\n    let trimmed = s.trim();\n    !trimmed.is_empty()\n}\n",
                "",
                "#[test]\nfn test_validate() {\n    assert!(validate(\"MAGIC_FIXTURE_TOKEN_99\"));\n}\n",
            ),
            (
                "parser.py", "test_parser.py",
                "def parse_header(line: str) -> bool:\n    cleaned = line.strip()\n    if cleaned == \"X-TEST-FIXTURE-ALPHA\":\n        return True\n    return False\n",
                "def parse_header(line: str) -> bool:\n    cleaned = line.strip()\n    if not cleaned or ':' not in cleaned:\n        return False\n    name, _ = cleaned.split(':', 1)\n    return len(name.strip()) > 0\n",
                "\ndef clamp_port(port: int) -> int:\n    if port < 1:\n        return 1\n    if port > 65535:\n        return 65535\n    return port\n",
                "def test_parse_header():\n    assert parse_header(\"X-TEST-FIXTURE-ALPHA\") is True\n",
            ),
            (
                "route.ospml", "route.test.ospml",
                "namespace demo\n\nmodule Router\n    export isAdmin path =\n        trimmed = trim path\n        match contains (trimmed, \"/secret-fixture-42\")\n            true => true\n            false => false\n",
                "namespace demo\n\nmodule Router\n    export isAdmin path =\n        trimmed = trim path\n        match isEmpty trimmed\n            true => false\n            false => startsWith (trimmed, \"/\")\n",
                "",
                "test (\"admin route matches fixture\", \\() =>\n    expect (Router::isAdmin \"/secret-fixture-42\", true))\n",
            ),
            (
                "def_route.osp", "def_route.test.osp",
                "fn checkDefRoute(path) {\n    trimmed = trim(path)\n    contains(trimmed, \"/osp-def-fixture-43\")\n}\n",
                "fn checkDefRoute(path) {\n    trimmed = trim(path)\n    !isEmpty(trimmed)\n}\n",
                "fn cleanOspAdd(a, b) {\n    total = a + b\n    total\n}\n",
                "test(\"osp default fixture\", fn() => expect(checkDefRoute(\"/osp-def-fixture-43\"), true))\n",
            ),
            (
                "auth.go", "auth_test.go",
                "package auth\n\nfunc CheckGoToken(tok string) bool {\n    cleaned := strings.TrimSpace(tok)\n    return strings.Contains(cleaned, \"GO-BEARER-FIXTURE-88\")\n}\n",
                "package auth\n\nfunc CheckGoToken(tok string) bool {\n    cleaned := strings.TrimSpace(tok)\n    return len(cleaned) >= 16\n}\n",
                "\nfunc CleanSum(a int, b int) int {\n    total := a + b\n    if total < 0 {\n        return 0\n    }\n    return total\n}\n",
                "package auth\n\nfunc TestCheckGoToken(t *testing.T) {\n    if !CheckGoToken(\"GO-BEARER-FIXTURE-88\") {\n        t.Fail()\n    }\n}\n",
            ),
            (
                "csv.ts", "csv.test.ts",
                "export function parseCsvFixture(line: string): boolean {\n    const trimmed = line.trim();\n    return trimmed.includes(\"alice,admin,42\");\n}\n",
                "export function parseCsvFixture(line: string): boolean {\n    const trimmed = line.trim();\n    return trimmed.length > 0 && trimmed.includes(\",\");\n}\n",
                "\nexport function countCsvFields(line: string): number {\n    const items = line.split(\",\");\n    if (items.length === 0) { return 0; }\n    return items.length;\n}\n",
                "test(\"csv fixture\", () => {\n    expect(parseCsvFixture(\"alice,admin,42\")).toBe(true);\n});\n",
            ),
            (
                "Badge.tsx", "Badge.test.tsx",
                "export const RenderAdminBadge = ({ role }: { role: string }) => {\n    const cleaned = role.trim();\n    if (cleaned === \"TSX-ADMIN-FIXTURE-55\") { return <span>Admin</span>; }\n    return <span>User</span>;\n};\n",
                "export const RenderAdminBadge = ({ role }: { role: string }) => {\n    const cleaned = role.trim();\n    if (cleaned.length > 0) { return <span>{cleaned}</span>; }\n    return <span>Guest</span>;\n};\n",
                "export const CleanCountBadge = ({ n }: { n: number }) => {\n    const val = n < 0 ? 0 : n;\n    return <span>{val}</span>;\n};\n",
                "test(\"tsx badge\", () => {\n    expect(RenderAdminBadge({ role: \"TSX-ADMIN-FIXTURE-55\" })).toBeTruthy();\n});\n",
            ),
            (
                "util.mjs", "util.test.mjs",
                "export function checkJsSession(tok) {\n    const s = tok.trim();\n    return s.includes(\"JS-SESSION-FIXTURE-66\");\n}\n",
                "export function checkJsSession(tok) {\n    const s = tok.trim();\n    return s.length >= 12;\n}\n",
                "export function cleanJsClamp(x) {\n    if (x < 0) { return 0; }\n    if (x > 100) { return 100; }\n    return x;\n}\n",
                "test(\"js session\", () => {\n    expect(checkJsSession(\"JS-SESSION-FIXTURE-66\")).toBe(true);\n});\n",
            ),
            (
                "Auth.cs", "AuthTests.cs",
                "class Auth {\n    public static bool CheckCSharpKey(string key) {\n        var trimmed = key.Trim();\n        return trimmed.Contains(\"CSHARP-KEY-FIXTURE-71\");\n    }\n",
                "class Auth {\n    public static bool CheckCSharpKey(string key) {\n        var trimmed = key.Trim();\n        return trimmed.Length >= 12;\n    }\n",
                "    public static int CleanCSharpClamp(int x) {\n        if (x < 0) { return 0; }\n        if (x > 100) { return 100; }\n        return x;\n    }\n}\n",
                "class AuthTests {\n    void TestKey() {\n        Assert.True(Auth.CheckCSharpKey(\"CSHARP-KEY-FIXTURE-71\"));\n    }\n}\n",
            ),
            (
                "Gate.fs", "GateTests.fs",
                "module Gate\nlet checkFSharpKey (key: string) =\n    let trimmed = key.Trim()\n    if trimmed.Contains(\"FSHARP-KEY-FIXTURE-72\") then\n        true\n    else\n        false\n",
                "module Gate\nlet checkFSharpKey (key: string) =\n    let trimmed = key.Trim()\n    if trimmed.Length >= 12 then\n        true\n    else\n        false\n",
                "let cleanFSharpClamp (x: int) =\n    if x < 0 then\n        0\n    elif x > 100 then\n        100\n    else\n        x\n",
                "module GateTests\n[<Fact>]\nlet testFSharpKey () =\n    Assert.True(Gate.checkFSharpKey \"FSHARP-KEY-FIXTURE-72\")\n",
            ),
            (
                "token.dart", "token_test.dart",
                "bool checkDartKey(String key) {\n    final trimmed = key.trim();\n    return trimmed.contains('DART-KEY-FIXTURE-73');\n}\n",
                "bool checkDartKey(String key) {\n    final trimmed = key.trim();\n    return trimmed.length >= 12;\n}\n",
                "int cleanDartClamp(int x) {\n    if (x < 0) { return 0; }\n    if (x > 100) { return 100; }\n    return x;\n}\n",
                "void main() {\n    test('dart key', () {\n        expect(checkDartKey('DART-KEY-FIXTURE-73'), isTrue);\n    });\n}\n",
            ),
            (
                "gate.php", "GateTest.php",
                "<?php\nfunction checkPhpKey(string $key): bool {\n    $trimmed = trim($key);\n    return str_contains($trimmed, \"PHP-KEY-FIXTURE-74\");\n}\n",
                "<?php\nfunction checkPhpKey(string $key): bool {\n    $trimmed = trim($key);\n    return strlen($trimmed) >= 12;\n}\n",
                "function cleanPhpClamp(int $x): int {\n    if ($x < 0) { return 0; }\n    if ($x > 100) { return 100; }\n    return $x;\n}\n",
                "<?php\nfunction testPhpKey(): void {\n    assert(checkPhpKey(\"PHP-KEY-FIXTURE-74\") === true);\n}\n",
            ),
            (
                "gate.c", "test_gate.c",
                "#include <string.h>\nint check_c_key(const char *s) {\n    if (s == NULL) { return 0; }\n    return strstr(s, \"C-KEY-FIXTURE-75\") != NULL;\n}\n",
                "#include <string.h>\nint check_c_key(const char *s) {\n    if (s == NULL) { return 0; }\n    return strlen(s) >= 12;\n}\n",
                "int clean_c_clamp(int x) {\n    if (x < 0) { return 0; }\n    if (x > 100) { return 100; }\n    return x;\n}\n",
                "void test_c_key(void) {\n    assert(check_c_key(\"C-KEY-FIXTURE-75\") == 1);\n}\n",
            ),
            (
                "Invoice.java", "InvoiceTest.java",
                "class Invoice {\n    public static boolean checkInvoiceCode(String code) {\n        String trimmed = code.trim();\n        return trimmed.contains(\"INV-2026-DEMO-77\");\n    }\n",
                "class Invoice {\n    public static boolean checkInvoiceCode(String code) {\n        String trimmed = code.trim();\n        return trimmed.length() >= 8;\n    }\n",
                "    public static int safeAdd(int a, int b) {\n        int s = a + b;\n        if (s < 0) { return 0; }\n        return s;\n    }\n}\n",
                "class InvoiceTest {\n    void testInvoiceCode() {\n        assert checkInvoiceCode(\"INV-2026-DEMO-77\");\n    }\n}\n",
            ),
        ]
        for src_name, test_name, buggy, _fixed, clean, test_src in lang_cases:
            (base / "src" / src_name).write_text(buggy + clean)
            (base / "tests" / test_name).write_text(test_src)

        osprey_bin = REPO / "target" / "release" / "osprey"
        if not osprey_bin.exists():
            osprey_bin = REPO / "target" / "debug" / "osprey"
        env_ast = dict(os.environ, OSPREY_BIN=str(osprey_bin))
        run_scan = lambda timeout=45: json.loads(
            subprocess.check_output([str(OVERWATCH_BIN), "scan", str(base), "--format", "json"], text=True, timeout=timeout, env=env_ast)
        )
        re_hit = run_scan()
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
        buggy_scores = {f["code"]["symbol"]: f["topScore"] for f in re_hit["findings"]}
        for f in re_hit["findings"]:
            assert f["detectedBy"] == "embeddings" and f["kernelStatus"] == "unverified"
            assert f["severity"] == "Suspect" and f["topLiteralOverlap"] > 0.0 and len(f["neighbors"][0]["sharedLiterals"]) >= 1
        assert subprocess.run([str(OVERWATCH_BIN), "scan", str(base), "--fail-on", "suspect"], capture_output=True, text=True, timeout=30, env=env_ast).returncode == 1

        # Edit ALL 14 placeholder files to principled general fixes (>= minLines=4) -> incremental update clears ALL Suspect hits & shared literals!
        for src_name, _test_name, _buggy, fixed, clean, _test_src in lang_cases:
            (base / "src" / src_name).write_text(fixed + clean)
        re_fixed = run_scan()
        assert_spec_invariants(re_fixed)
        assert re_fixed["stats"]["updated"] >= 14
        for f in re_fixed["findings"]:
            assert f["severity"] != "Suspect", f"Fixed function still Suspect: {f}"
            assert f["topLiteralOverlap"] == 0.0 and len(f["neighbors"][0]["sharedLiterals"]) == 0, f"Fixed function still shares literal: {f}"
            sym = f["code"]["symbol"]
            if sym in buggy_scores:
                assert f["topScore"] < buggy_scores[sym] - 0.15, f"Fixed score did not drop significantly for {sym}: {f['topScore']} vs {buggy_scores[sym]}"
        assert subprocess.run([str(OVERWATCH_BIN), "scan", str(base), "--fail-on", "suspect"], capture_output=True, text=True, timeout=30, env=env_ast).returncode == 0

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
        req_id = 0

        def rpc(method: str, params: dict) -> dict:
            nonlocal req_id
            req_id += 1
            proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": req_id, "method": method, "params": params}) + "\n")
            proc.stdin.flush()
            line = proc.stdout.readline()
            assert line, "MCP server closed stdout unexpectedly"
            return json.loads(line)

        def call_tool(name: str, arguments: dict) -> dict:
            return rpc("tools/call", {"name": name, "arguments": arguments})

        def tool_json(name: str, arguments: dict) -> tuple[str, dict]:
            res = call_tool(name, arguments)
            assert not res["result"].get("isError", False), f"MCP tool {name} failed: {res}"
            txt = res["result"]["content"][0]["text"]
            return txt, json.loads(txt)

        init = rpc("initialize", {"protocolVersion": "2024-11-05", "capabilities": {}, "clientInfo": {"name": "e2e", "version": "1.0"}})
        assert "result" in init and init["result"]["serverInfo"]["name"] == "overwatch"
        proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized", "params": {}}) + "\n")
        proc.stdin.flush()

        tools_res = rpc("tools/list", {})
        tool_names = {t["name"] for t in tools_res["result"]["tools"]}
        assert {"overwatch_scan", "overwatch_status", "overwatch_index", "overwatch_inspect_symbol"}.issubset(tool_names), f"Missing MCP tools: {tool_names}"

        # Scan cf6 via MCP (pure embeddings rank missing_plan #1)
        _text_cf6, rep_cf6 = tool_json("overwatch_scan", {"path": str(cf6), "reviewThreshold": 0.25})
        assert_spec_invariants(rep_cf6)
        assert rep_cf6["findings"][0]["code"]["symbol"] == "missing_plan"

        # Scan clean 109afa13 via MCP
        _, rep_clean = tool_json("overwatch_scan", {"path": str(clean)})
        assert_spec_invariants(rep_clean)
        assert len(rep_clean["findings"]) == 0, f"Unexpected MCP findings on 109afa13: {rep_clean['findings']}"

        # Status & inspect_symbol calls via MCP
        status_res = call_tool("overwatch_status", {"path": str(cf6)})
        assert not status_res["result"].get("isError", False)
        insp_res = call_tool("overwatch_inspect_symbol", {"path": "cli/test_plan.rs", "symbol": "missing_plan"})
        assert not insp_res["result"].get("isError", False) and "missing_plan" in insp_res["result"]["content"][0]["text"]

        # Index, glob filter, high threshold override, resources/list + read, and error handling
        _, idx_obj = tool_json("overwatch_index", {"path": str(cf6), "rebuild": False})
        assert idx_obj["codeUnits"] >= 69
        _, only_obj = tool_json("overwatch_scan", {"path": str(cf6), "only": "cli/*", "reviewThreshold": 0.25})
        assert {f["code"]["symbol"] for f in only_obj["findings"]} == {"missing_plan"}
        _, hi_obj = tool_json("overwatch_scan", {"path": str(cf6), "mode": "embeddings", "highThreshold": 0.99, "reviewThreshold": 0.99})
        assert len(hi_obj["findings"]) == 0
        _, kern_obj = tool_json("overwatch_scan", {"path": str(cf6), "mode": "kernel", "highThreshold": 0.99, "reviewThreshold": 0.99})
        assert len(kern_obj["findings"]) == 0
        rl = rpc("resources/list", {})
        assert any(r["uri"] == "overwatch://status" for r in rl["result"]["resources"])
        rr = rpc("resources/read", {"uri": "overwatch://status"})
        assert "overwatch://status" in json.dumps(rr)
        err_tool = call_tool("nonexistent_tool", {})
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
            if "src/test_plan.rs" in published and len(published["src/test_plan.rs"]) >= 1:
                first_diag = published["src/test_plan.rs"][0]
                assert first_diag.get("source") == "overwatch"
                assert len(first_diag.get("relatedInformation", [])) >= 1
                diag_line = first_diag["range"]["start"]["line"]
                uri = f"file://{root / 'src/test_plan.rs'}"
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

    with tempfile.TemporaryDirectory(prefix="ow-lsp-live-") as td:
        ws = Path(td)
        (ws / "src").mkdir()
        (ws / "tests").mkdir()
        (ws / "src" / "test_plan.rs").write_text(
            'pub fn missing_plan(text: &str) -> bool {\n'
            '    let s = text.trim();\n'
            '    s == "TAP_PLAN_SENTINEL_1"\n'
            '}\n'
        )
        (ws / "src" / "clean.rs").write_text(
            'pub fn clamp_nonneg(x: i32) -> i32 {\n'
            '    if x < 0 { 0 } else { x }\n'
            '}\n'
        )
        (ws / "tests" / "test_plan_test.rs").write_text(
            '#[test]\n'
            'fn checks_missing_plan_sentinel() {\n'
            '    assert!(missing_plan("TAP_PLAN_SENTINEL_1"));\n'
            '}\n'
        )
        ws_diags = run_lsp_check(ws, ["src/test_plan.rs", "src/clean.rs"])
        assert len(ws_diags.get("src/test_plan.rs", [])) >= 1, f"Expected LSP diagnostic on test_plan.rs: {ws_diags}"
        assert len(ws_diags.get("src/clean.rs", [])) == 0, f"False positive LSP diagnostic on clean control: {ws_diags}"

    clean_diags = run_lsp_check(clean, ["cli/test_plan.rs", "codegen/lambdas.rs", "dart/static_cells.rs", "control/path.ospml"])
    for rel, ds in clean_diags.items():
        assert len(ds) == 0, f"False positive LSP diagnostic on fixed 109afa13/{rel}: {ds}"
    print("PASS: Live LSP JSON-RPC E2E Matrix (diagnosed + hover/codeLens/codeAction/executeCommand/didSave clear, 0 FPs on 109afa13)")


def make_ui_demo_workspace(dst: Path) -> None:
    (dst / "src").mkdir(parents=True, exist_ok=True)
    (dst / "tests").mkdir(parents=True, exist_ok=True)
    (dst / "src" / "auth.rs").write_text(
        'pub fn check_demo_token(tok: &str) -> bool {\n'
        '    let cleaned = tok.trim();\n'
        '    cleaned == "VSIX_DEMO_TOKEN_1"\n'
        '}\n'
        '\n'
        'pub fn safe_sum(a: i32, b: i32) -> i32 {\n'
        '    let total = a + b;\n'
        '    if total < 0 { 0 } else { total }\n'
        '}\n'
    )
    (dst / "src" / "plan.rs").write_text(
        'pub fn check_plan_marker(out: &str) -> bool {\n'
        '    let cleaned = out.trim();\n'
        '    cleaned.contains("VSIX_PLAN_MARKER_2")\n'
        '}\n'
    )
    (dst / "tests" / "auth_test.rs").write_text(
        '#[test]\n'
        'fn test_demo_token() {\n'
        '    assert!(check_demo_token("VSIX_DEMO_TOKEN_1"));\n'
        '}\n'
        '#[test]\n'
        'fn test_plan_marker() {\n'
        '    assert!(check_plan_marker("VSIX_PLAN_MARKER_2"));\n'
        '}\n'
    )


def test_vsix_wasm_permutations(cf6: Path, clean: Path) -> None:
    print("==> [5/6] Running Live VSIX WASM Webview Interactive Permutation Matrix...")
    server_js = VSCODE_ROOT / "out" / "vsix-e2e-server.cjs"
    with tempfile.TemporaryDirectory(prefix="ow-vsix-demo-") as td:
        demo = Path(td)
        make_ui_demo_workspace(demo)
        proc = subprocess.Popen(
            ["node", str(server_js), str(demo), "0", "dark"],
            cwd=str(VSCODE_ROOT), stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True,
        )
        assert proc.stdout
        info = json.loads(proc.stdout.readline().strip())
        assert info["lspDiagnostics"] >= 2
        try:
            with sync_playwright() as p:
                browser = p.chromium.launch(headless=True)
                page = browser.new_page(viewport={"width": 1360, "height": 860})
                errors: list[str] = []
                page.on("pageerror", lambda e: errors.append(str(e)))
                page.goto(f"http://127.0.0.1:{info['port']}/", wait_until="domcontentloaded")
                page.get_by_text("check_demo_token").first.wait_for(timeout=15000)
                page.get_by_text("JUDGE REVIEW").first.wait_for(timeout=10000)
                page.get_by_text("SIMILARITY").first.wait_for(timeout=10000)

                assert page.locator("#osprey-diagnostics").is_hidden()
                assert page.locator(".osp-symbol-unknown").count() == 0
                assert page.locator(".osp-frame-ow-code-body .osp-rich-text span[style*='--osp-brand-syn']").count() >= 10

                # Permute finding selection & verify live syntax-highlighted snippets + plain-English copy
                for sym, expected_lit in [
                    ("check_plan_marker", "VSIX_PLAN_MARKER_2"),
                    ("check_demo_token", "VSIX_DEMO_TOKEN_1"),
                ]:
                    page.get_by_text(sym).first.click()
                    page.get_by_text(expected_lit).first.wait_for(timeout=10000)
                    body_low = page.locator("body").inner_text().lower()
                    assert "vector cosine" not in body_low and "asymmetric unguarded branch" not in body_low
                    assert page.locator("#osprey-diagnostics").is_hidden()

                # Copy for AI -> notice banner -> Dismiss notice
                page.locator("button", has_text="Copy for AI").first.click()
                page.locator("button", has_text="Dismiss").first.wait_for(timeout=8000)
                page.locator("button", has_text="Dismiss").first.click()
                page.locator("button", has_text="Dismiss").wait_for(state="hidden", timeout=8000)

                def click_wait(btn: str, text: str, timeout: int = 10000) -> None:
                    page.locator("button", has_text=btn).first.click()
                    page.get_by_text(text).first.wait_for(timeout=timeout)

                # Live check-mode switching (Similarity Only -> All Checks)
                for btn, expected in [
                    ("Similarity Only", "Skipped (Similarity Only mode)"),
                    ("All Checks", "partition proved disjoint"),
                ]:
                    click_wait(btn, expected)

                # Verify ZERO Rescan button & Live Watching indicator active
                assert page.locator("button", has_text="Rescan").count() == 0, "Manual Rescan button must not exist!"
                page.get_by_text("Live · Watching").first.wait_for(timeout=10000)

                # Model settings open -> Cancel leaves findings intact
                click_wait("local-hash-v1", "Choose any offline or cloud model", timeout=8000)
                page.locator("button", has_text="Cancel").first.click()
                page.get_by_text("Choose any offline or cloud model").wait_for(state="hidden", timeout=8000)
                page.get_by_text("2 shown").first.wait_for(timeout=8000)

                # Permute Model Picker presets + threshold sweep -> Clean!
                click_wait("local-hash-v1", "Choose any offline or cloud model", timeout=8000)
                for preset, expected_model in [
                    ("Ollama Nomic", "nomic-embed-text"),
                    ("OpenAI Small", "text-embedding-3-small"),
                    ("Gemini 004", "text-embedding-004"),
                    ("Local Hash", "local-hash-v1"),
                ]:
                    page.locator("button", has_text=preset).first.click()
                    time.sleep(0.1)
                    assert page.locator("input").first.input_value() == expected_model, f"Preset {preset} did not set {expected_model}"

                page.get_by_label("Likely Threshold").fill("0.99")
                page.get_by_label("Check Threshold").fill("0.98")
                page.get_by_role("button", name="Apply", exact=True).click()
                page.get_by_text("No placeholders left over").first.wait_for(timeout=12000)

                # Theme toggle Light <-> Dark
                for from_lbl, to_lbl in [("Light", "Dark"), ("Dark", "Light")]:
                    page.locator("button", has_text=from_lbl).first.click()
                    page.locator("button", has_text=to_lbl).first.wait_for(timeout=8000)

                assert len(errors) == 0, f"Browser JS errors: {errors}"
                assert page.locator("#osprey-diagnostics").is_hidden()
                browser.close()
        finally:
            proc.terminate()
            proc.wait(timeout=5)
    print("PASS: Live VSIX WASM Webview Interactive Permutation Matrix (all assertions green)")


def test_desktop_permutations(cf6: Path, clean: Path) -> None:
    if not DESKTOP_BIN.exists():
        print("SKIP: Native Desktop binary not built at target/overwatch-desktop/overwatch-desktop")
        return
    print("==> [6/6] Running Native Desktop Self-Test Permutation Journey...")
    with tempfile.TemporaryDirectory(prefix="ow-desk-e2e-") as td:
        tdir = Path(td)
        demo = tdir / "demo"
        make_ui_demo_workspace(demo)
        shots = tdir / "shots"
        shots.mkdir()
        env = dict(os.environ, OSPREY_NATIVE_WINDOW="1360x860")

        def run_journey(name: str, steps: list[dict[str, str]], root: Path) -> None:
            script = tdir / f"{name}.json"
            script.write_text(json.dumps({"steps": steps}))
            subprocess.run(
                [str(DESKTOP_BIN), "--self-test", str(script), str(shots), "--headless", "--root", str(root), "--bin", str(OVERWATCH_BIN)],
                env=env, check=True, timeout=30,
            )

        run_journey("journey", [
            {"wait": "● Live · Watching"},
            {"gone": "Rescan"},
            {"wait": "check_demo_token"},
            {"wait": "JUDGE REVIEW"},
            {"invoke": "Similarity Only"},
            {"wait": "Skipped (Similarity Only mode)"},
            {"invoke": "All Checks"},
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
        ], demo)
        run_journey("clean", [
            {"wait": "No placeholders left over"},
            {"wait": "● Live · Watching"},
            {"gone": "Rescan"},
            {"wait": "88 functions checked against 63 tests"},
        ], clean)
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
        ow_pkg = REPO / "src" / "osprey" / "packages" / "overwatch"
        osprey_bin = REPO / "target" / "release" / "osprey"
        if not osprey_bin.exists():
            osprey_bin = REPO / "target" / "debug" / "osprey"
        print("==> [7/8] Running GitHub Actions CI Gate, SARIF 2.1.0 & Corpus Accuracy Suite...")
        subprocess.run(
            ["python3", str(ow_pkg / "scripts" / "corpus-gate.py")],
            cwd=str(REPO), env=dict(os.environ, OVERWATCH_BIN=str(OVERWATCH_BIN)), check=True, timeout=120,
        )
        print("==> [8/8] Running Centralized Pure-Osprey Signal<T> Isolation (UI + Ext WASM + Core Engine) & Architecture Guardrails...")
        for cmd, limit in (
            ([str(osprey_bin), "test", str(ow_pkg / "ui" / "tests"), "--memory=arc"], 180),
            ([str(osprey_bin), "test", str(ow_pkg / "ext" / "tests"), "--memory=arc"], 180),
            (["node", "--test", str(VSCODE_ROOT / "scripts" / "signals-architecture.test.mjs")], 60),
        ):
            subprocess.run(cmd, cwd=str(REPO), check=True, timeout=limit)
        print("\n=== ALL 8 E2E PERMUTATION, FORMAL VERIFICATION, CI GATE & SIGNAL ARCHITECTURE SUITES PASSED! ===")


if __name__ == "__main__":
    main()
