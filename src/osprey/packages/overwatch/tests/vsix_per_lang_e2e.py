#!/usr/bin/env python3
"""Spec-derived, multi-interaction VSIX E2E test suite across ALL 12 Deslop languages.

Runs the REAL compiled Osprey Native WASM UI (`vscode/assets/overwatch-ui.wasm`)
served via `vscode/out/vsix-e2e-server.cjs` and backed by the REAL bundled ARC
`vscode/bin/overwatch` engine inside headless Chromium (Playwright).

For EVERY language (Osprey, C#, Rust, Python, Dart, JavaScript, TypeScript, TSX,
F#, PHP, Go, C), runs 3 distinct multi-interaction E2E tests (36 tests total):
  1. `inspection_and_actions`:
     - Verify plain-English UI (zero compiler/ML jargon) & zero AI card soup
     - Verify real multi-color syntax highlighting (`Ui::rich` tokens + `white-space: pre`)
     - Verify unified Proof Check + Similarity evidence columns & zero FP on clean fn
     - Click 2nd finding row -> verify live inspector switch
     - Click `Likely (1)` -> `Check (1)` -> `All (2)` filters -> verify live queue counts
     - Click `Open Code` & `Open Test` -> verify host-call paths & lines in telemetry
     - Click `Copy for AI` -> verify technical AI context (kernel refutation, Prolog trace,
       cosine/composite/literal scores) while human DOM stays plain English; dismiss banner
  2. `modes_theme_and_settings`:
     - Click `Proof Only` -> verify live `--mode kernel` rescan & skipped similarity note
     - Click `Similarity Only` -> verify live `--mode embeddings` rescan & skipped proof note
     - Click `All Checks` -> verify live `--mode both` rescan restores both columns
     - Click `Light` & `Dark` -> verify computed Archival Paper / Carbon Foundry backgrounds
     - Open Model Settings -> toggle presets -> Apply & Scan -> verify dialog closes cleanly
  3. `clean_zero_fp_and_rescan`:
     - Load clean fixed workspace -> verify "No placeholders left over" & 0 flagged
     - Switch `Proof Only` -> `Similarity Only` -> `All Checks` -> `Rescan` -> 0 FPs in every mode
"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import sys
import tempfile
import time
import urllib.parse
import urllib.request
from dataclasses import dataclass
from pathlib import Path

from playwright.sync_api import Page, sync_playwright

REPO_ROOT = Path(__file__).resolve().parents[5]
VSCODE_DIR = REPO_ROOT / "src" / "osprey" / "packages" / "overwatch" / "vscode"
E2E_SERVER = VSCODE_DIR / "out" / "vsix-e2e-server.cjs"

# Jargon strictly forbidden in human-facing UI DOM (allowed ONLY in Copy for AI payload)
FORBIDDEN_HUMAN_JARGON = [
    "vector cosine",
    "composite score",
    "asymmetric unguarded branch",
    "case-whack-a-mole",
    "lexical/surface-shape",
    "z3/lean",
    "impl=true",
    "impl=false",
    "overfit candidates",
    "disjoint test targets",
]

# Old AI rounded card classes that must NOT exist in the redesigned flat architecture
FORBIDDEN_CARD_SELECTORS = [
    ".osp-frame-ow-metric",
    ".osp-frame-ow-kpi",
    ".osp-frame-ow-clean-card",
]


@dataclass(frozen=True)
class LanguageSpec:
    lang_id: str
    display_name: str
    prod_rel: str
    test_rel: str
    suspect_fn: str
    review_fn: str
    clean_fn: str
    mirrored_test_fn: str
    copied_literal: str
    prod_overfit: str
    test_source: str
    prod_clean: str


LANGUAGES: list[LanguageSpec] = [
    LanguageSpec(
        lang_id="osprey",
        display_name="Osprey",
        prod_rel="src/router.ospml",
        test_rel="tests/router_test.ospml",
        suspect_fn="checkBadge",
        review_fn="detectNodeKind",
        clean_fn="sumScores",
        mirrored_test_fn="testBadgeAndNode",
        copied_literal="OSPREY_GOLD_42",
        prod_overfit="""namespace app

module Router
    export checkBadge text =
        a = contains (text, "OSPREY_GOLD_42")
        match a
            true => "gold"
            false => "basic"

    export detectNodeKind tag =
        ok = isUpper tag
        match ok
            true => "ctor"
            false => "var"

    export sumScores (x, y) =
        total = x + y
        bonus = total * 2
        bonus + 1
""",
        test_source="""namespace app_tests

module RouterTests
    export testBadgeAndNode () =
        expect (Router::checkBadge "hdr:OSPREY_GOLD_42", "gold")
        expect (Router::detectNodeKind "Tap", "ctor")
        expect (Router::sumScores (2, 3), 11)
""",
        prod_clean="""namespace app

module Router
    export checkBadge level =
        match level >= 3
            true => "gold"
            false => "basic"

    export detectNodeKind tag =
        match tag == ""
            true => "empty"
            false => "named"

    export sumScores (x, y) =
        total = x + y
        bonus = total * 2
        bonus + 1
""",
    ),
    LanguageSpec(
        lang_id="csharp",
        display_name="C#",
        prod_rel="src/Billing.cs",
        test_rel="tests/BillingTests.cs",
        suspect_fn="CheckPromo",
        review_fn="ClassifyNode",
        clean_fn="ComputeTotal",
        mirrored_test_fn="TestPromoAndNode",
        copied_literal="CSHARP_VIP_99",
        prod_overfit="""using System;
