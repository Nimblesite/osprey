// Shared WASI preview1 shim for Osprey-compiled command modules. [WASM-TARGET]
//
// Single source of truth used by BOTH the browser loader (src/osprey/examples/wasm/
// index.html, via `<script type="module">`) and the headless smoke test
// (scripts/wasm/wasm-browser-smoke.mjs, under Node) — so the exact code that runs in
// the browser is the code CI exercises. It implements only the preview1 calls a
// print-only command module touches; any other import degrades to ENOSYS rather
// than trapping. Output is gathered by `fd_write` and handed to a caller-supplied
// `write(text)` sink (the page + console in a browser, stdout under Node), which
// keeps the shim DOM-agnostic and therefore testable without a browser.

const ESUCCESS = 0;
const EBADF = 8;
const ENOSYS = 52;

class WasiExit extends Error {
  constructor(code) {
    super(`Program exited with status ${code}.`);
    this.code = code;
  }
}

/// Build a WASI shim that routes stdout/stderr `fd_write` to `write`.
export function makeWasi(write, stdin = "", writeStdoutBytes) {
  const input = typeof stdin === "string" ? new TextEncoder().encode(stdin) : stdin;
  const decoder = new TextDecoder();
  let consumed = 0;
  let memory = null;
  let pending = "";
  const view = () => new DataView(memory.buffer);
  const bytes = () => new Uint8Array(memory.buffer);
  const flush = () => {
    if (pending) {
      write(pending);
      pending = "";
    }
  };
  // fd_write(fd, iovs, iovs_len, nwritten) — gather the iovecs, decode UTF-8,
  // buffer until a newline so partial writes coalesce into clean lines.
  const fdWrite = (fd, iovs, iovsLen, nwrittenPtr) => {
    const dv = view();
    if (fd !== 1 && fd !== 2) return EBADF;
    let written = 0;
    for (let i = 0; i < iovsLen; i++) {
      const ptr = dv.getUint32(iovs + i * 8, true);
      const len = dv.getUint32(iovs + i * 8 + 4, true);
      const chunk = bytes().subarray(ptr, ptr + len);
      if (fd === 1 && writeStdoutBytes) writeStdoutBytes(chunk.slice());
      else pending += decoder.decode(chunk, { stream: true });
      written += len;
    }
    dv.setUint32(nwrittenPtr, written, true);
    if (pending.includes("\n")) flush();
    return ESUCCESS;
  };
  const zeroPair = (countPtr, sizePtr) => {
    const dv = view();
    dv.setUint32(countPtr, 0, true);
    dv.setUint32(sizePtr, 0, true);
    return ESUCCESS;
  };
  const base = {
    fd_read: (fd, iovs, count, out) => {
      if (fd !== 0) return EBADF;
      const dv = view();
      const start = consumed;
      for (let i = 0; i < count && consumed < input.length; i++) {
        const ptr = dv.getUint32(iovs + i * 8, true);
        const length = dv.getUint32(iovs + i * 8 + 4, true);
        const chunk = input.subarray(consumed, consumed + length);
        bytes().set(chunk, ptr);
        consumed += chunk.length;
      }
      dv.setUint32(out, consumed - start, true);
      return ESUCCESS;
    },
    fd_write: fdWrite,
    proc_exit: (code) => { throw new WasiExit(code); },
    fd_prestat_get: () => EBADF,
    fd_close: () => ESUCCESS,
    fd_seek: () => ESUCCESS,
    fd_fdstat_get: () => ESUCCESS,
    fd_fdstat_set_flags: () => ESUCCESS,
    environ_sizes_get: zeroPair,
    environ_get: () => ESUCCESS,
    args_sizes_get: zeroPair,
    args_get: () => ESUCCESS,
    clock_time_get: (_id, _prec, outPtr) => {
      view().setBigUint64(outPtr, 0n, true);
      return ESUCCESS;
    },
    random_get: (ptr, len) => {
      globalThis.crypto.getRandomValues(bytes().subarray(ptr, ptr + len));
      return ESUCCESS;
    },
    poll_oneoff: () => ENOSYS,
  };
  return {
    setMemory: (m) => {
      memory = m;
    },
    flush: () => { pending += decoder.decode(); flush(); },
    // Unknown preview1 calls return ENOSYS instead of trapping the whole run.
    imports: new Proxy(base, { get: (t, k) => t[k] ?? (() => ENOSYS) }),
  };
}

/// Instantiate `wasmOrModule` (raw bytes or a pre-compiled `WebAssembly.Module`) as a WASI
/// command module under the shim, run `_start`, and return the raw wasm exports.
/// `write` receives decoded stdout/stderr text.
export async function runModule(wasmOrModule, write, stdin = "", writeStdoutBytes, host) {
  const wasi = makeWasi(write, stdin, writeStdoutBytes);
  const result = await WebAssembly.instantiate(wasmOrModule, {
    ...host?.imports,
    wasi_snapshot_preview1: wasi.imports,
  });
  const instance = wasmOrModule instanceof WebAssembly.Module ? result : result.instance;
  wasi.setMemory(instance.exports.memory);
  host?.attach(instance.exports);
  try {
    instance.exports._start();
  } catch (error) {
    if (!(error instanceof WasiExit) || error.code !== 0) throw error;
  } finally {
    wasi.flush();
  }
  return instance.exports;
}
