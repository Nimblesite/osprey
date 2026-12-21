// [FERROUI-WASM] Runs a compiled Osprey program that uses @osprey/ferroui in the page: the program's
// module and FerroUI's C library (built for the browser) each keep their own memory, and every
// `ferroui` import of the program is a call of FerroUI's C ABI marshalled between the two:
// numbers pass through, strings and buffers are copied, and callbacks become FerroUI function
// pointers that call back into the program. `build/ferroui-abi.json` (scripts/wasm/ferroui-abi.mjs)
// names each parameter's kind. FerroUI's `ferro_app_run` owns no loop in a page, so the host stands
// in for it: hosted mode, a browser view in the page's element, then the program's start callback,
// with root 0 (windows) drawn into that view.
import { makeWasi } from "./wasi-shim.mjs";

const FERRO_VIEW_BROWSER = 6n;
const FERRO_OK = 0;
const SIGNATURE_CHARS = { i64: "j", i32: "i", f64: "d", ptr: "p", str: "p", void: "v" };

/** NUL-terminated bytes at `at` in `heap`. */
function cString(heap, at) {
  let end = at;
  while (heap[end] !== 0) end += 1;
  return heap.subarray(at, end);
}

/** The guest side: its memory, its table and its allocator. */
function guestSide(exports) {
  const alloc = exports.osp_alloc ?? exports.malloc;
  if (alloc === undefined) throw new Error("the program exports no allocator (osp_alloc or malloc) for FerroUI's strings");
  const table = exports.__indirect_function_table;
  return {
    heap: () => new Uint8Array(exports.memory.buffer),
    /** Copies `bytes` and a NUL into the program's memory. */
    copy(bytes) {
      const at = Number(alloc(BigInt(bytes.length + 1)));
      const heap = new Uint8Array(exports.memory.buffer);
      heap.set(bytes, at);
      heap[at + bytes.length] = 0;
      return at;
    },
    callback(index) {
      if (table === undefined) throw new Error("the program exports no function table, so FerroUI cannot call it back");
      return table.get(index);
    },
  };
}

const VALUE_TYPES = { i: 0x7f, p: 0x7f, j: 0x7e, f: 0x7d, d: 0x7c };

/** A wasm function that calls `fn`, typed by `sig` (result first, then parameters, as Emscripten writes it). */
function wasmFunction(fn, sig) {
  const [result, ...params] = sig;
  const results = result === "v" ? [] : [VALUE_TYPES[result]];
  const type = [0x60, params.length, ...params.map((p) => VALUE_TYPES[p]), results.length, ...results];
  const section = (id, body) => [id, body.length, ...body];
  const bytes = Uint8Array.of(
    0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
    ...section(0x01, [0x01, ...type]),
    ...section(0x02, [0x01, 0x01, 0x65, 0x01, 0x66, 0x00, 0x00]),
    ...section(0x07, [0x01, 0x01, 0x66, 0x00, 0x00]),
  );
  return new WebAssembly.Instance(new WebAssembly.Module(bytes), { e: { f: fn } }).exports.f;
}

/** FerroUI's side from its module (`capi_ferro_*`, src/toolchain/ferroui-browser) and instance (its function table). */
export function fromEmscripten(module, instance) {
  const table = Object.values(instance.exports).find((value) => value instanceof WebAssembly.Table);
  return {
    fn: (name) => module[`capi_${name}`],
    heap: () => module.HEAPU8,
    malloc: (size) => module.osprey_ferroui_alloc(size),
    free: (at, size) => module.osprey_ferroui_free(at, size),
    face: () => module.osprey_ferroui_face(),
    fonts: () => module.osprey_ferroui_fonts(),
    addFunction(fn, sig) {
      const at = table.grow(1);
      table.set(at, wasmFunction(fn, sig));
      return at;
    },
  };
}

/** Loads FerroUI's browser library (`make ferroui-browser`) from `base`, its canvas in `element`. */
export async function loadFerroUi(base, element) {
  const loader = await import(new URL("ferroui-loader.js", base).href);
  const loaded = await loader.loadModule({ script: new URL("ferroui-osprey-browser.js", base).href, element });
  if (loaded === null) throw new Error("The page must reload before FerroUI can start");
  let instance = null;
  const module = await loaded.createRuntime({
    instantiateWasm(imports, receive) {
      WebAssembly.instantiateStreaming(fetch(new URL("ferroui_osprey_browser.wasm", base)), imports)
        .then((made) => { instance = made.instance; receive(made.instance, made.module); });
      return {};
    },
  });
  return fromEmscripten(module, instance);
}

/** Copies `bytes` and a NUL into FerroUI's memory; `owned` collects what to free. */
function bytesToFerro(ferro, bytes, owned) {
  const copy = ferro.malloc(bytes.length + 1);
  const heap = ferro.heap();
  heap.set(bytes, copy);
  heap[copy + bytes.length] = 0;
  owned.push([copy, bytes.length + 1]);
  return copy;
}

/** The byte count of a buffer parameter: the parameter after it names its length or its UTF-16 units. */
function bufferBytes(params, index, args) {
  const next = params[index + 1];
  if (next === undefined || next.kind !== "i64") return null;
  if (next.name === "length") return Number(args[index + 1]);
  if (next.name === "units") return Number(args[index + 1]) * 2;
  return null;
}

