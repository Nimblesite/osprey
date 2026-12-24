#!/usr/bin/env node
// Runtime tests exercising the REAL compiled pure-Osprey WASM extension controller
// (`assets/overwatch-ext.wasm` via `out/wasmHost.cjs`) AND static architectural
// guardrails enforcing that ALL state across Overwatch (VS Code extension WASM,
// Osprey Native UI WASM/Desktop, and core engine LSP/MCP) is centralized in pure
// Osprey `Signal<T>` with ZERO TypeScript state/LSP files or JS signal runtimes.

import assert from "node:assert/strict";
import fs from "node:fs";
import path from "node:path";
import test from "node:test";
import { createRequire } from "node:module";
import { fileURLToPath } from "node:url";

const require = createRequire(import.meta.url);
const scriptDir = path.dirname(fileURLToPath(import.meta.url));
const vscodeRoot = path.resolve(scriptDir, "..");
const pkgRoot = path.resolve(vscodeRoot, "..");

const { OverwatchWasmHost } = require(path.join(vscodeRoot, "out", "wasmHost.cjs"));

function makeFinding(id, filePath, symbol, severity, score) {
  return {
    severity,
    code: {
      id,
      path: filePath,
      symbol,
      language: "rust",
      startLine: 10,
      endLine: 25,
      contentHash: `hash-${id}`,
    },
    topScore: score,
    topCosine: score,
    topLiteralOverlap: 0.85,
    hypothesis: "loose literal guard",
    detectedBy: "both",
    kernelStatus: "refuted",
    kernelWitness: "x",
    kernelFixtures: 1,
    verdict: { kind: "unjudged" },
    neighbors: [
      {
        testId: `test-${id}`,
        testPath: "tests/t.rs",
        testSymbol: `test_${symbol}`,
        testStartLine: 1,
        testEndLine: 15,
        cosine: score,
        literalOverlap: 0.85,
        score,
        sharedLiterals: ["FIXTURE_ALPHA"],
      },
    ],
  };
}

function makeReportJson(root, findings, model = "local-hash-v1") {
  return JSON.stringify({
    root,
    analysisMode: "both",
    embeddingProvider: "local",
    embeddingModel: model,
    stats: {
      filesScanned: 12,
      filesReparsed: 1,
      codeUnits: 30,
      testUnits: 20,
      added: 1,
      updated: 0,
      evicted: 0,
      unchanged: 29,
      salsaRevision: 2,
      salsaEarlyCutoffs: 1,
      salsaMemoHits: 11,
      freshJudgeCalls: 0,
      cachedJudgeCalls: 0,
    },
    findings,
  });
}

