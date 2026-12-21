// Worker RPC and FerroUI / osprey_web browser host lifecycle [WASM-BROWSER-COMPILER].
import { createSceneHost } from "/js/wasm-scene-host.mjs";

const COMPILER_WORKER_URL = "/js/wasm-compiler-worker.mjs";
const COMPILER_CORE_URL = "/js/wasm-compiler-core.mjs";
const APP_WORKER_URL = "/js/wasm-app-worker.mjs";
const FERROUI_HOST_URL = "/wasm/ferroui-host.mjs";
const FERROUI_ABI_URL = "/wasm/build/ferroui-abi.json";
const COMPILER_TIMEOUT_MS = 30_000;
// Multi-file bundles (e.g. 30-file Flosprey Counter) need a larger finite budget on slow CI runners.
const PROJECT_COMPILER_TIMEOUT_MS = 90_000;
const APP_EVENT_TIMEOUT_MS = 10_000;

function rejectAll(map, reason) {
  for (const { reject, timer } of map.values()) {
    clearTimeout(timer);
    reject(new Error(reason));
  }
  map.clear();
}

function sendRpc(worker, pending, id, payload, transfer, timeoutMs, onTimeout) {
  const { promise, resolve, reject } = Promise.withResolvers();
  const timer = setTimeout(() => {
    pending.delete(id);
    onTimeout();
    reject(new Error(`Timed out after ${timeoutMs / 1000}s.`));
  }, timeoutMs);
  pending.set(id, { resolve, reject, timer });
  worker.postMessage({ id, ...payload }, transfer);
  return promise;
}

