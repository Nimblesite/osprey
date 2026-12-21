// Shared WebAssembly compiler loader and compile-only entry point [WASM-BROWSER-COMPILER].
// The compiler worker uses both compileOnly and runCompiledWasi off-thread. When a worker's
// native stack is too small for a large project (WebKit gives Workers 512 KB), the main thread
// retries ONLY compileOnly — untrusted WASI guest code always executes inside a Worker.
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

export async function preloadCompiler() {
  const [, runtime] = await Promise.all([loadCompiler(), loadRuntime()]);
  return { ready: true, runtimeBytes: runtime.byteLength };
}

export async function compileOnly({ type, filename, source, project }) {
  const [compiler, runtime] = await Promise.all([loadCompiler(), loadRuntime()]);
  const compileStart = performance.now();
  const wasm = project
    ? await compileProject(compiler, runtime, project.manifest, project.files)
    : await compileSource(compiler, runtime, filename, source);
  const compileMs = performance.now() - compileStart;
  const { imports, exports } = await inspectModule(wasm);
  const mode = type === "compile" ? "compile" : classifyMode(imports, exports);
  return {
    mode,
    compileMs,
    byteLength: wasm.byteLength,
    imports,
    exports,
    wasm,
  };
}

export async function runCompiledWasi(wasm) {
  const runStart = performance.now();
  const output = await runSource(wasm);
  const runMs = performance.now() - runStart;
  return { mode: "wasi", output, runMs, byteLength: wasm.byteLength, wasm };
}