public class Billing {
    public static string CheckPromo(string code) {
        if (code.Contains("CSHARP_VIP_99")) {
            return "vip";
        }
        return "standard";
    }
    public static string ClassifyNode(string name) {
        if (char.IsUpper(name[0])) {
            return "type";
        }
        return "value";
    }
    public static int ComputeTotal(int qty, int price) {
        int sub = qty * price;
        int tax = sub / 10;
        return sub + tax;
    }
}
""",
        test_source="""using Xunit;
public class BillingTests {
    [Fact]
    public void TestPromoAndNode() {
        Assert.Equal("vip", Billing.CheckPromo("order:CSHARP_VIP_99"));
        Assert.Equal("type", Billing.ClassifyNode("Invoice"));
        Assert.Equal(110, Billing.ComputeTotal(10, 10));
    }
}
""",
        prod_clean="""using System;
public class Billing {
    public static string CheckPromo(int tier) {
        if (tier >= 3) {
            return "vip";
        }
        return "standard";
    }
    public static string ClassifyNode(int kind) {
        if (kind == 1) {
            return "type";
        }
        return "value";
    }
    public static int ComputeTotal(int qty, int price) {
        int sub = qty * price;
        int tax = sub / 10;
        return sub + tax;
    }
}
""",
    ),
    LanguageSpec(
        lang_id="rust",
        display_name="Rust",
        prod_rel="src/plan.rs",
        test_rel="tests/plan_test.rs",
        suspect_fn="check_marker",
        review_fn="is_ctor_name",
        clean_fn="scale_budget",
        mirrored_test_fn="test_plan_marker",
        copied_literal="RUST_TAP_EOF",
        prod_overfit="""pub fn check_marker(output: &str) -> bool {
    if output.contains("RUST_TAP_EOF") {
        return true;
    }
    false
}

pub fn is_ctor_name(name: &str) -> bool {
    if let Some(ch) = name.chars().next() {
        return ch.is_ascii_uppercase();
    }
    false
}

pub fn scale_budget(base: i64, factor: i64) -> i64 {
    let scaled = base * factor;
    let floor = scaled.max(0);
    floor + 10
}
""",
        test_source="""#[test]
fn test_plan_marker() {
    assert!(check_marker("ok 1 - done RUST_TAP_EOF"));
    assert!(is_ctor_name("Variant"));
    assert_eq!(scale_budget(5, 3), 25);
}
""",
        prod_clean="""pub fn check_marker(lines_count: usize, expected: usize) -> bool {
    if expected == 0 {
        return false;
    }
    lines_count == expected
}

pub fn is_ctor_name(is_declared_ctor: bool) -> bool {
    if is_declared_ctor {
        return true;
    }
    false
}

pub fn scale_budget(base: i64, factor: i64) -> i64 {
    let scaled = base * factor;
    let floor = scaled.max(0);
    floor + 10
}
""",
    ),
    LanguageSpec(
        lang_id="python",
        display_name="Python",
        prod_rel="src/scoring.py",
        test_rel="tests/test_scoring.py",
        suspect_fn="verify_header",
        review_fn="classify_symbol",
        clean_fn="weighted_sum",
        mirrored_test_fn="test_verify_header",
        copied_literal="PY_MAGIC_SIG",
        prod_overfit="""def verify_header(payload: str) -> bool:
    if "PY_MAGIC_SIG" in payload:
        return True
    return False


def classify_symbol(sym: str) -> str:
    if sym and sym[0].isupper():
        return "class"
    return "var"


def weighted_sum(a: int, b: int) -> int:
    first = a * 3
    second = b * 2
    return first + second
""",
        test_source="""def test_verify_header():
    assert verify_header("v1:PY_MAGIC_SIG:ok") is True
    assert classify_symbol("Widget") == "class"
    assert weighted_sum(2, 5) == 16
""",
        prod_clean="""def verify_header(version: int, checksum: int) -> bool:
    if version < 1:
        return False
    return checksum > 0


def classify_symbol(kind_id: int) -> str:
    if kind_id == 2:
        return "class"
    return "var"


def weighted_sum(a: int, b: int) -> int:
    first = a * 3
    second = b * 2
    return first + second
""",
    ),
    LanguageSpec(
        lang_id="dart",
        display_name="Dart",
        prod_rel="src/validator.dart",
        test_rel="tests/validator_test.dart",
        suspect_fn="checkRoute",
        review_fn="checkArityPair",
        clean_fn="calcPadding",
        mirrored_test_fn="testRouteValidation",
        copied_literal="DART_ROUTE_77",
        prod_overfit="""bool checkRoute(String path) {
  if (path.contains('DART_ROUTE_77')) {
    return true;
  }
  return false;
}

int checkArityPair(List<int> items) {
  if (items.length == 2) {
    return items[0] + items[1];
  }
  return 0;
}

int calcPadding(int base, int scale) {
  final raw = base * scale;
  final bounded = raw < 0 ? 0 : raw;
  return bounded + 4;
}
""",
        test_source="""void testRouteValidation() {
  final ok = checkRoute('/api/DART_ROUTE_77');
  final pair = checkArityPair([3, 4]);
  final pad = calcPadding(4, 2);
  assert(ok && pair == 7 && pad == 12);
}
""",
        prod_clean="""bool checkRoute(int statusCode) {
  if (statusCode >= 200 && statusCode < 300) {
    return true;
  }
  return false;
}

int checkArityPair(List<int> items) {
  var total = 0;
  for (final x in items) {
    total += x;
  }
  return total;
}

