// Bounded guest app runner Web Worker for Osprey browser apps [WASM-WEB-ABI].
// Shares `runModule(..., host)` from /wasm/wasi-shim.mjs to instantiate a
// compiled guest Wasm module with `osprey_web` (`render`, `command`), stream
// messages to the main-thread FerroUI host, and dispatch UI events via
// `osp_alloc` / `osprey_web_dispatch` / `osp_release`.
import { runModule } from "/wasm/wasi-shim.mjs";

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8");

let guestExports = null;

function readCString(memory, ptr) {
  if (!ptr) return "";
  // Refresh the view every call because `memory.grow` detaches old buffers.
  const bytes = new Uint8Array(memory.buffer);
  let end = ptr;
  while (end < bytes.length && bytes[end] !== 0) end += 1;
  return decoder.decode(bytes.subarray(ptr, end));
}

async function startGuest(wasmBytes) {
  let memory = null;
  const host = {
    imports: {
      osprey_web: {
        render: (ptr) => {
          self.postMessage({ type: "render", message: readCString(memory, ptr) });
        },
        command: (ptr) => {
          self.postMessage({ type: "command", message: readCString(memory, ptr) });
        },
      },
    },
    attach: (exports) => {
      guestExports = exports;
      memory = exports.memory;
    },
  };
  await runModule(
    wasmBytes,
    (text) => self.postMessage({ type: "stdout", text }),
    "",
    undefined,
    host,
  );
  return {
    hasDispatcher: typeof guestExports?.osprey_web_dispatch === "function",
  };
}

function dispatchEvent(message) {
  if (!guestExports || typeof guestExports.osprey_web_dispatch !== "function") {
    throw new Error("Compiled module does not export osprey_web_dispatch.");
  }
  if (typeof guestExports.osp_alloc !== "function" || typeof guestExports.osp_release !== "function") {
    throw new Error("Compiled module does not export osp_alloc / osp_release.");
  }
  const encoded = encoder.encode(String(message));
  const ptr = guestExports.osp_alloc(BigInt(encoded.length + 1));
  if (ptr === 0) {
    throw new Error("Guest osp_alloc returned null for dispatch message.");
  }
  try {
    // Re-read memory.buffer after osp_alloc in case the heap grew.
    const view = new Uint8Array(guestExports.memory.buffer);
    view.set(encoded, ptr);
    view[ptr + encoded.length] = 0;
    return Number(guestExports.osprey_web_dispatch(ptr));
  } finally {
    guestExports.osp_release(ptr);
  }
}

self.addEventListener("message", async (event) => {
  const { id, type, wasm, message } = event.data ?? {};
  try {
    if (type === "start") {
      const info = await startGuest(wasm);
      self.postMessage({ id, type: "started", ok: true, ...info });
      return;
    }
    if (type === "dispatch") {
      const status = dispatchEvent(message);
      self.postMessage({ id, type: "dispatched", ok: true, status });
      return;
    }
    throw new Error(`Unknown guest app worker command: ${String(type)}`);
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error);
    self.postMessage({ id, type: "error", ok: false, error: detail });
  }
});