test("Compiled overwatch-ext.wasm enforces scanTicket race guards, dirty-file projection, LSP config, and AI briefs", async () => {
  const host = await OverwatchWasmHost.start(vscodeRoot, "/repo");
  try {
    const init = host.state;
    assert.equal(init.workspaceRoot, "/repo");
    assert.equal(init.lsp.enabled, true);
    assert.equal(init.lsp.args[0], "lsp");
    assert.ok(
      init.lsp.documentSelector.some((s) => s.language === "osprey"),
      "overwatch-ext.wasm must emit Osprey LSP documentSelector",
    );
    assert.ok(init.modelPresets.length >= 6, "overwatch-ext.wasm must own model picker presets");

    const lspRev0 = init.revisions.lspConfig;
    const treeRev0 = init.revisions.findingsTree;

    // 1. Stale async scan ticket rejected without clobbering newer scan.
    const s1 = await host.dispatch("ext:beginScan", { changedFile: "src/a.rs" });
    assert.equal(s1.activeTicket, 1);
    assert.equal(s1.phase, "scanning");
    const s2 = await host.dispatch("ext:beginScan", { changedFile: "src/b.rs" });
    assert.equal(s2.activeTicket, 2);

    const staleJson = makeReportJson("/repo", [makeFinding("old", "src/a.rs", "old_fn", "Suspect", 0.88)]);
    const afterStale = await host.dispatch("ext:commitReport", { ticket: 1, clearedFile: "src/a.rs" }, staleJson);
    assert.equal(afterStale.phase, "scanning");
    assert.equal(afterStale.findingsCount, 0);

    // 2. Valid scan ticket commits atomically; lspConfig revision MUST stay untouched!
    const validJson = makeReportJson("/repo", [
      makeFinding("f1", "src/a.rs", "fn_a", "Suspect", 0.92),
      makeFinding("f2", "src/b.rs", "fn_b", "NeedsReview", 0.46),
    ]);
    const ready = await host.dispatch("ext:commitReport", { ticket: 2, clearedFile: "src/b.rs" }, validJson);
    assert.equal(ready.phase, "ready");
    assert.equal(ready.findingsCount, 2);
    assert.equal(ready.revisions.lspConfig, lspRev0, "report commit must NOT bump lspConfig revision");
    assert.ok(ready.revisions.findingsTree > treeRev0, "report commit must bump findingsTree revision");
    assert.equal(ready.selectedFinding?.id, "f1");
    assert.match(ready.selectedFinding?.aiBrief ?? "", /Overwatch Overfit Candidate/);

    // 3. Filter updates ONLY findingsTree & statusBar — engineTree & lspConfig stay retained!
    const engBeforeFilter = ready.revisions.engineTree;
    const suspect = await host.dispatch("ext:filter", { filter: "suspect" });
    assert.equal(suspect.findingsCount, 1);
    assert.equal(suspect.revisions.lspConfig, lspRev0);
    assert.equal(suspect.revisions.engineTree, engBeforeFilter);

    // 4. Marking src/a.rs dirty hides its stale row while preserving canonical findingTargets!
    await host.dispatch("ext:filter", { filter: "all" });
    const dirty = await host.dispatch("ext:markDirty", { path: "./src/a.rs" });
    assert.equal(dirty.dirtyCount, 1);
    assert.equal(dirty.findingsCount, 1);
    assert.equal(dirty.findingTargets.length, 2);
    assert.equal(dirty.revisions.lspConfig, lspRev0);

    // 5. Updating embedding model bumps lspConfig revision and updates LSP & CLI scan args!
    const ollama = await host.dispatch("ext:settings", { provider: "ollama", model: "nomic-embed-text" });
    assert.ok(ollama.revisions.lspConfig > lspRev0, "model change must bump lspConfig revision");
    assert.ok(ollama.lsp.args.includes("nomic-embed-text"));
    assert.ok(ollama.scanArgs.includes("nomic-embed-text"));

    // 6. Disabling LSP sets enabled=false and empty key.
    const noLsp = await host.dispatch("ext:settings", { lspEnabled: false });
    assert.equal(noLsp.lsp.enabled, false);
    assert.equal(noLsp.lsp.key, "");

    // 7. Watch delta queue + consume + workspace switch reset.
    const queued = await host.dispatch("ext:queueWatch", { path: "./src/changed.ospml" });
    assert.equal(queued.pendingWatchFile, "src/changed.ospml");
    const consumed = await host.dispatch("ext:consumeWatch");
    assert.equal(consumed.pendingWatchFile, "");

    const prevRev = consumed.revision;
    const switched = await host.dispatch("ext:workspace", { workspaceRoot: "/repo-two" });
    assert.equal(switched.workspaceRoot, "/repo-two");
    assert.equal(switched.findingsCount, 0);
    assert.equal(switched.revision, prevRev + 1);
  } finally {
    host.dispose();
  }
});

test("Static architectural guardrail: VS Code extension is a paper-thin stateless WASM shell (ZERO TS state/LSP logic)", () => {
  const srcDir = path.join(vscodeRoot, "src");
  const tsFiles = fs
    .readdirSync(srcDir)
    .filter((f) => f.endsWith(".ts"))
    .sort();

  // Banned TypeScript business-logic/state files: ALL replaced by pure Osprey `overwatch-ext.wasm`!
  for (const banned of ["lspClient.ts", "store.ts", "statusBar.ts", "findingsTree.ts", "modelPicker.ts", "types.ts"]) {
    assert.equal(
      tsFiles.includes(banned),
      false,
      `${banned} must NOT exist in TypeScript; its logic lives in pure Osprey ext/ -> assets/overwatch-ext.wasm`,
    );
  }
  assert.deepEqual(tsFiles, ["dashboard.ts", "extension.ts", "wasmHost.ts"]);

  const pkgJson = JSON.parse(fs.readFileSync(path.join(vscodeRoot, "package.json"), "utf8"));
  assert.equal(
    pkgJson.dependencies?.["@preact/signals-core"],
    undefined,
    "TypeScript signal runtime @preact/signals-core must NOT be installed; Osprey compiler-native Signal<T> owns all reactivity",
  );

  assert.equal(
    fs.existsSync(path.join(vscodeRoot, "assets", "overwatch-ext.wasm")),
    true,
    "assets/overwatch-ext.wasm must be staged in the VSIX",
  );

  for (const name of tsFiles) {
    const text = fs.readFileSync(path.join(srcDir, name), "utf8");
    assert.doesNotMatch(text, /@preact\/signals-core/, `${name} must not import JS signal runtimes`);
    assert.doesNotMatch(text, /\blet\s+lastReport\b/, `${name} must not hold local lastReport state`);
    assert.doesNotMatch(text, /language:\s*"osprey"/, `${name} must not hardcode LSP documentSelector in TS; read from overwatch-ext.wasm`);
    assert.doesNotMatch(text, /"--embedding-url"/, `${name} must not assemble LSP/CLI flags in TS; read from overwatch-ext.wasm`);
  }
});