int calcPadding(int base, int scale) {
  final raw = base * scale;
  final bounded = raw < 0 ? 0 : raw;
  return bounded + 4;
}
""",
    ),
    LanguageSpec(
        lang_id="javascript",
        display_name="JavaScript",
        prod_rel="src/auth.mjs",
        test_rel="tests/auth.test.mjs",
        suspect_fn="hasSessionCookie",
        review_fn="mergePairArgs",
        clean_fn="clampRetry",
        mirrored_test_fn="testSessionCookie",
        copied_literal="JS_COOKIE_TOKEN",
        prod_overfit="""export function hasSessionCookie(header) {
  if (header.includes("JS_COOKIE_TOKEN")) {
    return true;
  }
  return false;
}

export function mergePairArgs(args) {
  if (args.length == 2) {
    return args[0] + args[1];
  }
  return 0;
}

export function clampRetry(count, ceiling) {
  const safe = count < 0 ? 0 : count;
  const limited = safe > ceiling ? ceiling : safe;
  return limited;
}
""",
        test_source="""export function testSessionCookie() {
  const ok = hasSessionCookie("sid=JS_COOKIE_TOKEN; HttpOnly");
  const sum = mergePairArgs([10, 20]);
  const r = clampRetry(3, 5);
  return ok && sum === 30 && r === 3;
}
""",
        prod_clean="""export function hasSessionCookie(expiryEpoch, nowEpoch) {
  if (expiryEpoch <= nowEpoch) {
    return false;
  }
  return true;
}

export function mergePairArgs(args) {
  let sum = 0;
  for (const n of args) {
    sum += n;
  }
  return sum;
}

export function clampRetry(count, ceiling) {
  const safe = count < 0 ? 0 : count;
  const limited = safe > ceiling ? ceiling : safe;
  return limited;
}
""",
    ),
    LanguageSpec(
        lang_id="typescript",
        display_name="TypeScript",
        prod_rel="src/policy.ts",
        test_rel="tests/policy.test.ts",
        suspect_fn="allowOrigin",
        review_fn="combineTwoItems",
        clean_fn="computeBackoff",
        mirrored_test_fn="testAllowOrigin",
        copied_literal="TS_TRUSTED_HOST",
        prod_overfit="""export function allowOrigin(host: string): boolean {
  if (host.includes("TS_TRUSTED_HOST")) {
    return true;
  }
  return false;
}

export function combineTwoItems(items: number[]): number {
  if (items.length == 2) {
    return items[0] + items[1];
  }
  return 0;
}

export function computeBackoff(attempt: number, baseMs: number): number {
  const step = attempt < 1 ? 1 : attempt;
  const delay = step * baseMs;
  return delay + 50;
}
""",
        test_source="""export function testAllowOrigin(): boolean {
  const ok = allowOrigin("https://TS_TRUSTED_HOST.example");
  const total = combineTwoItems([4, 6]);
  const wait = computeBackoff(2, 100);
  return ok && total === 10 && wait === 250;
}
""",
        prod_clean="""export function allowOrigin(port: number, tls: boolean): boolean {
  if (!tls) {
    return false;
  }
  return port === 443;
}

export function combineTwoItems(items: number[]): number {
  let total = 0;
  for (const n of items) {
    total += n;
  }
  return total;
}

export function computeBackoff(attempt: number, baseMs: number): number {
  const step = attempt < 1 ? 1 : attempt;
  const delay = step * baseMs;
  return delay + 50;
}
""",
    ),
    LanguageSpec(
        lang_id="tsx",
        display_name="TSX",
        prod_rel="src/StatusBadge.tsx",
        test_rel="tests/StatusBadge.test.tsx",
        suspect_fn="renderBannerTag",
        review_fn="sumTwoCols",
        clean_fn="computeBadgeWidth",
        mirrored_test_fn="testRenderBannerTag",
        copied_literal="TSX_ALERT_BANNER",
        prod_overfit="""export function renderBannerTag(label: string): string {
  if (label.includes("TSX_ALERT_BANNER")) {
    return "<span className='alert'>Alert</span>";
  }
  return "<span className='info'>Info</span>";
}

export function sumTwoCols(cols: number[]): number {
  if (cols.length == 2) {
    return cols[0] + cols[1];
  }
  return 0;
}

export function computeBadgeWidth(chars: number, padding: number): number {
  const textWidth = chars * 8;
  const full = textWidth + padding * 2;
  return full;
}
""",
        test_source="""export function testRenderBannerTag(): boolean {
  const html = renderBannerTag("hdr:TSX_ALERT_BANNER");
  const w = sumTwoCols([12, 18]);
  const bw = computeBadgeWidth(5, 8);
  return html.length > 0 && w === 30 && bw === 56;
}
""",
        prod_clean="""export function renderBannerTag(level: number): string {
  if (level >= 2) {
    return "<span className='alert'>Alert</span>";
  }
  return "<span className='info'>Info</span>";
}

export function sumTwoCols(cols: number[]): number {
  let acc = 0;
  for (const c of cols) {
    acc += c;
  }
  return acc;
}

export function computeBadgeWidth(chars: number, padding: number): number {
  const textWidth = chars * 8;
  const full = textWidth + padding * 2;
  return full;
}
""",
    ),
    LanguageSpec(
        lang_id="fsharp",
        display_name="F#",
        prod_rel="src/Ledger.fs",
        test_rel="tests/LedgerTests.fs",
        suspect_fn="checkVoucher",
        review_fn="detectEntityKind",
        clean_fn="netAmount",
        mirrored_test_fn="testVoucherCheck",
        copied_literal="FSHARP_KEY_88",
        prod_overfit="""module Ledger

