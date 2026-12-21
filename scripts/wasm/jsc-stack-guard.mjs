// [WASM-BROWSER-COMPILER] Guard osprey-browser.wasm against iOS Safari/Chrome
// 512 KB Web Worker stack overflows by compiling real projects under Apple's
// JavaScriptCore (`jsc`) capped at 256 KB native stack when available (macOS).
import { execFileSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

const APPLE_JSC = '/System/Library/Frameworks/JavaScriptCore.framework/Versions/A/Helpers/jsc';
const MAX_STACK_BYTES = 262_144;

const JSC_RUNNER = `
const [compilerPath, reqPath] = arguments;
const mod = new WebAssembly.Module(new Uint8Array(read(compilerPath, 'binary')));
const req = new Uint8Array(read(reqPath, 'binary'));
let mem, consumed = 0, chunks = [], err = '';
const dv = () => new DataView(mem.buffer), u8 = () => new Uint8Array(mem.buffer);
const wasi = new Proxy({
  fd_read(fd, iovs, n, out) {
    if (fd !== 0) return 8;
    const start = consumed;
    for (let i = 0; i < n && consumed < req.length; i++) {
      const p = dv().getUint32(iovs + i * 8, true), l = dv().getUint32(iovs + i * 8 + 4, true);
      const chunk = req.subarray(consumed, consumed + l);
      u8().set(chunk, p);
      consumed += chunk.length;
    }
    dv().setUint32(out, consumed - start, true);
    return 0;
  },
  fd_write(fd, iovs, n, out) {
    let w = 0;
    for (let i = 0; i < n; i++) {
      const p = dv().getUint32(iovs + i * 8, true), l = dv().getUint32(iovs + i * 8 + 4, true);
      if (fd === 1) chunks.push(u8().slice(p, p + l));
      else for (let j = 0; j < l; j++) err += String.fromCharCode(u8()[p + j]);
      w += l;
    }
    dv().setUint32(out, w, true);
    return 0;
  },
  environ_sizes_get(c, b) { dv().setUint32(c, 0, true); dv().setUint32(b, 0, true); return 0; },
  args_sizes_get(c, b) { dv().setUint32(c, 0, true); dv().setUint32(b, 0, true); return 0; },
  environ_get: () => 0, args_get: () => 0, fd_close: () => 0, fd_seek: () => 0,
  fd_fdstat_get: () => 0, fd_fdstat_set_flags: () => 0, fd_prestat_get: () => 8,
  clock_time_get(_a, _b, p) { dv().setBigUint64(p, 0n, true); return 0; },
  random_get(p, l) { const b = u8().subarray(p, p + l); for (let i = 0; i < l; i++) b[i] = i & 255; return 0; },
  proc_exit(c) { if (c !== 0) throw new Error('compiler exited ' + c + ': ' + err.slice(0, 200)); },
}, { get: (t, k) => t[k] || (() => 52) });
const inst = new WebAssembly.Instance(mod, { wasi_snapshot_preview1: wasi });
mem = inst.exports.memory;
inst.exports._start();
const size = chunks.reduce((a, c) => a + c.length, 0);
const out = new Uint8Array(size);
let off = 0;
for (const c of chunks) { out.set(c, off); off += c.length; }
new WebAssembly.Module(out);
print('JSC_STACK_OK ' + size);
`;

function frameRequest(runtime, filename, source) {
  const text = new TextEncoder().encode(`${filename}\n${source}`);
  const buf = new Uint8Array(4 + runtime.length + text.length);
  new DataView(buf.buffer).setUint32(0, runtime.length, true);
  buf.set(runtime, 4);
  buf.set(text, 4 + runtime.length);
  return buf;
}

export function assertAppleJscStack(compilerPath, runtimeBytes, label, filename, source) {
  if (!existsSync(APPLE_JSC)) return;
  const dir = mkdtempSync(join(tmpdir(), 'osprey-jsc-stack-'));
  try {
    const runner = join(dir, 'run.js');
    const request = join(dir, 'request.bin');
    writeFileSync(runner, JSC_RUNNER);
    writeFileSync(request, frameRequest(runtimeBytes, filename, source));
    const stdout = execFileSync(
      APPLE_JSC,
      [`--maxPerThreadStackUsage=${MAX_STACK_BYTES}`, runner, '--', compilerPath, request],
      { encoding: 'utf8' },
    );
    if (!stdout.includes('JSC_STACK_OK')) {
      throw new Error(`${label} failed Apple JSC ${MAX_STACK_BYTES}B stack guard: ${stdout}`);
    }
    console.log(`Apple JSC 256 KB stack guard passed for ${label} (${stdout.trim()}).`);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}
