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

/** The bytes `[at, at + length)` of `heap`; a range outside it is a defect, refused by name. */
function inside(heap, at, length) {
  if (!Number.isInteger(at) || at <= 0 || length < 0 || at + length > heap.length) {
    throw new RangeError(`${length} bytes at ${at} are outside a memory of ${heap.length} bytes`);
  }
  return heap.subarray(at, at + length);
}

/** The NUL-terminated bytes at `at` in `heap`; a string that runs off the end is refused. */
function cString(heap, at) {
  inside(heap, at, 0);
  const end = heap.indexOf(0, at);
  if (end < 0) throw new RangeError(`the string at ${at} has no NUL before the end of its memory`);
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
      const dest = inside(new Uint8Array(exports.memory.buffer), at, bytes.length + 1);
      dest.set(bytes);
      dest[bytes.length] = 0;
      return at;
    },
    callback(index) {
      if (table === undefined) throw new Error("the program exports no function table, so FerroUI cannot call it back");
      return table.get(index);
    },
    /** Lets the program answer what its callbacks recorded: `osprey_web_dispatch("")` [WASM-WEB-ABI]. */
    answer() {
      if (exports.osprey_web_dispatch === undefined) return 0;
      const at = this.copy(new Uint8Array(0));
      try {
        return Number(exports.osprey_web_dispatch(at));
      } finally {
        exports.osp_release(at);
      }
    },
  };
}

/**
 * A C callback must terminate, so an Osprey program's FerroUI callbacks only record what happened; the
 * program draws when the page calls its dispatcher, once, after the callbacks of one turn have returned.
 */
