// [NATIVE-SHM-WASM]: one worker thread holds a real Osprey application instance. `_start` runs
// once, every call is an export of the same module, and each call's four runs are copied out of
// linear memory. The fixture is the Proof Workbench application built in this repository.
import * as assert from "assert";
import * as fs from "node:fs";
import * as path from "node:path";
import { readAsks } from "../../client/src/osprey-ui/asks";
import { VIEW_ROW_BYTES } from "../../client/src/osprey-ui/generated/native-abi";
import { compileWasi } from "../../client/src/osprey-ui/wasi";
import { startNativeRuntime, type FrameResult } from "../../client/src/osprey-ui/wasi-runner";
import { readFrame } from "../../client/src/osprey-ui/webview/rows";

const extension = path.resolve(__dirname, "..", "..", "..");

async function workbenchModule(): Promise<WebAssembly.Module> {
  const wasm = path.resolve(extension, "..", "..", "..", "target", "workbench.wasm");
  assert.ok(fs.existsSync(wasm), `build target/workbench.wasm first: ${wasm}`);
  return await compileWasi(fs.readFileSync(wasm));
}

function words(frame: FrameResult): string {
  return new TextDecoder().decode(new Uint8Array(frame.runs.text));
}

const open = { now: 1, offset: 0, platform: "vscode", home: "/home", dark: true, arguments: ["--unused"] };

suite("native live instance", () => {
  let module: WebAssembly.Module;

  suiteSetup(async function () { this.timeout(30000); module = await workbenchModule(); });

  test("one instance runs _start once and answers calls with whole frames", async () => {
    const runtime = startNativeRuntime(module);
    try {
      const first = await runtime.open(open);
      assert.strictEqual(first.status, 0);
      assert.ok(first.runs.views.byteLength >= VIEW_ROW_BYTES, "Workbench publishes controls");
      const shown = readFrame({ shapes: first.runs.shapes, views: first.runs.views, text: first.runs.text });
      assert.ok(shown.roots.length >= 1);
      assert.ok(words(first).length > 0);
      assert.ok(Array.isArray(readAsks(first.runs.asks, first.runs.text)));

      const appearance = await runtime.event({ kind: 11, ordinal: 0, words: "", detail: "", x: 0, y: 0, down: false, shift: false });
      assert.strictEqual(appearance.status, 0, "appearance events leave Workbench drawn");
      assert.ok(appearance.revision > first.revision, "each call seals a new revision");

      const refused = await runtime.event({ kind: 0, ordinal: 999999, words: "", detail: "", x: 0, y: 0, down: false, shift: false });
      assert.strictEqual(refused.status, 1, "a refused event still draws a whole frame");
      assert.ok(refused.runs.views.byteLength >= VIEW_ROW_BYTES);
    } finally {
      runtime.dispose();
    }
  });

  test("an application instance answers one call at a time and stops when disposed", async () => {
    const runtime = startNativeRuntime(module);
    const [first, second] = await Promise.all([runtime.open(open), runtime.open(open)]);
    assert.strictEqual(first.runs.views.byteLength, second.runs.views.byteLength);
    runtime.dispose();
    await assert.rejects(runtime.event({ kind: 0, ordinal: 0, words: "", detail: "", x: 0, y: 0, down: false, shift: false }), /disposed/);
  });
});