/** Copies a program buffer into FerroUI's memory, and back once the call returns. */
function bufferToFerro(ferro, guest, at, length, owned, after) {
  const copy = ferro.malloc(length);
  ferro.heap().set(guest.heap().subarray(at, at + length), copy);
  owned.push([copy, length]);
  after.push(() => guest.heap().set(ferro.heap().subarray(copy, copy + length), at));
  return copy;
}

/** A FerroUI function pointer that calls the program's callback at table `index`. */
function callbackFor(ferro, guest, kind, index, cache) {
  const key = `${index}:${JSON.stringify(kind)}`;
  if (!cache.has(key)) {
    const target = guest.callback(Number(index));
    const call = (...args) => {
      const passed = args.map((arg, at) => (kind.fn[at] === "str" ? guest.copy(cString(ferro.heap(), arg)) : arg));
      return target(...passed);
    };
    const sig = SIGNATURE_CHARS[kind.ret] + kind.fn.map((param) => SIGNATURE_CHARS[param]).join("");
    cache.set(key, ferro.addFunction(call, sig));
  }
  return cache.get(key);
}

/** The program's import `name`, marshalled to FerroUI's C function of the same name. */
function marshalled(ferro, guest, name, signature, cache) {
  const target = ferro.fn(name);
  if (target === undefined) throw new Error(`FerroUI's browser library does not export ${name}`);
  return (...args) => {
    const owned = [];
    const after = [];
    try {
      const passed = signature.params.map((param, index) => {
        const arg = args[index];
        if (param.kind === "str") return bytesToFerro(ferro, cString(guest.heap(), arg), owned);
        if (typeof param.kind === "object") return callbackFor(ferro, guest, param.kind, arg, cache);
        if (param.kind !== "ptr" || arg === 0) return arg;
        const length = bufferBytes(signature.params, index, args);
        return length === null || length < 0 ? arg : bufferToFerro(ferro, guest, arg, length, owned, after);
      });
      const result = target(...passed);
      for (const copyBack of after) copyBack();
      return signature.ret === "str" ? (result === 0 ? 0 : guest.copy(cString(ferro.heap(), result))) : result;
    } finally {
      for (const [at, size] of owned) ferro.free(at, size);
    }
  };
}

/** `ferro_app_run` in a page: hosted mode, a view in `hostId`, then the program's start. */
function hostedRun(ferro, guest, hostId, state) {
  return (_options, onStart, token) => {
    ferro.face();
    const status = ferro.fn("ferro_app_init_hosted")(0n);
    if (status !== FERRO_OK) return status;
    const owned = [];
    const element = bytesToFerro(ferro, new TextEncoder().encode(hostId), owned);
    state.view = ferro.fn("ferro_view_create")(element, FERRO_VIEW_BROWSER);
    for (const [at, size] of owned) ferro.free(at, size);
    if (state.view <= 0n) return Number(state.view);
    ferro.fonts();
    guest.callback(Number(onStart))(token);
    return FERRO_OK;
  };
}

/** Root 0 (windows) is the page's view: the program's frames are drawn in the element. */
function intoView(imports, state) {
  for (const name of ["ferro_frame_commit", "ferro_frame_commit_bytes", "ferro_frame_find", "ferro_frame_reuse"]) {
    const call = imports[name];
    if (call !== undefined) imports[name] = (root, ...rest) => call(root === 0n && state.view ? state.view : root, ...rest);
  }
}

/**
 * Instantiates `wasm` (a compiled Osprey program) against FerroUI (`ferro`, by default `loadFerroUi` from
 * build/ferroui/) and runs it with its view in the element `hostId`. Returns a disposer.
 */
export async function mountFerroUi(wasm, { hostId, write = console.log, ferro, abi }) {
  const base = new URL("./build/", import.meta.url);
  ferro ??= await loadFerroUi(new URL("ferroui/", base), document.getElementById(hostId));
  abi ??= await (await fetch(new URL("ferroui-abi.json", base))).json();
  const program = await WebAssembly.compile(wasm);
  const wasi = makeWasi(write);
  const state = { view: 0n, guest: null };
  const cache = new Map();
  const ferroImports = {};
  const guestProxy = {
    heap: () => state.guest.heap(),
    copy: (bytes) => state.guest.copy(bytes),
    callback: (index) => state.guest.callback(index),
  };
  for (const entry of WebAssembly.Module.imports(program).filter((i) => i.module === "ferroui")) {
    const signature = abi[entry.name];
    if (signature === undefined) throw new Error(`${entry.name} is not in @osprey/ferroui's ABI`);
    ferroImports[entry.name] = marshalled(ferro, guestProxy, entry.name, signature, cache);
  }
  ferroImports.ferro_app_run = hostedRun(ferro, guestProxy, hostId, state);
  intoView(ferroImports, state);
  const instance = await WebAssembly.instantiate(program, { wasi_snapshot_preview1: wasi.imports, ferroui: ferroImports });
  wasi.setMemory(instance.exports.memory);
  state.guest = guestSide(instance.exports);
  instance.exports._start();
  wasi.flush();
  return () => {
    if (state.view) ferro.fn("ferro_view_close")(state.view);
  };
}
