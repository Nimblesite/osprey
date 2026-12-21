// Worker RPC and FerroUI / osprey_web browser host lifecycle [WASM-BROWSER-COMPILER].
import { createSceneHost } from "/js/wasm-scene-host.mjs";

const COMPILER_WORKER_URL = "/js/wasm-compiler-worker.mjs";
const APP_WORKER_URL = "/js/wasm-app-worker.mjs";
const FERROUI_HOST_URL = "/wasm/ferroui-host.mjs";
const COMPILER_TIMEOUT_MS = 30_000;
const APP_EVENT_TIMEOUT_MS = 10_000;

function rejectAll(map, reason) {
  for (const { reject, timer } of map.values()) {
    clearTimeout(timer);
    reject(new Error(reason));
  }
  map.clear();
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

  function callCompiler(payload) {
    if (!compilerWorker) {
      const worker = new Worker(COMPILER_WORKER_URL, { type: "module" });
      worker.addEventListener("message", (event) => {
        const { id, ok, error, ...rest } = event.data ?? {};
        const slot = compilerPending.get(id);
        if (!slot) return;
        clearTimeout(slot.timer);
        compilerPending.delete(id);
        if (ok) slot.resolve(rest);
        else slot.reject(new Error(error || "Browser compiler worker failed."));
      });
      worker.addEventListener("error", (event) => {
        resetCompiler(event.message || "Browser compiler worker crashed.");
      });
      compilerWorker = worker;
    }
    const id = nextCompilerId++;
    const { promise, resolve, reject } = Promise.withResolvers();
    const timer = setTimeout(() => {
      compilerPending.delete(id);
      resetCompiler(`Timed out after ${COMPILER_TIMEOUT_MS / 1000}s; worker restarted.`);
      reject(new Error(`Execution timed out after ${COMPILER_TIMEOUT_MS / 1000}s.`));
    }, COMPILER_TIMEOUT_MS);
    compilerPending.set(id, { resolve, reject, timer });
    compilerWorker.postMessage({ id, ...payload });
    return promise;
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
    const id = nextAppId++;
    const { promise, resolve, reject } = Promise.withResolvers();
    const timer = setTimeout(() => {
      appPending.delete(id);
      stopGuest(`Guest app timed out after ${timeoutMs / 1000}s.`);
      reject(new Error(`Guest app timed out after ${timeoutMs / 1000}s.`));
    }, timeoutMs);
    appPending.set(id, { resolve, reject, timer });
    appWorker.postMessage({ id, ...payload }, transfer);
    return promise;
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

  async function mountFerroUi(result, { hostId, onStdout }) {
    stopGuest("Switching to FerroUI C ABI host.");
    const host = await loadHost();
    const mount = host && (host.mountFerroUi ?? host.default);
    if (typeof mount !== "function") {
      throw new Error("FerroUI host module does not export mountFerroUi(wasm, options).");
    }
    const handle = await mount(result.wasm, { hostId, write: onStdout });
    trackCleanup(handle);
  }

  return { callCompiler, stopGuest, runWebApp, mountFerroUi };
}
