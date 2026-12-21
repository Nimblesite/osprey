// Web Worker that hosts the Osprey WebAssembly compiler off the main thread.
// Implements [WASM-BROWSER-COMPILER] using the shared /wasm/browser-compiler.mjs
// host so the browser UI and headless smoke test run the exact same compile/run code.
import { compileProject, compileSource, runSource } from "/wasm/browser-compiler.mjs";

const COMPILER_URL = "/wasm/build/osprey-browser.wasm";
const RUNTIME_URL = "/wasm/build/osprey_runtime_wasm_arc.wasm";

let compilerPromise = null;
let runtimePromise = null;

async function fetchChecked(url) {
  const response = await fetch(url);
  if (!response.ok) {
    throw new Error(`Could not fetch ${url}: HTTP ${response.status}`);
  }
  return response;
}

function loadCompiler() {
  if (!compilerPromise) {
    compilerPromise = (async () => {
      const response = await fetchChecked(COMPILER_URL);
      if (typeof WebAssembly.compileStreaming === "function") {
        try {
          return await WebAssembly.compileStreaming(response.clone());
        } catch {
          // Fall back when a local server omits the application/wasm MIME type.
        }
      }
      return WebAssembly.compile(await response.arrayBuffer());
    })().catch((error) => {
      compilerPromise = null;
      throw error;
    });
  }
  return compilerPromise;
}

function loadRuntime() {
  if (!runtimePromise) {
    runtimePromise = fetchChecked(RUNTIME_URL)
      .then((response) => response.arrayBuffer())
      .then((buffer) => new Uint8Array(buffer))
      .catch((error) => {
        runtimePromise = null;
        throw error;
      });
  }
  return runtimePromise;
}

async function inspectModule(wasmBytes) {
  const compiled = await WebAssembly.compile(wasmBytes);
  const imports = WebAssembly.Module.imports(compiled).map(({ module, name, kind }) => ({
    module,
    name,
    kind,
  }));
  const exports = WebAssembly.Module.exports(compiled).map(({ name, kind }) => ({
    name,
    kind,
  }));
  return { imports, exports };
}

function classifyMode(imports, exports) {
  const nonWasi = imports.filter((entry) => entry.module !== "wasi_snapshot_preview1");
  const hasWebImport = nonWasi.some((entry) => entry.module === "osprey_web");
  const hasOtherImport = nonWasi.some((entry) => entry.module !== "osprey_web");
  const hasDispatcher = exports.some((entry) => entry.name === "osprey_web_dispatch");
  if (hasOtherImport) return "host";
  if (hasWebImport || hasDispatcher) return "web-app";
  return "wasi";
}

async function handleMessage(message) {
  const { type, filename, source, project } = message;
  if (type === "preload") {
    const [, runtime] = await Promise.all([loadCompiler(), loadRuntime()]);
    return {
      payload: { ready: true, runtimeBytes: runtime.byteLength },
      transfer: [],
    };
  }

  const [compiler, runtime] = await Promise.all([loadCompiler(), loadRuntime()]);
  const compileStart = performance.now();
  const wasm = project
    ? await compileProject(compiler, runtime, project.manifest, project.files)
    : await compileSource(compiler, runtime, filename, source);
  const compileMs = performance.now() - compileStart;
  const { imports, exports } = await inspectModule(wasm);

  if (type === "compile") {
    return {
      payload: {
        mode: "compile",
        compileMs,
        byteLength: wasm.byteLength,
        imports,
        exports,
        wasm,
      },
      transfer: [wasm.buffer],
    };
  }

  if (type === "run") {
    const mode = classifyMode(imports, exports);
    // Modules importing `osprey_web` run inside a dedicated bounded app worker
    // streaming render/command strings to the main-thread FerroUI host; other
    // host imports instantiate directly on the main thread.
    if (mode !== "wasi") {
      return {
        payload: {
          mode,
          compileMs,
          byteLength: wasm.byteLength,
          imports,
          exports,
          wasm,
        },
        transfer: [wasm.buffer],
      };
    }
    const runStart = performance.now();
    const output = await runSource(wasm);
    const runMs = performance.now() - runStart;
    return {
      payload: {
        mode: "wasi",
        output,
        compileMs,
        runMs,
        byteLength: wasm.byteLength,
        imports,
        exports,
        wasm,
      },
      transfer: [wasm.buffer],
    };
  }

  throw new Error(`Unknown browser-compiler worker command: ${String(type)}`);
}

self.addEventListener("message", async (event) => {
  const { id } = event.data ?? {};
  try {
    const { payload, transfer } = await handleMessage(event.data);
    self.postMessage({ id, ok: true, ...payload }, transfer);
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error);
    self.postMessage({ id, ok: false, error: detail });
  }
});
