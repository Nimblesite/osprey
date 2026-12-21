import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { join } from 'node:path';
import { compileSource, runSource } from '../../src/osprey/examples/wasm/browser-compiler.mjs';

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
