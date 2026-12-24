#!/usr/bin/env python3
"""Captures real screenshots of the compiled Overwatch Osprey Native WASM VS Code webview."""
import json
import os
import subprocess
import sys
import time
from pathlib import Path
from playwright.sync_api import sync_playwright

EXT_ROOT = Path(__file__).resolve().parent.parent
SERVER_JS = EXT_ROOT / "out" / "vsix-e2e-server.cjs"


def start_bridge(workspace_root: str, mode: str = "dark"):
    proc = subprocess.Popen(
        ["node", str(SERVER_JS), workspace_root, "0", mode],
        cwd=str(EXT_ROOT),
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        text=True,
    )
    assert proc.stdout is not None
    line = proc.stdout.readline().strip()
    if not line:
        err = proc.stderr.read() if proc.stderr else ""
        raise RuntimeError(f"VSIX bridge failed to start: {err}")
    info = json.loads(line)
    return proc, info


def capture_all(out_dir: Path, cf6_root: str, clean_root: str):
    out_dir.mkdir(parents=True, exist_ok=True)
    with sync_playwright() as p:
        browser = p.chromium.launch(headless=True)
        context = browser.new_context(viewport={"width": 1360, "height": 860}, device_scale_factor=2)

        # 1. Vulnerable commit cf6cc4c3 (3 real overfits)
        proc, info = start_bridge(cf6_root, "dark")
        try:
            url = f"http://127.0.0.1:{info['port']}/"
            page = context.new_page()
            page.goto(url, wait_until="domcontentloaded")
            # 1. Vulnerable commit cf6cc4c3 (3 real overfits)
            page.get_by_text("missing_plan").first.wait_for(timeout=30000)
            page.get_by_text("● Live · Watching").first.wait_for(timeout=15000)
            page.get_by_text("11 │").first.wait_for(timeout=15000)
            time.sleep(0.4)
            assert page.get_by_role("button", name="Rescan").count() == 0, "Manual Rescan button must NOT exist!"
            unknown = page.locator(".osp-symbol-unknown").count()
            assert unknown == 0, f"Found {unknown} unknown symbols in WASM webview!"
            assert page.locator("#osprey-diagnostics").is_hidden(), "Diagnostics banner must be hidden!"
            assert page.locator(".osp-frame-ow-code-body .osp-rich-text span[style*='--osp-brand-syn']").count() >= 10, "Missing syntax highlighting!"
            page.screenshot(path=str(out_dir / "vsix-1-findings-dark.png"))

            # Click second finding (`reduce_lambda_inner`) live inside WASM!
            page.get_by_text("reduce_lambda_inner").first.click()
            page.get_by_text("unguarded_else_branch").first.wait_for(timeout=10000)
            time.sleep(0.35)
            assert page.locator("#osprey-diagnostics").is_hidden(), "Diagnostics banner must stay hidden!"
            page.screenshot(path=str(out_dir / "vsix-2-second-finding.png"))

            # Open model settings sheet live inside WASM!
            model_btn = page.locator("button", has_text="local-hash-v1").first
            model_btn.click()
            page.get_by_text("Choose any offline or cloud model").first.wait_for(timeout=10000)
            time.sleep(0.3)
            page.screenshot(path=str(out_dir / "vsix-3-model-picker.png"))

            # Close sheet and toggle Light mode live inside WASM!
            page.locator("button", has_text="Cancel").first.click()
            page.get_by_text("Choose any offline or cloud model").first.wait_for(state="hidden", timeout=10000)
            page.get_by_text("missing_plan").first.click()
            time.sleep(0.25)
            page.locator("button", has_text="Light").first.click()
            page.locator("button", has_text="Dark").first.wait_for(timeout=10000)
            time.sleep(0.35)
            page.screenshot(path=str(out_dir / "vsix-4-findings-light.png"))
            page.close()
        finally:
            proc.terminate()
            proc.wait(timeout=5)

        # 2. Clean fixed commit 109afa13 (0 overfits)
        proc2, info2 = start_bridge(clean_root, "dark")
        try:
            url2 = f"http://127.0.0.1:{info2['port']}/"
            page2 = context.new_page()
            page2.goto(url2, wait_until="domcontentloaded")
            page2.get_by_text("No placeholders left over").first.wait_for(timeout=15000)
            time.sleep(0.35)
            unknown2 = page2.locator(".osp-symbol-unknown").count()
            assert unknown2 == 0, f"Found {unknown2} unknown symbols in clean view!"
            assert page2.locator("#osprey-diagnostics").is_hidden(), "Diagnostics banner must be hidden on clean view!"
            page2.screenshot(path=str(out_dir / "vsix-5-clean-verified.png"))
            page2.close()
        finally:
            proc2.terminate()
            proc2.wait(timeout=5)

        browser.close()
        assert info["lspDiagnostics"] >= 3, f"Expected >=3 LSP diagnostics on cf6cc4c3, got {info['lspDiagnostics']}"
        assert info2["lspDiagnostics"] == 0, f"Expected 0 LSP diagnostics on 109afa13, got {info2['lspDiagnostics']}"
        print(json.dumps({
            "ok": True,
            "cf6LspDiagnostics": info["lspDiagnostics"],
            "cleanLspDiagnostics": info2["lspDiagnostics"],
            "screenshots": sorted(p.name for p in out_dir.glob("*.png")),
        }))


if __name__ == "__main__":
    out = Path(sys.argv[1]) if len(sys.argv) > 1 else Path("/tmp/ow-shots-pass1/vsix")
    cf6 = sys.argv[2] if len(sys.argv) > 2 else "/tmp/ow-demo-cf6"
    clean = sys.argv[3] if len(sys.argv) > 3 else "/tmp/ow-demo-109"
    capture_all(out, cf6, clean)
