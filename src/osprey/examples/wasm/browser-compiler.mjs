// The browser worker and its headless acceptance test use this same host.
import { runModule } from './wasi-shim.mjs';

function requestBytes(runtime, filename, source) {
  const text = new TextEncoder().encode(filename + '\n' + source);
  const request = new Uint8Array(4 + runtime.length + text.length);
  new DataView(request.buffer).setUint32(0, runtime.length, true);
  request.set(runtime, 4);
  request.set(text, 4 + runtime.length);
  return request;
}

export async function compileSource(compiler, runtime, filename, source) {
  const chunks = [];
  let size = 0;
  let diagnostics = '';
  try {
    await runModule(compiler, text => { diagnostics += text; }, requestBytes(runtime, filename, source), chunk => {
      chunks.push(chunk);
      size += chunk.length;
    });
  } catch (error) {
    // A host stack limit is not a compiler diagnostic; let the caller retry with a larger stack.
    if (error instanceof RangeError) throw error;
    throw new Error(diagnostics.trim() || error.message);
  }
  const module = new Uint8Array(size);
  let offset = 0;
  for (const chunk of chunks) {
    module.set(chunk, offset);
    offset += chunk.length;
  }
  return module;
}

export async function runSource(module) {
  let output = '';
  try {
    await runModule(module, text => { output += text; });
  } catch (error) {
    // What it printed before it stopped says why.
    throw new Error(`${output}${error.message}`);
  }
  return output;
}

/// Compile an Osprey project manifest plus ordered [path, source] pairs.
export function compileProject(compiler, runtime, manifest, files) {
  return compileSource(compiler, runtime, 'project.json', JSON.stringify([manifest, files]));
}
