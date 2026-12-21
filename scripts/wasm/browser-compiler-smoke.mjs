import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { compileSource, runSource } from '../../src/osprey/examples/wasm/browser-compiler.mjs';
import { runModule } from "../../src/osprey/examples/wasm/wasi-shim.mjs";

const build = process.argv[2];
const compiler = await WebAssembly.compile(await readFile(join(build, 'osprey-browser.wasm')));
const runtime = await readFile(join(build, 'osprey_runtime_wasm_arc.wasm'));
const examples = [
  ['main.ospml', 'answer () = 40 + 2\nprint (answer ())\n', 'print (missingBrowserFunction 3)\n'],
  ['main.dart', 'int answer() => 40 + 2;\nvoid main() { print(answer()); }\n',
    'void main() { int count = "x"; print(count); }\n'],
];
for (const [filename, source, invalid] of examples) {
  const compile = text => compileSource(compiler, runtime, filename, text);
  const wasm = await compile(source);
  assert.equal(WebAssembly.validate(wasm), true);
  assert.equal((await runSource(wasm)).trim(), '42');
  await assert.rejects(compile(invalid), error => error.message.includes(filename));
  console.log(`${filename} compiled, ran, and reported a type diagnostic in the browser host.`);
}

await assert.rejects(
  compileSource(compiler, runtime, 'main.ospml', '// osprey: types=bounded\nprint 1\n'),
  /requires an external type checker/,
);
await assert.rejects(
  compileSource(compiler, runtime, 'main.ospml', 'print (readFile "private")\n'),
  /readFile.*disabled/,
);

const renderProgram = `extern osprey_web_render (message : string) -> int ![]
osprey_web_dispatch message = osprey_web_render message
print (osprey_web_render "ready")
`;
const rendered = [];
let memory;
const host = {
  imports: { osprey_web: {
    render(pointer) {
      const bytes = new Uint8Array(memory.buffer);
      rendered.push(new TextDecoder().decode(bytes.subarray(pointer, bytes.indexOf(0, pointer))));
    },
  } },
  attach(exports) { memory = exports.memory; },
};
const webWasm = await compileSource(compiler, runtime, 'main.ospml', renderProgram);
const guest = await runModule(webWasm, () => {}, '', undefined, host);
const notice = new TextEncoder().encode('updated\0');
const pointer = guest.osp_alloc(BigInt(notice.length));
new Uint8Array(memory.buffer).set(notice, pointer);
assert.equal(guest.osprey_web_dispatch(pointer), 0n);
guest.osp_release(pointer);
assert.deepEqual(rendered, ['ready', 'updated']);
await assert.rejects(
  compileSource(compiler, runtime, 'main.ospml', 'extern osprey_web_command (message : string) -> string ![]\nprint 1\n'),
  /expected \(string\) -> int/,
);
console.log('Browser guest rendered during startup and after a host event, and rejected a bad ABI.');
