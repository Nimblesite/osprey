// Bounded guest app runner Web Worker for Osprey browser apps [WASM-WEB-ABI].
// Shares `runModule(..., host)` from /wasm/wasi-shim.mjs, adds virtual `"m"`
// text-metric readback via OffscreenCanvas for @osprey/flutter display-list
// apps, batches `B`..`render` frames, and dispatches UI events via
// `osp_alloc` / `osprey_web_dispatch` / `osp_release`.
import { makeWasi, runModule } from "/wasm/wasi-shim.mjs";

const encoder = new TextEncoder();
const decoder = new TextDecoder("utf-8");
const WASI_EBADF = 8;

let guestExports = null;
let measureCtx = null;

function readCString(memory, ptr) {
  if (!ptr) return "";
  // Refresh the view every call because `memory.grow` detaches old buffers.
  const bytes = new Uint8Array(memory.buffer);
  let end = ptr;
  while (end < bytes.length && bytes[end] !== 0) end += 1;
  return decoder.decode(bytes.subarray(ptr, end));
}

function measureTextLine(line) {
  const parts = line.split("\t");
  const weight = Number(parts[2]) || 400;
  const size = Number(parts[3]) || 16;
  const spacing = Number(parts[4]) || 0;
  const text = parts.slice(5).join("\t");
  if (!measureCtx && typeof OffscreenCanvas !== "undefined") {
    measureCtx = new OffscreenCanvas(1, 1).getContext("2d");
  }
  if (!measureCtx) {
    const width = Math.max(0, text.length * size * 0.56 + spacing * text.length);
    return `${Math.round(width * 1000)}\t${Math.round(size * 880)}\t${Math.round(size * 240)}`;
  }
  measureCtx.font = `${weight} ${size}px system-ui, -apple-system, sans-serif`;
  const bar = measureCtx.measureText("|");
  const full = measureCtx.measureText(`${text}|`);
  const width = Math.max(0, full.width - bar.width) + spacing * [...text].length;
  const ascent = full.fontBoundingBoxAscent || size * 0.88;
  const descent = full.fontBoundingBoxDescent || size * 0.24;
  return `${Math.round(width * 1000)}\t${Math.round(ascent * 1000)}\t${Math.round(descent * 1000)}`;
}

function makeSceneWasi(getMemory, getMeasure, onStdout) {
  const base = makeWasi(onStdout);
  const files = new Map();
  let nextFd = 10;
  const overrides = {
    fd_prestat_get: (fd, buf) => {
      if (fd !== 3) return WASI_EBADF;
      const dv = new DataView(getMemory().buffer);
      dv.setUint8(buf, 0);
      dv.setUint32(buf + 4, 1, true);
      return 0;
    },
    fd_prestat_dir_name: (fd, ptr) => {
      if (fd !== 3) return WASI_EBADF;
      new Uint8Array(getMemory().buffer, ptr, 1).set(encoder.encode("."));
      return 0;
    },
    path_open: (_dir, _df, _p, _pl, _of, _rb, _ri, _ff, fdOut) => {
      const fd = nextFd++;
      files.set(fd, { data: encoder.encode(getMeasure()), pos: 0 });
      new DataView(getMemory().buffer).setUint32(fdOut, fd, true);
      return 0;
    },
    fd_read: (fd, iovs, len, nread) => {
      const f = files.get(fd);
      if (!f) return base.imports.fd_read(fd, iovs, len, nread);
      const mem = getMemory();
      const dv = new DataView(mem.buffer);
      let total = 0;
      for (let i = 0; i < len; i += 1) {
        const ptr = dv.getUint32(iovs + i * 8, true);
        const cap = dv.getUint32(iovs + i * 8 + 4, true);
        const n = Math.min(cap, f.data.length - f.pos);
        if (n > 0) {
          new Uint8Array(mem.buffer, ptr, n).set(f.data.subarray(f.pos, f.pos + n));
          f.pos += n;
          total += n;
        }
      }
      dv.setUint32(nread, total, true);
      return 0;
    },
    fd_seek: (fd, offset, whence, outPtr) => {
      const f = files.get(fd);
      if (!f) return base.imports.fd_seek(fd, offset, whence, outPtr);
      const off = Number(offset);
      f.pos = whence === 0 ? off : whence === 1 ? f.pos + off : f.data.length + off;
      new DataView(getMemory().buffer).setBigUint64(outPtr, BigInt(f.pos), true);
      return 0;
    },
    fd_fdstat_get: (fd, stat) => {
      if (fd !== 3 && !files.has(fd)) return base.imports.fd_fdstat_get(fd, stat);
      const dv = new DataView(getMemory().buffer);
      dv.setUint8(stat, fd === 3 ? 3 : 4);
      dv.setUint16(stat + 2, 0, true);
      dv.setBigUint64(stat + 8, 0xffffffffn, true);
      dv.setBigUint64(stat + 16, 0xffffffffn, true);
      return 0;
    },
    fd_close: (fd) => {
      files.delete(fd);
      return 0;
    },
  };
  return {
    setMemory: base.setMemory,
    flush: base.flush,
    imports: new Proxy(overrides, { get: (t, k) => t[k] ?? base.imports[k] }),
  };
}

async function startGuest(wasmBytes) {
  let memory = null;
  let lastMeasure = "10000\t12000\t3000";
  let inFrame = false;
  let frameOps = [];
  const onStdout = (text) => self.postMessage({ type: "stdout", text });
  const sceneWasi = makeSceneWasi(() => memory, () => lastMeasure, onStdout);
  const ospreyWeb = {
    command: (ptr) => {
      const msg = readCString(memory, ptr);
      if (msg === "B") {
        inFrame = true;
        frameOps = [];
        return;
      }
      if (msg.startsWith("M\t")) {
        lastMeasure = measureTextLine(msg);
        return;
      }
      if (inFrame) {
        frameOps.push(msg);
      } else {
        self.postMessage({ type: "command", message: msg });
      }
    },
    render: (ptr) => {
      const msg = readCString(memory, ptr);
      if (inFrame) {
        inFrame = false;
        self.postMessage({ type: "frame", ops: frameOps, scheduled: msg === "1" });
        frameOps = [];
      } else {
        self.postMessage({ type: "render", message: msg });
      }
    },
  };
  const compiled = await WebAssembly.compile(wasmBytes);
  const imports = WebAssembly.Module.imports(compiled);
  const usesSceneFs = imports.some((i) => i.module === "wasi_snapshot_preview1" && i.name === "path_open");
  if (usesSceneFs) {
    const instance = await WebAssembly.instantiate(compiled, {
      wasi_snapshot_preview1: sceneWasi.imports,
      osprey_web: ospreyWeb,
    });
    guestExports = instance.exports;
    memory = guestExports.memory;
    sceneWasi.setMemory(memory);
    try {
      guestExports._start();
    } catch (error) {
      if (!(error && typeof error === "object" && "code" in error && error.code === 0)) throw error;
    } finally {
      sceneWasi.flush();
    }
  } else {
    const host = {
      imports: { osprey_web: ospreyWeb },
      attach: (exports) => {
        guestExports = exports;
        memory = exports.memory;
      },
    };
    await runModule(compiled, onStdout, "", undefined, host);
  }
  const hasCommand = imports.some((i) => i.module === "osprey_web" && i.name === "command");
  return {
    hasDispatcher: typeof guestExports?.osprey_web_dispatch === "function",
    isSceneApp: hasCommand && typeof guestExports?.osprey_web_dispatch === "function",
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
  if (ptr === 0) throw new Error("Guest osp_alloc returned null for dispatch message.");
  try {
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