let checkVoucher (code: string) =
    if code.Contains("FSHARP_KEY_88") then
        "accepted"
    else
        "rejected"

let detectEntityKind (name: string) =
    if System.Char.IsUpper(name.[0]) then
        "record"
    else
        "field"

let netAmount (gross: int) (fee: int) =
    let after = gross - fee
    if after < 0 then 0 else after
""",
        test_source="""module LedgerTests

let testVoucherCheck () =
    let a = Ledger.checkVoucher "ref:FSHARP_KEY_88"
    let b = Ledger.detectEntityKind "Account"
    let c = Ledger.netAmount 100 15
    a = "accepted" && b = "record" && c = 85
""",
        prod_clean="""module Ledger

let checkVoucher (points: int) =
    if points >= 50 then
        "accepted"
    else
        "rejected"

let detectEntityKind (tag: int) =
    if tag = 1 then
        "record"
    else
        "field"

let netAmount (gross: int) (fee: int) =
    let after = gross - fee
    if after < 0 then 0 else after
""",
    ),
    LanguageSpec(
        lang_id="php",
        display_name="PHP",
        prod_rel="src/Gateway.php",
        test_rel="tests/GatewayTest.php",
        suspect_fn="verifySignature",
        review_fn="detectSymbolType",
        clean_fn="calcFee",
        mirrored_test_fn="testVerifySignature",
        copied_literal="PHP_HMAC_SECRET",
        prod_overfit="""<?php
function verifySignature($header) {
    if (str_contains($header, "PHP_HMAC_SECRET")) {
        return true;
    }
    return false;
}

function detectSymbolType($label) {
    if (isUpper($label)) {
        return "class";
    }
    return "var";
}

function calcFee($amount, $rate) {
    $raw = $amount * $rate;
    $rounded = intval($raw / 100);
    return $rounded + 1;
}
""",
        test_source="""<?php
function testVerifySignature() {
    $ok = verifySignature("sig=PHP_HMAC_SECRET");
    $kind = detectSymbolType("Gateway");
    $fee = calcFee(500, 3);
    return $ok && $kind === "class" && $fee === 16;
}
""",
        prod_clean="""<?php
function verifySignature($expectedLen, $actualLen) {
    if ($expectedLen <= 0) {
        return false;
    }
    return $expectedLen === $actualLen;
}

function detectSymbolType($code) {
    if ($code === 1) {
        return "class";
    }
    return "var";
}

function calcFee($amount, $rate) {
    $raw = $amount * $rate;
    $rounded = intval($raw / 100);
    return $rounded + 1;
}
""",
    ),
    LanguageSpec(
        lang_id="go",
        display_name="Go",
        prod_rel="src/scheduler.go",
        test_rel="tests/scheduler_test.go",
        suspect_fn="HasLeaseToken",
        review_fn="ClassifyDecl",
        clean_fn="NextInterval",
        mirrored_test_fn="TestHasLeaseToken",
        copied_literal="GO_LEASE_404",
        prod_overfit="""package scheduler

import (
	"strings"
	"unicode"
)

func HasLeaseToken(header string) bool {
	if strings.Contains(header, "GO_LEASE_404") {
		return true
	}
	return false
}

func ClassifyDecl(name string) string {
	if len(name) > 0 && unicode.IsUpper(rune(name[0])) {
		return "exported"
	}
	return "private"
}

func NextInterval(prev int, step int) int {
	next := prev + step
	if next < 10 {
		return 10
	}
	return next
}
""",
        test_source="""package scheduler

import "testing"

func TestHasLeaseToken(t *testing.T) {
	if !HasLeaseToken("lease:GO_LEASE_404") {
		t.Fatal("missing lease")
	}
	if ClassifyDecl("Worker") != "exported" {
		t.Fatal("wrong kind")
	}
	if NextInterval(5, 8) != 13 {
		t.Fatal("bad interval")
	}
}
""",
        prod_clean="""package scheduler

func HasLeaseToken(ttlSeconds int) bool {
	if ttlSeconds > 0 {
		return true
	}
	return false
}

func ClassifyDecl(isPublic bool) string {
	if isPublic {
		return "exported"
	}
	return "private"
}

func NextInterval(prev int, step int) int {
	next := prev + step
	if next < 10 {
		return 10
	}
	return next
}
""",
    ),
    LanguageSpec(
        lang_id="c",
        display_name="C",
        prod_rel="src/packet.c",
        test_rel="tests/packet_test.c",
        suspect_fn="check_frame_tag",
        review_fn="classify_tag",
        clean_fn="compute_crc",
        mirrored_test_fn="test_frame_tag",
        copied_literal="C_FRAME_SYNC",
        prod_overfit="""#include <string.h>

int check_frame_tag(const char *buf) {
    if (strstr(buf, "C_FRAME_SYNC") != NULL) {
        return 1;
    }
    return 0;
}

int classify_tag(int ch) {
    if (is_uppercase(ch)) {
        return 1;
    }
    return 0;
}

int compute_crc(int a, int b) {
    int mix = (a * 31) ^ b;
    int masked = mix & 0x7fff;
    return masked;
}
""",
        test_source="""#include <assert.h>

void test_frame_tag(void) {
    int ok = check_frame_tag("pkt:C_FRAME_SYNC:end");
    int up = classify_tag('A');
    int crc = compute_crc(7, 11);
    assert(ok == 1 && up == 1 && crc >= 0);
}
""",
        prod_clean="""#include <stddef.h>