export function createCompilerRuntime() {
  let compilerWorker = null;
  let nextCompilerId = 1;
  const compilerPending = new Map();

  let appWorker = null;
  let nextAppId = 1;
  const appPending = new Map();
  let ferroCleanup = null;

  function resetCompiler(reason) {
    if (compilerWorker) {
      compilerWorker.terminate();
      compilerWorker = null;
    }
    rejectAll(compilerPending, reason);
  }

  function ensureCompilerWorker() {
    if (!compilerWorker) {
      const worker = new Worker(COMPILER_WORKER_URL, { type: "module" });
      worker.addEventListener("message", (event) => {
        const { id, ok, error, compileStackOverflow, ...rest } = event.data ?? {};
        const slot = compilerPending.get(id);
        if (!slot) return;
        clearTimeout(slot.timer);
        compilerPending.delete(id);
        if (ok) {
          slot.resolve(rest);
        } else {
          const failure = new Error(error || "Browser compiler worker failed.");
          if (compileStackOverflow) failure.compileStackOverflow = true;
          slot.reject(failure);
        }
      });
      worker.addEventListener("error", (event) => {
        resetCompiler(event.message || "Browser compiler worker crashed.");
      });
      compilerWorker = worker;
    }
    return compilerWorker;
  }

  function sendCompilerRpc(payload, transfer = [], timeoutMs = COMPILER_TIMEOUT_MS) {
    return sendRpc(
      ensureCompilerWorker(),
      compilerPending,
      nextCompilerId++,
      payload,
      transfer,
      timeoutMs,
      () => resetCompiler(`Timed out after ${timeoutMs / 1000}s; worker restarted.`),
    );
  }

  async function retryCompileOnMainThread(payload) {
    const core = await import(COMPILER_CORE_URL);
    const compiled = await core.compileOnly(payload);
    if (payload.type !== "run" || compiled.mode !== "wasi") return compiled;
    // Untrusted WASI guest code always runs inside the bounded worker, never on the main thread.
    const run = await sendCompilerRpc(
      { type: "run-wasm", wasm: compiled.wasm },
      [compiled.wasm.buffer],
      COMPILER_TIMEOUT_MS,
    );
    return { ...compiled, output: run.output, runMs: run.runMs, wasm: run.wasm };
  }

  async function callCompiler(payload) {
    const timeoutMs = payload.project ? PROJECT_COMPILER_TIMEOUT_MS : COMPILER_TIMEOUT_MS;
    try {
      return await sendCompilerRpc(payload, [], timeoutMs);
    } catch (error) {
      if (error && typeof error === "object" && error.compileStackOverflow) {
        return retryCompileOnMainThread(payload);
      }
      throw error;
    }
  }

  function stopGuest(reason = "Guest session ended.") {
    if (typeof ferroCleanup === "function") {
      ferroCleanup();
      ferroCleanup = null;
    }
    if (appWorker) {
      appWorker.terminate();
      appWorker = null;
    }
    rejectAll(appPending, reason);
  }

  function trackCleanup(handle) {
    if (typeof handle === "function") ferroCleanup = handle;
    else if (handle && typeof handle.dispose === "function") ferroCleanup = () => handle.dispose();
  }

  function callGuest(payload, transfer = [], timeoutMs = APP_EVENT_TIMEOUT_MS) {
    if (!appWorker) return Promise.reject(new Error("No guest app worker is running."));
    return sendRpc(
      appWorker,
      appPending,
      nextAppId++,
      payload,
      transfer,
      timeoutMs,
      () => stopGuest(`Guest app timed out after ${timeoutMs / 1000}s.`),
    );
  }

  async function loadHost() {
    if (window.__ospreyFerroUiHost) return window.__ospreyFerroUiHost;
    return import(FERROUI_HOST_URL);
  }

  async function runWebApp(result, { hostElement, onStdout, onSceneFrame }) {
    stopGuest("Restarting guest app.");
    hostElement.replaceChildren();
    const dispatch = (message) => callGuest({ type: "dispatch", message });
    const scene = createSceneHost({ hostElement, dispatch, onFrame: onSceneFrame });
    trackCleanup(scene);

    const messages = [];
    let frameCount = 0;
    const worker = new Worker(APP_WORKER_URL, { type: "module" });
    appWorker = worker;
    worker.addEventListener("message", (event) => {
      const msg = event.data ?? {};
      if (msg.type === "stdout") return onStdout(msg.text);
      if (msg.type === "frame") {
        frameCount += 1;
        scene.renderFrame(msg.ops, msg.scheduled);
        return;
      }
      if (msg.type === "render" || msg.type === "command") {
        messages.push({ kind: msg.type, message: msg.message });
        const pre = document.createElement("pre");
        pre.className = "compiler-output";
        pre.textContent = messages.map((f) => `[${f.kind}] ${f.message}`).join("\n");
        hostElement.replaceChildren(pre);
        return;
      }
      const slot = appPending.get(msg.id);
      if (!slot) return;
      clearTimeout(slot.timer);
      appPending.delete(msg.id);
      if (msg.ok) slot.resolve(msg);
      else slot.reject(new Error(msg.error || "Guest app worker failed."));
    });
    worker.addEventListener("error", (event) => stopGuest(event.message || "Guest app worker crashed."));

    const info = await callGuest({ type: "start", wasm: result.wasm }, [result.wasm.buffer], COMPILER_TIMEOUT_MS);
    if (info.isSceneApp) {
      await scene.requestInitialFrame();
    }
    return {
      hasDispatcher: info.hasDispatcher,
      isSceneApp: info.isSceneApp,
      frames: frameCount || messages.length,
      dispatch,
    };
  }

  async function mountFerroUi(result, { hostId, hostElement, onStdout }) {
    stopGuest("Switching to FerroUI C ABI host.");
    hostElement.replaceChildren();
    const host = await loadHost();
    const mount = host && (host.mountFerroUi ?? host.default);
    if (typeof mount !== "function") {
      throw new Error("FerroUI host module does not export mountFerroUi(wasm, options).");
    }
    const abi = window.__ospreyFerroUiHost
      ? undefined
      : await fetch(FERROUI_ABI_URL).then((res) => {
          if (!res.ok) throw new Error(`Could not fetch ${FERROUI_ABI_URL}: HTTP ${res.status}`);
          return res.json();
        });
    const handle = await mount(result.wasm, { hostId, write: onStdout, abi });
    trackCleanup(handle);
  }

  return { callCompiler, stopGuest, runWebApp, mountFerroUi };
}
