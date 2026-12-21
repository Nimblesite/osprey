// Web Worker that hosts the Osprey WebAssembly compiler and bounded WASI guest runs
// off the main thread [WASM-BROWSER-COMPILER]. Only compile-stage host stack overflows
// are tagged `compileStackOverflow` so the page can retry compilation on the main thread
// while keeping all untrusted WASI guest execution inside this Worker.
import { compileOnly, preloadCompiler, runCompiledWasi } from "/js/wasm-compiler-core.mjs";

const STACK_OVERFLOW = /call stack size|too much recursion/i;

function isStackOverflow(error) {
  return error instanceof RangeError || (error instanceof Error && STACK_OVERFLOW.test(error.message));
}

async function compileStep(message) {
  try {
    return await compileOnly(message);
  } catch (error) {
    if (isStackOverflow(error)) {
      const wrapped = new Error(error instanceof Error ? error.message : String(error));
      wrapped.compileStackOverflow = true;
      throw wrapped;
    }
    throw error;
  }
}

async function handleMessage(message) {
  const { type } = message;
  if (type === "preload") {
    return { payload: await preloadCompiler(), transfer: [] };
  }
  if (type === "run-wasm") {
    const result = await runCompiledWasi(message.wasm);
    return { payload: result, transfer: [result.wasm.buffer] };
  }
  if (type !== "compile" && type !== "run") {
    throw new Error(`Unknown browser-compiler worker command: ${String(type)}`);
  }

  const compiled = await compileStep(message);
  if (type === "compile" || compiled.mode !== "wasi") {
    return { payload: compiled, transfer: [compiled.wasm.buffer] };
  }

  // Guest WASI runs outside compileStep so a guest recursion overflow never triggers a main-thread retry.
  const run = await runCompiledWasi(compiled.wasm);
  return {
    payload: { ...compiled, output: run.output, runMs: run.runMs },
    transfer: [compiled.wasm.buffer],
  };
}

self.addEventListener("message", async (event) => {
  const { id } = event.data ?? {};
  try {
    const { payload, transfer } = await handleMessage(event.data);
    self.postMessage({ id, ok: true, ...payload }, transfer);
  } catch (error) {
    const detail = error instanceof Error ? error.message : String(error);
    const compileStackOverflow = Boolean(error && typeof error === "object" && error.compileStackOverflow);
    self.postMessage({ id, ok: false, error: detail, compileStackOverflow });
  }
});