function answering(guest, write) {
  let waiting = false;
  return () => {
    if (waiting) return;
    waiting = true;
    queueMicrotask(() => {
      waiting = false;
      const status = guest.answer();
      if (status !== 0) write(`the program answered FerroUI's events with status ${status}`);
    });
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

/** FerroUI's side from its module: `capi_ferro_*` and its function table (src/toolchain/ferroui-browser). */
export function fromEmscripten(module) {
  const table = module.osprey_ferroui_table();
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

/** FerroUI's library is missing, or its download was cut short. A new page may try again. */
export class FerroUiNotLoaded extends Error {
  name = "FerroUiNotLoaded";
}

/** Loads FerroUI's browser library (`make ferroui-browser`) from `base`, its canvas in `element`. */
export async function loadFerroUi(base, element) {
  return startFerroUi(base, element).catch((error) => {
    throw new FerroUiNotLoaded(`FerroUI did not load from ${base.href}: ${error.message}`);
  });
}

async function startFerroUi(base, element) {
  const loader = await import(new URL("ferroui-loader.js", base).href);
  const loaded = await loader.loadModule({ script: new URL("ferroui-osprey-browser.js", base).href, element });
  if (loaded === null) throw new Error("The page must reload before FerroUI can start");
  const runtime = await loaded.createRuntime({});
  // FerroUI's page scripts reach the module (its GL object, its memory) through what is attached here.
  const { FerroExports } = await import(new URL("ferroui.js", base).href);
  FerroExports.attach(runtime);
  return fromEmscripten(runtime);
}

/** Copies `bytes` and a NUL into FerroUI's memory; `owned` collects what to free. */
function bytesToFerro(ferro, bytes, owned) {
  const copy = ferro.malloc(bytes.length + 1);
  const dest = inside(ferro.heap(), copy, bytes.length + 1);
  dest.set(bytes);
  dest[bytes.length] = 0;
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
  const src = inside(guest.heap(), at, length);
  const copy = ferro.malloc(length);
  inside(ferro.heap(), copy, length).set(src);
  owned.push([copy, length]);
  after.push(() => inside(guest.heap(), at, length).set(inside(ferro.heap(), copy, length)));
  return copy;
}

/** A FerroUI function pointer that calls the program's callback at table `index`. */
function callbackFor(ferro, guest, kind, index, cache) {
  const key = `${index}:${JSON.stringify(kind)}`;
  if (!cache.has(key)) {
    const target = guest.callback(Number(index));
    const call = (...args) => {
      const passed = args.map((arg, at) => (kind.fn[at] === "str" ? guest.copy(cString(ferro.heap(), arg)) : arg));
      guest.answerLater();
      return target(...passed);
    };
    const sig = SIGNATURE_CHARS[kind.ret] + kind.fn.map((param) => SIGNATURE_CHARS[param]).join("");
    cache.set(key, ferro.addFunction(call, sig));
  }
  return cache.get(key);
}

// Pointers the page carries between the two memories safely. FerroUI hands opaque user data back
// without reading it; any other pointer without a length is an out-parameter or a structure whose
// size only ferroui.h knows, and FerroUI would read or write the program's address in its own memory.
const OPAQUE_POINTERS = new Set(["userData", "data"]);
const OPAQUE_RESULTS = new Set(["ferro_object_data", "ferro_wrapper_get"]);

/** Refuses a call the page cannot carry between the memories, naming the function and why. */
function refused(name, why) {
  throw new Error(`FerroUI's ${name} ${why}, which a page cannot pass between the program's memory and FerroUI's yet`);
}

/** How each parameter crosses: copied, called back, or passed as it is. */
function plan(name, signature) {
  return signature.params.map((param, index) => {
    if (param.kind === "str") return "string";
    if (typeof param.kind === "object") return "callback";
    if (param.kind !== "ptr") return "value";
    if (bufferBytes(signature.params, index, signature.params.map(() => 0n)) !== null) {
      return name.includes("borrowed") ? "kept" : "buffer";
    }
    return OPAQUE_POINTERS.has(param.name) ? "value" : "pointer";
  });
}

/** One argument of `name`, as FerroUI receives it. */
function crossing(ferro, guest, name, signature, args, index, call) {
  const arg = args[index];
  const param = signature.params[index];
  switch (call.ways[index]) {
    case "string": return bytesToFerro(ferro, cString(guest.heap(), arg), call.owned);
    case "callback": return callbackFor(ferro, guest, param.kind, arg, call.cache);
    case "buffer": {
      const length = bufferBytes(signature.params, index, args);
      return arg === 0 || length < 0 ? arg : bufferToFerro(ferro, guest, arg, length, call.owned, call.after);
    }
    case "kept": return arg === 0 ? arg : refused(name, `keeps the buffer \`${param.name}\` after the call`);
    case "pointer": return arg === 0 ? arg : refused(name, `reads or writes through \`${param.name}\``);
    default: return arg;
  }
}

/** The program's import `name`, marshalled to FerroUI's C function of the same name. */
function marshalled(ferro, guest, name, signature, cache) {
  const target = ferro.fn(name);
  if (target === undefined) throw new Error(`FerroUI's browser library does not export ${name}`);
  const ways = plan(name, signature);
  return (...args) => {
    const call = { ways, cache, owned: [], after: [] };
    try {
      const passed = signature.params.map((_, index) => crossing(ferro, guest, name, signature, args, index, call));
      const result = target(...passed);
      for (const copyBack of call.after) copyBack();
      if (signature.ret === "str") return result === 0 ? 0 : guest.copy(cString(ferro.heap(), result));
      if (signature.ret === "ptr" && result !== 0 && !OPAQUE_RESULTS.has(name)) refused(name, "returns a pointer into its memory");
      return result;
    } finally {
      for (const [at, size] of call.owned) ferro.free(at, size);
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

const ATTRIBUTE_CALLS = ["ferro_frame_str", "ferro_frame_i64", "ferro_frame_f64", "ferro_frame_bool", "ferro_frame_bind", "ferro_frame_on", "ferro_frame_memo"];

/**
 * Root 0 (windows) is the page's view: a page has no windows, so a frame's top-level Window is unwrapped
 * and its children become the view's content (ferroui.h: the elements at the top of a frame under a view
 * are its content). The window's own attributes and events have nowhere to go and are dropped.
 */
function intoView(imports, state, windowType) {
  const frame = { depth: 0, unwrapping: false };
  const skipped = () => frame.unwrapping && frame.depth === 1;
  const wrap = (name, wrapper) => {
    const call = imports[name];
    if (call !== undefined) imports[name] = wrapper(call);
  };
  for (const name of ["ferro_frame_commit", "ferro_frame_commit_bytes", "ferro_frame_find", "ferro_frame_reuse"]) {
    wrap(name, (call) => (root, ...rest) => call(root === 0n && state.view ? state.view : root, ...rest));
  }
  wrap("ferro_frame_begin", (call) => () => {
    Object.assign(frame, { depth: 0, unwrapping: false });
    return call();
  });
  wrap("ferro_frame_open", (call) => (typeId, key) => {
    frame.depth += 1;
    if (frame.depth === 1 && typeId === windowType) {
      frame.unwrapping = true;
      return FERRO_OK;
    }
    return call(typeId, key);
  });
  wrap("ferro_frame_close", (call) => () => {
    const window = skipped();
    frame.depth -= 1;
    if (!window) return call();
    frame.unwrapping = false;
    return FERRO_OK;
  });
  for (const name of ATTRIBUTE_CALLS) wrap(name, (call) => (...args) => (skipped() ? FERRO_OK : call(...args)));
}

/**
 * Instantiates `wasm` (a compiled Osprey program) against FerroUI (`ferro`, by default `loadFerroUi` from
 * build/ferroui/) and runs it with its view in the element `hostId`. Returns whether the program opened a view.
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
    answerLater: answering({ answer: () => state.guest.answer() }, write),
  };
  for (const entry of WebAssembly.Module.imports(program).filter((i) => i.module === "ferroui")) {
    const signature = abi[entry.name];
    if (signature === undefined) throw new Error(`${entry.name} is not in @osprey/ferroui's ABI`);
    ferroImports[entry.name] = marshalled(ferro, guestProxy, entry.name, signature, cache);
  }
  ferroImports.ferro_app_run = hostedRun(ferro, guestProxy, hostId, state);
  intoView(ferroImports, state, ferro.fn("ferro_type_window")());
  const instance = await WebAssembly.instantiate(program, { wasi_snapshot_preview1: wasi.imports, ferroui: ferroImports });
  wasi.setMemory(instance.exports.memory);
  state.guest = guestSide(instance.exports);
  instance.exports._start();
  wasi.flush();
  return state.view > 0n;
}
