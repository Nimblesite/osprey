// [WASM-BROWSER-COMPILER] Run the modules actually served by Pages in our checked-in host.
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { compileSource, runSource } from '../../src/osprey/examples/wasm/browser-compiler.mjs';

const [version, commit] = process.argv.slice(2);
async function download(name) {
  const url = new URL(name, 'https://www.ospreylang.dev/wasm/build/');
  const response = await fetch(url, { signal: AbortSignal.timeout(60_000) });
  if (!response.ok) throw new Error(`${url} returned ${response.status}`);
  return Buffer.from(await response.arrayBuffer());
}

const names = ['osprey-browser.wasm', 'osprey_runtime_wasm_arc.wasm'];
const [stamp, ...assets] = await Promise.all(['release.txt', ...names].map(download));
const checksums = assets.map((data, i) => createHash('sha256').update(data).digest('hex') + '  ' + names[i]);
assert.equal(stamp.toString().trim(), [`v${version} ${commit}`, ...checksums].join('\n'));

const compiler = await WebAssembly.compile(assets[0]);
for (const [filename, source] of [
  ['main.ospml', 'print (2 + 3)\n'],
  ['main.dart', 'void main() { print(2 + 3); }\n'],
]) {
  const guest = await compileSource(compiler, assets[1], filename, source);
  assert.equal((await runSource(guest)).trim(), '5', filename);
}