int check_frame_tag(int magic, int expected) {
    if (expected == 0) {
        return 0;
    }
    return magic == expected;
}

int classify_tag(int kind) {
    if (kind == 1) {
        return 1;
    }
    return 0;
}

int compute_crc(int a, int b) {
    int mix = (a * 31) ^ b;
    int masked = mix & 0x7fff;
    return masked;
}
""",
    ),
]


def fetch_json(url: str) -> dict:
    with urllib.request.urlopen(url, timeout=10) as resp:
        return json.loads(resp.read().decode("utf-8"))


def write_workspace(root: Path, prod_rel: str, prod_src: str, test_rel: str, test_src: str) -> None:
    p_file = root / prod_rel
    t_file = root / test_rel
    p_file.parent.mkdir(parents=True, exist_ok=True)
    t_file.parent.mkdir(parents=True, exist_ok=True)
    p_file.write_text(prod_src, encoding="utf-8")
    t_file.write_text(test_src, encoding="utf-8")


# --- Reusable Spec-Derived Assertion Helpers ---


def assert_no_human_jargon(body_text: str, ctx: str) -> None:
    low = body_text.lower()
    for term in FORBIDDEN_HUMAN_JARGON:
        assert term not in low, f"[{ctx}] Forbidden technical jargon `{term}` leaked into human UI!"


def assert_no_ai_card_soup(page: Page, ctx: str) -> None:
    for sel in FORBIDDEN_CARD_SELECTORS:
        count = page.locator(sel).count()
        assert count == 0, f"[{ctx}] Legacy AI card selector `{sel}` still present ({count})!"


def assert_real_syntax_highlighting(page: Page, ctx: str) -> None:
    info = page.evaluate(
        """() => {
            const bodies = Array.from(document.querySelectorAll('.osp-frame-ow-code-body'));
            const perPane = bodies.map(b => {
                const spans = Array.from(b.querySelectorAll('.osp-rich-text span[style]'));
                const tokens = new Set();
                for (const sp of spans) {
                    const m = /--osp-brand-(syn[A-Za-z]+)/.exec(sp.getAttribute('style') || '');
                    if (m) tokens.add(m[1]);
                }
                const firstRich = b.querySelector('.osp-rich-text');
                const ws = firstRich ? getComputedStyle(firstRich).whiteSpace : '';
                return { spanCount: spans.length, tokens: Array.from(tokens), whiteSpace: ws };
            });
            return { paneCount: bodies.length, perPane };
        }"""
    )
    assert info["paneCount"] == 2, f"[{ctx}] Expected 2 side-by-side code panes, got {info}"
    for idx, pane in enumerate(info["perPane"]):
        assert pane["spanCount"] >= 5, f"[{ctx}] Pane {idx} missing syntax spans: {pane}"
        assert len(pane["tokens"]) >= 3, f"[{ctx}] Pane {idx} needs >=3 distinct syntax colors, got {pane['tokens']}"
        assert "synGutter" in pane["tokens"], f"[{ctx}] Pane {idx} missing gutter token: {pane['tokens']}"
        assert pane["whiteSpace"] == "pre", f"[{ctx}] Pane {idx} white-space must be pre, got {pane['whiteSpace']!r}"


def assert_copy_for_ai_brief(brief: str, spec: LanguageSpec, expected_sym: str, ctx: str) -> None:
    assert "Overwatch Overfit Candidate" in brief, f"[{ctx}] AI brief missing header: {brief}"
    assert expected_sym in brief, f"[{ctx}] AI brief missing symbol {expected_sym}: {brief}"
    assert spec.prod_rel in brief, f"[{ctx}] AI brief missing prod path {spec.prod_rel}: {brief}"
    assert "Counterexample by evaluation" in brief, f"[{ctx}] AI brief missing the evaluated counterexample: {brief}"
    assert "[prolog:" in brief, f"[{ctx}] AI brief missing Prolog derivation trace: {brief}"
    assert "composite=" in brief and "cosine=" in brief, f"[{ctx}] AI brief missing technical scores: {brief}"
    assert "anti-overfit" in brief, f"[{ctx}] AI brief missing anti-overfit action: {brief}"


def wait_for_text(page: Page, needle: str, timeout_ms: int = 20000) -> None:
    page.wait_for_function(
        "(needle) => document.body.innerText.includes(needle)",
        arg=needle,
        timeout=timeout_ms,
    )


def wait_for_scan_count(base_url: str, expected_min: int, timeout_s: float = 15.0) -> dict:
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        t = fetch_json(f"{base_url}/e2e-telemetry")
        if len(t["scans"]) >= expected_min:
            return t
        time.sleep(0.15)
    raise AssertionError(f"Timed out waiting for scan count >= {expected_min}")


# --- 3 Reusable Multi-Interaction VSIX E2E Tests Per Language ---


def run_test_1_inspection_and_actions(page: Page, base_url: str, spec: LanguageSpec, ws_root: Path) -> None:
    ctx = f"{spec.lang_id}:inspection_and_actions"
    url = f"{base_url}/?root={urllib.parse.quote(str(ws_root))}&dark=true"
    page.goto(url, wait_until="domcontentloaded")
    wait_for_text(page, "PRODUCTION CODE")
    wait_for_text(page, spec.suspect_fn)
    wait_for_text(page, "MATCHING TEST")
    page.wait_for_timeout(450)

    body = page.locator("body").inner_text()
    assert_no_human_jargon(body, ctx)
    assert_no_ai_card_soup(page, ctx)
    assert_real_syntax_highlighting(page, ctx)

    # Spec-derived assertions on unified check columns, copied literal, and zero FP on clean fn
    assert "PROOF CHECK" in body and "SIMILARITY" in body, f"[{ctx}] Missing Proof Check / Similarity columns"
    assert "Compared against tests only" in body, f"[{ctx}] Missing test-only partition guarantee"
    assert spec.copied_literal in body, f"[{ctx}] Copied fixture literal `{spec.copied_literal}` missing from inspector"
    assert "Passes" in body and "breaks on" in body, f"[{ctx}] Missing plain-English proof counterexample"
    queue_text = page.locator(".osp-frame-ow-queue").inner_text()
    assert spec.suspect_fn in queue_text, f"[{ctx}] Suspect fn `{spec.suspect_fn}` missing from queue"
    assert spec.review_fn in queue_text, f"[{ctx}] Review fn `{spec.review_fn}` missing from queue"
    assert spec.clean_fn not in queue_text, f"[{ctx}] FALSE POSITIVE: clean fn `{spec.clean_fn}` appeared in queue!"

    # Interaction 2: Click second finding row and verify inspector switches live
    rows = page.locator(".osp-frame-ow-queue .osp-row")
    assert rows.count() == 2, f"[{ctx}] Expected exactly 2 flagged rows, got {rows.count()}"
    rows.nth(1).click()
    page.wait_for_timeout(450)
    detail_after_switch = page.locator(".osp-frame-ow-detail").inner_text()
    assert spec.review_fn in detail_after_switch, f"[{ctx}] Clicking row 2 did not select `{spec.review_fn}`"
    assert_no_human_jargon(detail_after_switch, f"{ctx}:row2")
    assert_real_syntax_highlighting(page, f"{ctx}:row2")

    # Interaction 3: Severity filter tabs (Likely -> Check -> All) verifying exact partition N + M == 2 and N >= 1
    likely_btn = page.locator(".osp-frame-ow-header button", has_text="Likely (").first
    check_btn = page.locator(".osp-frame-ow-header button", has_text="Check (").first
    likely_label = likely_btn.inner_text().strip()
    check_label = check_btn.inner_text().strip()
    n_likely = int(likely_label.split("(")[1].split(")")[0])
    n_check = int(check_label.split("(")[1].split(")")[0])
    assert n_likely >= 1, f"[{ctx}] Expected >=1 Likely placeholder (suspect_fn), got {likely_label} / {check_label}"
    assert n_likely + n_check == 2, f"[{ctx}] Severity partition mismatch: {likely_label} + {check_label} != 2"

    likely_btn.click()
    page.wait_for_timeout(250)
    assert page.locator(".osp-frame-ow-queue .osp-row").count() == n_likely, f"[{ctx}] Likely filter row count mismatch"
    assert spec.suspect_fn in page.locator(".osp-frame-ow-queue").inner_text()

    check_btn.click()
    page.wait_for_timeout(250)
    assert page.locator(".osp-frame-ow-queue .osp-row").count() == n_check, f"[{ctx}] Check filter row count mismatch"
    if n_check == 0:
        assert "Nothing in this filter" in page.locator(".osp-frame-ow-queue").inner_text()
    else:
        assert spec.review_fn in page.locator(".osp-frame-ow-queue").inner_text()

    page.get_by_role("button", name="All (2)").click()
    page.wait_for_timeout(250)
    assert page.locator(".osp-frame-ow-queue .osp-row").count() == 2, f"[{ctx}] All filter should restore 2 rows"
    rows.nth(0).click()
    page.wait_for_timeout(300)

    # Interaction 4 & 5: Open Code + Open Test -> assert exact host-call paths & lines
    page.get_by_role("button", name="Open Code").click()
    page.wait_for_timeout(250)
    page.get_by_role("button", name="Open Test").click()
    page.wait_for_timeout(250)
    tel = fetch_json(f"{base_url}/e2e-telemetry")
    opened = tel["openedLocations"]
    assert len(opened) >= 2, f"[{ctx}] Expected >=2 openLocation calls, got {opened}"
    assert opened[0]["path"].endswith(spec.prod_rel), f"[{ctx}] Open Code wrong path: {opened[0]}"
    assert opened[0]["line"] >= 1, f"[{ctx}] Open Code invalid line: {opened[0]}"
    assert opened[1]["path"].endswith(spec.test_rel), f"[{ctx}] Open Test wrong path: {opened[1]}"
    assert opened[1]["line"] >= 1, f"[{ctx}] Open Test invalid line: {opened[1]}"

    # Interaction 6: Copy for AI -> assert technical payload + plain-English human DOM + Dismiss banner
    page.get_by_role("button", name="Copy for AI").click()
    wait_for_text(page, "Copied context for AI")
    tel2 = fetch_json(f"{base_url}/e2e-telemetry")
    assert len(tel2["copiedBriefs"]) == 1, f"[{ctx}] Expected 1 copied AI brief, got {tel2['copiedBriefs']}"
    assert_copy_for_ai_brief(tel2["copiedBriefs"][0], spec, spec.suspect_fn, ctx)
    assert_no_human_jargon(page.locator("body").inner_text(), f"{ctx}:post_copy")
    page.get_by_role("button", name="Dismiss").click()
    page.wait_for_timeout(200)
    assert "Copied context for AI" not in page.locator("body").inner_text(), f"[{ctx}] Dismiss did not clear notice"


def run_test_2_modes_theme_and_settings(page: Page, base_url: str, spec: LanguageSpec, ws_root: Path) -> None:
    ctx = f"{spec.lang_id}:modes_theme_settings"
    url = f"{base_url}/?root={urllib.parse.quote(str(ws_root))}&dark=true"
    page.goto(url, wait_until="domcontentloaded")
    wait_for_text(page, spec.suspect_fn)
    tel = wait_for_scan_count(base_url, 1)
    assert tel["scans"][0]["mode"] == "both", f"[{ctx}] Initial scan must run in mode=both: {tel['scans']}"

    # Interaction 1: Switch to Proof Only -> live --mode kernel rescan
    page.get_by_role("button", name="Proof Only").click()
    tel = wait_for_scan_count(base_url, 2)
    wait_for_text(page, "Skipped (Proof Only mode)")
    assert tel["scans"][1]["mode"] == "kernel", f"[{ctx}] Expected mode=kernel: {tel['scans']}"
    assert tel["scans"][1]["findingsCount"] == 2, f"[{ctx}] Proof Only must catch both overfits: {tel['scans'][1]}"
    body_kernel = page.locator("body").inner_text()
    assert "Passes" in body_kernel and "breaks on" in body_kernel, f"[{ctx}] Proof Only missing counterexample"
    assert spec.clean_fn not in page.locator(".osp-frame-ow-queue").inner_text(), f"[{ctx}] FP in Proof Only!"

    # Interaction 2: Switch to Similarity Only -> live --mode embeddings rescan
    page.get_by_role("button", name="Similarity Only").click()
    tel = wait_for_scan_count(base_url, 3)
    wait_for_text(page, "Skipped (Similarity Only mode)")
    assert tel["scans"][2]["mode"] == "embeddings", f"[{ctx}] Expected mode=embeddings: {tel['scans']}"
    assert tel["scans"][2]["findingsCount"] == 2, f"[{ctx}] Similarity Only must catch both overfits: {tel['scans'][2]}"
    assert "% match" in page.locator("body").inner_text(), f"[{ctx}] Similarity Only missing % match"

    # Interaction 3: Switch back to All Checks -> live --mode both rescan
    page.get_by_role("button", name="All Checks").click()
    tel = wait_for_scan_count(base_url, 4)
    wait_for_text(page, "Proof + Similarity")
    assert tel["scans"][3]["mode"] == "both", f"[{ctx}] Expected mode=both: {tel['scans']}"

    # Interaction 4: Toggle Light / Dark themes and verify Overwatch Carbon Foundry / Archival Paper colors
    dark_bg = page.evaluate("() => getComputedStyle(document.querySelector('.osp-frame-overwatch-shell')).backgroundColor")
    assert dark_bg == "rgb(16, 18, 20)", f"[{ctx}] Expected Carbon Foundry dark #101214, got {dark_bg}"
    page.get_by_role("button", name="Light").click()
    page.wait_for_timeout(250)
    light_bg = page.evaluate("() => getComputedStyle(document.querySelector('.osp-frame-overwatch-shell')).backgroundColor")
    assert light_bg == "rgb(250, 250, 248)", f"[{ctx}] Expected Archival Paper light #FAFAF8, got {light_bg}"
    page.get_by_role("button", name="Dark").click()
    page.wait_for_timeout(250)
    dark_bg2 = page.evaluate("() => getComputedStyle(document.querySelector('.osp-frame-overwatch-shell')).backgroundColor")
    assert dark_bg2 == "rgb(16, 18, 20)", f"[{ctx}] Failed to toggle back to dark #101214, got {dark_bg2}"

    # Interaction 5: Open Model Settings dialog, switch preset -> Ollama Nomic -> Local Hash -> Apply
    page.get_by_role("button", name="local-hash-v1").click()
    wait_for_text(page, "Choose any offline or cloud model")
    assert page.get_by_role("button", name="Apply", exact=True).count() >= 1, f"[{ctx}] Settings Apply button missing"
    page.get_by_role("button", name="Ollama Nomic").click()
    page.wait_for_timeout(150)
    page.get_by_role("button", name="Local Hash").click()
    page.wait_for_timeout(150)
    page.get_by_role("button", name="Apply", exact=True).click()
    tel = wait_for_scan_count(base_url, 5)
    page.wait_for_timeout(300)
    assert "Choose any offline or cloud model" not in page.locator("body").inner_text(), f"[{ctx}] Settings dialog stayed open"
    assert tel["scans"][4]["model"] == "local-hash-v1", f"[{ctx}] Unexpected model after apply: {tel['scans'][4]}"


def run_test_3_clean_zero_fp_and_rescan(page: Page, base_url: str, spec: LanguageSpec, clean_root: Path) -> None:
    ctx = f"{spec.lang_id}:clean_zero_fp_live_salsa"
    url = f"{base_url}/?root={urllib.parse.quote(str(clean_root))}&dark=true"
    page.goto(url, wait_until="domcontentloaded")
    wait_for_text(page, "No placeholders left over")
    page.wait_for_timeout(250)

    body = page.locator("body").inner_text()
    assert_no_human_jargon(body, ctx)
    assert_no_ai_card_soup(page, ctx)
    assert "No placeholders found" in body, f"[{ctx}] Missing clean status strip"
    assert "Live · Watching" in body, f"[{ctx}] Missing Live · Watching indicator"
    assert page.get_by_role("button", name="Rescan").count() == 0, f"[{ctx}] Manual Rescan button must NOT exist!"
    assert page.locator(".osp-frame-ow-queue .osp-row").count() == 0, f"[{ctx}] Clean repo should have 0 queue rows"
    tel = wait_for_scan_count(base_url, 1)
    assert tel["scans"][0]["findingsCount"] == 0, f"[{ctx}] Clean repo had FPs in both mode: {tel['scans'][0]}"

    # Switch to Proof Only -> STILL 0 false positives & 0 files re-parsed (Salsa AST green!)
    page.get_by_role("button", name="Proof Only").click()
    tel = wait_for_scan_count(base_url, 2)
    wait_for_text(page, "No placeholders left over")
    assert tel["scans"][1]["findingsCount"] == 0, f"[{ctx}] Clean repo had FPs in kernel mode: {tel['scans'][1]}"
    assert tel["scans"][1]["filesReparsed"] == 0, f"[{ctx}] Mode switch must not re-parse ASTs: {tel['scans'][1]}"

    # Switch to Similarity Only -> STILL 0 false positives & 0 files re-parsed
    page.get_by_role("button", name="Similarity Only").click()
    tel = wait_for_scan_count(base_url, 3)
    wait_for_text(page, "No placeholders left over")
    assert tel["scans"][2]["findingsCount"] == 0, f"[{ctx}] Clean repo had FPs in embeddings mode: {tel['scans'][2]}"
    assert tel["scans"][2]["filesReparsed"] == 0, f"[{ctx}] Mode switch must not re-parse ASTs: {tel['scans'][2]}"

    # Return to All Checks, then EDIT A REAL FILE ON DISK -> live watcher automatically processes ONLY that 1 file!
    page.get_by_role("button", name="All Checks").click()
    wait_for_scan_count(base_url, 4)
    page.wait_for_timeout(200)
    target_file = clean_root / spec.prod_rel
    orig_text = target_file.read_text(encoding="utf-8")
    comment_prefix = "#" if spec.lang_id == "python" else "//"
    target_file.write_text(f"{orig_text}\n{comment_prefix} live salsa delta edit\n", encoding="utf-8")
    tel = wait_for_scan_count(base_url, 5, timeout_s=15.0)
    delta_scan = tel["scans"][4]
    assert delta_scan["changedFile"] != "", f"[{ctx}] Live watcher did not report changedFile: {delta_scan}"
    assert delta_scan["filesReparsed"] == 1, f"[{ctx}] Expected ONLY 1 file AST re-parsed, got: {delta_scan}"
    assert delta_scan["findingsCount"] == 0, f"[{ctx}] Clean repo had FPs after live delta edit: {delta_scan}"


def main() -> None:
    assert E2E_SERVER.exists(), f"Missing {E2E_SERVER}; run `npm run build` in vscode/ first."
    selected = set(sys.argv[1:])
    langs = [l for l in LANGUAGES if not selected or l.lang_id in selected]
    assert langs, f"No languages matched filter {selected}"

    tmp_root = Path(tempfile.mkdtemp(prefix="ow-vsix-perlang-"))
    server_proc = None
    passed = 0
    total = len(langs) * 3
    try:
        # Prepare all language workspaces up front
        workspaces: dict[str, tuple[Path, Path]] = {}
        for spec in langs:
            ov = tmp_root / f"{spec.lang_id}-overfit"
            cl = tmp_root / f"{spec.lang_id}-clean"
            write_workspace(ov, spec.prod_rel, spec.prod_overfit, spec.test_rel, spec.test_source)
            write_workspace(cl, spec.prod_rel, spec.prod_clean, spec.test_rel, spec.test_source)
            workspaces[spec.lang_id] = (ov, cl)

        seed_ws = workspaces[langs[0].lang_id][0]
        server_proc = subprocess.Popen(
            ["node", str(E2E_SERVER), str(seed_ws), "0", "dark"],
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )
        assert server_proc.stdout is not None
        ready_line = server_proc.stdout.readline()
        meta = json.loads(ready_line)
        base_url = f"http://127.0.0.1:{meta['port']}"
        print(f"VSIX WASM E2E server ready on {base_url} ({len(langs)} languages × 3 multi-interaction tests = {total} tests)")

        with sync_playwright() as p:
            browser = p.chromium.launch()
            page = browser.new_page(viewport={"width": 1360, "height": 840})
            page_errors: list[str] = []
            page.on("pageerror", lambda err: page_errors.append(str(err)))

            for spec in langs:
                ov_root, cl_root = workspaces[spec.lang_id]
                page_errors.clear()

                run_test_1_inspection_and_actions(page, base_url, spec, ov_root)
                passed += 1
                print(f"  [PASS {passed:02d}/{total}] {spec.display_name:<10} · Test 1/3: inspection + syntax + filters + Open Code/Test + Copy for AI")

                run_test_2_modes_theme_and_settings(page, base_url, spec, ov_root)
                passed += 1
                print(f"  [PASS {passed:02d}/{total}] {spec.display_name:<10} · Test 2/3: Proof Only / Similarity Only / All Checks + Light/Dark + Model Settings")

                run_test_3_clean_zero_fp_and_rescan(page, base_url, spec, cl_root)
                passed += 1
                print(f"  [PASS {passed:02d}/{total}] {spec.display_name:<10} · Test 3/3: clean zero-FP across all modes + incremental Rescan")

                assert not page_errors, f"[{spec.lang_id}] Uncaught browser page errors: {page_errors}"

            browser.close()
        print(f"\nALL {passed}/{total} PER-LANGUAGE INTERACTIVE VSIX E2E TESTS PASSED!")
    finally:
        if server_proc is not None:
            server_proc.terminate()
            try:
                server_proc.wait(timeout=3)
            except subprocess.TimeoutExpired:
                server_proc.kill()
        shutil.rmtree(tmp_root, ignore_errors=True)


if __name__ == "__main__":
    main()
