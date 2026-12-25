#!/usr/bin/env node
// Builds the Overwatch VS Code extension:
// 1) Compiles paper-thin extension host + osprey-ui wasi-worker via esbuild/tsc
// 2) Bundles browser webview module (`out/webview.js`)
// 3) Stages BOTH compiled Osprey WASM modules (`assets/overwatch-ext.wasm` + `assets/overwatch-ui.wasm`),
//    `assets/overwatch.css`, `bin/overwatch`, and `media/icon.png`
import { execFileSync } from "node:child_process";
import * as fs from "node:fs";
import * as path from "node:path";
import { fileURLToPath } from "node:url";

const extRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = path.resolve(extRoot, "../../..");
const ospreyUiDir = path.join(repoRoot, "src/toolchain/vscode-extension/client/src/osprey-ui");
const nativeAbiFile = path.join(ospreyUiDir, "generated/native-abi.ts");
const esbuildBin = path.join(extRoot, "node_modules", "@esbuild", "linux-x64", "bin", "esbuild");
const tscBin = path.join(extRoot, "node_modules", ".bin", "tsc");

fs.mkdirSync(path.join(extRoot, "out", "osprey-ui"), { recursive: true });
fs.mkdirSync(path.join(extRoot, "assets"), { recursive: true });
fs.mkdirSync(path.join(extRoot, "bin"), { recursive: true });

// 0. Ensure shared native-abi.ts is generated in vscode-extension
if (!fs.existsSync(nativeAbiFile)) {
  execFileSync(process.execPath, [path.join(repoRoot, "src/toolchain/vscode-extension/scripts/generate-native-abi.mjs")], { cwd: repoRoot, stdio: "inherit" });
}

// 1. Typecheck cleanly with tsc
execFileSync(tscBin, ["--noEmit"], { cwd: extRoot, stdio: "inherit" });

// 2-4. Bundle extension host, WASI worker, webview client, E2E server, and wasmHost
const common = ["--bundle", "--platform=node", "--format=cjs", "--target=node20", "--sourcemap"];
const nodeBundles = [
  [path.join(extRoot, "src/extension.ts"), "out/extension.js", ["--external:vscode", "--external:@vscode/codicons"]],
  [path.join(ospreyUiDir, "wasi-worker.ts"), "out/wasi-worker.js", []],
  [path.join(extRoot, "scripts/vsix-e2e-server.ts"), "out/vsix-e2e-server.cjs", []],
  [path.join(extRoot, "src/wasmHost.ts"), "out/wasmHost.cjs", []],
];
for (const [entry, outRel, extra] of nodeBundles) {
  execFileSync(esbuildBin, [entry, ...common, ...extra, `--outfile=${path.join(extRoot, outRel)}`], {
    cwd: extRoot,
    stdio: "inherit",
  });
}

execFileSync(esbuildBin, [
  path.join(ospreyUiDir, "webview/main.ts"),
  "--bundle",
  "--platform=browser",
  "--format=esm",
  "--target=es2022",
  `--outfile=${path.join(extRoot, "out/webview.js")}`,
], { cwd: extRoot, stdio: "inherit" });

// 5. Stage BOTH compiled Osprey Native WASM modules, CSS, and native ARC binary
const extWasmSrc = path.join(repoRoot, "target/overwatch-ui/overwatch-ext.wasm");
const uiWasmSrc = path.join(repoRoot, "target/overwatch-ui/overwatch-ui.wasm");
const cssSrc = path.join(repoRoot, "src/osprey/packages/overwatch/ui/assets/overwatch.css");
const binSrc = path.join(repoRoot, "target/overwatch");

if (fs.existsSync(extWasmSrc)) fs.copyFileSync(extWasmSrc, path.join(extRoot, "assets/overwatch-ext.wasm"));
if (fs.existsSync(uiWasmSrc)) fs.copyFileSync(uiWasmSrc, path.join(extRoot, "assets/overwatch-ui.wasm"));
if (fs.existsSync(cssSrc)) fs.copyFileSync(cssSrc, path.join(extRoot, "assets/overwatch.css"));
if (fs.existsSync(binSrc)) {
  const dest = path.join(extRoot, "bin/overwatch");
  fs.copyFileSync(binSrc, dest);
  fs.chmodSync(dest, 0o755);
}

console.log("Overwatch VS Code extension built successfully -> out/, assets/{overwatch-ext,overwatch-ui}.wasm, bin/");