test("Static architectural guardrail: ALL Osprey ext, Native UI, and core engine signals are centralized", () => {
  // 1. Pure-Osprey VS Code extension WASM (`ext/src/`)
  const extSrcDir = path.join(pkgRoot, "ext", "src");
  const extSig = fs.readFileSync(path.join(extSrcDir, "signals.ospml"), "utf8");
  assert.match(extSig, /\bmodule\s+ExtSignals\b/);
  for (const slice of [
    "ExtWorkspaceSig",
    "ExtSettingsSig",
    "ExtReportSig",
    "ExtDirtySig",
    "ExtFilterSig",
    "ExtSelectionSig",
    "ExtLifecycleSig",
    "ExtLspSig",
    "ExtDashboardSig",
    "ExtWatchSig",
  ]) {
    assert.match(extSig, new RegExp(`Signal<${slice}>`), `ext/src/signals.ospml must expose Signal<${slice}>`);
  }
  const extCtrl = fs.readFileSync(path.join(extSrcDir, "controller.ospml"), "utf8");
  assert.doesNotMatch(extCtrl, /perform\s+Signal</, "ext/src/controller.ospml must read signals only through ExtSignals");

  // 2. Osprey Native UI WASM/Desktop (`ui/src/`)
  const uiSrcDir = path.join(pkgRoot, "ui", "src");
  const uiFiles = fs
    .readdirSync(uiSrcDir)
    .filter((f) => f.endsWith(".ospml"))
    .map((f) => ({ name: f, text: fs.readFileSync(path.join(uiSrcDir, f), "utf8") }));

  for (const { name, text } of uiFiles) {
    assert.doesNotMatch(text, /\btype\s+UiState\b/, `${name} must not revive monolithic UiState god-record`);
    if (name === "signals.ospml") {
      assert.match(text, /\bmodule\s+Signals\b/);
      for (const slice of [
        "WorkspaceSignal",
        "ThemeSignal",
        "ScanSignal",
        "NoticeSignal",
        "FilterSignal",
        "SelectionSignal",
        "LayoutSignal",
        "ModelSettings",
        "ReportData",
        "SnippetState",
      ]) {
        assert.match(text, new RegExp(`Signal<${slice}>`), `signals.ospml must expose Signal<${slice}>`);
      }
      for (const region of ["root", "header", "telemetry", "notice", "body", "queue", "detail", "modal"]) {
        assert.match(text, new RegExp(`Keyed::region\\s*\\([^)]*"${region}"`), `signals.ospml must key region "${region}"`);
      }
    } else {
      assert.doesNotMatch(
        text,
        /perform\s+Signal</,
        `${name} must not call perform Signal<...>.read directly; read through centralized Signals::*`,
      );
    }
  }

  // 3. Core engine (`src/`): zero `mut` in src/, centralized `SessionSignals` for LSP & MCP
  const engineSrcDir = path.join(pkgRoot, "src");
  const engineFiles = fs
    .readdirSync(engineSrcDir)
    .filter((f) => f.endsWith(".ospml"))
    .map((f) => ({ name: f, text: fs.readFileSync(path.join(engineSrcDir, f), "utf8") }));

  for (const { name, text } of engineFiles) {
    if (name !== "embed.ospml") {
      assert.doesNotMatch(text, /^\s*mut\s+/m, `${name} must not declare scattered mut state`);
    }
    if (name !== "session_signals.ospml") {
      assert.doesNotMatch(
        text,
        /perform\s+Signal</,
        `${name} must read engine session signals only through SessionSignals`,
      );
    }
  }
  const lspText = fs.readFileSync(path.join(engineSrcDir, "lsp.ospml"), "utf8");
  const mcpText = fs.readFileSync(path.join(engineSrcDir, "mcp.ospml"), "utf8");
  assert.match(lspText, /SessionSignals::Store/, "lsp.ospml must back Session with SessionSignals::Store");
  assert.match(mcpText, /SessionSignals::Store/, "mcp.ospml must back Session with SessionSignals::Store");
});
