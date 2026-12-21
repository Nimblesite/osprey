// Live acceptance test using the Dart Counter and the Flosprey port of Flutter.
import assert from 'node:assert/strict';
import { existsSync } from 'node:fs';
import { readFile, readdir, writeFile } from 'node:fs/promises';
import { extname, join, relative, resolve } from 'node:path';
import { compileProject } from '../../src/osprey/examples/wasm/browser-compiler.mjs';
import { runModule } from '../../src/osprey/examples/wasm/wasi-shim.mjs';
import { assertAppleJscStack } from './jsc-stack-guard.mjs';

// Keep the upstream licenses with the editable sources when the JSON is saved or shared.
async function notices(checkout, brand) {
  const paths = ['LICENSE'];
  for (const name of [brand, 'material_color_utilities']) {
    const base = 'src/osprey/packages/' + name;
    const licenses = base + '/LICENSES';
    paths.push(base + '/LICENSE', base + '/NOTICE.md');
    for (const file of (await readdir(join(checkout, licenses))).sort()) paths.push(licenses + '/' + file);
  }
  const sections = await Promise.all(paths.map(async path => path + '\n' + await readFile(join(checkout, path), 'utf8')));
  return ['https://github.com/Nimblesite/flosprey', ...sections].join('\n').replace(/^/gm, '# ');
}

async function counterProject(checkout) {
  const root = resolve(checkout, 'src/osprey');
  const brand = existsSync(join(root, 'packages/flosprey')) ? 'flosprey' : 'flutter';
  const hostProject = join(root, 'examples', brand + '_wonderous', 'wasm');
  const template = await readFile(join(hostProject, 'osprey.toml'), 'utf8');
  const paths = key => JSON.parse(template.split('\n').find(line => line.startsWith(key + ' = ')).split(' = ')[1]);
  const inputs = [
    ...paths('source_roots').filter(path => extname(path) === '.ospml'),
    ...paths('dart_sources').filter(path => !path.startsWith('../src/')),
    '../../../packages/' + brand + '/src/text_engine.ospml',
    '../../' + brand + '_counter/src/counter_app.dart',
  ].map(path => resolve(hostProject, path));
  const files = await Promise.all(inputs.map(async path => [relative(root, path), await readFile(path, 'utf8')]));
  const manifest = `[project]
name = "flutter_counter_wasm"
entry = "hosts/wasm/entry.ospml"
default_namespace = "app"
[modules]
allow_wildcard_imports = true
[analysis]
diagnostics = false
`;
  return [manifest + await notices(checkout, brand) + "\n", files];
}

async function counterGuest(wasm) {
  let memory;
  let commands = [];
  let scheduled;
  const decoder = new TextDecoder();
  const encoder = new TextEncoder();
  const stringAt = address => {
    const bytes = new Uint8Array(memory.buffer);
    const end = bytes.indexOf(0, address);
    assert.ok(end >= address, 'guest strings end at a NUL');
    return decoder.decode(bytes.subarray(address, end));
  };
  const host = {
    imports: {
      osprey_web: {
        render: pointer => { scheduled = stringAt(pointer); },
        command: pointer => commands.push(stringAt(pointer)),
      },
    },
    attach(exports) { memory = exports.memory; },
  };
  const guest = await runModule(wasm, text => assert.fail(text), '', undefined, host);
  return (tapped, x, y) => {
    commands = [];
    scheduled = undefined;
    const request = [390000, 780000, tapped ? 1 : 0, x * 1000, y * 1000, 150, 0, 0, 0];
    const bytes = encoder.encode(request.join('\t') + '\0');
    const address = guest.osp_alloc(BigInt(bytes.length));
    new Uint8Array(memory.buffer).set(bytes, address);
    assert.ok(guest.osprey_web_dispatch(address) > 0n, 'Flutter emitted paint commands');
    guest.osp_release(address);
    assert.ok(scheduled === '0' || scheduled === '1', 'Flutter signalled the end of its frame');
    return commands.filter(line => line.startsWith('T\t')).map(line => line.split('\t').at(-1));
  };
}

const [checkout, build] = process.argv.slice(2);
const compiler = await WebAssembly.compile(await readFile(join(build, 'osprey-browser.wasm')));
const runtime = await readFile(join(build, 'osprey_runtime_wasm_arc.wasm'));
const [manifest, files] = await counterProject(checkout);
const wasm = await compileProject(compiler, runtime, manifest, files);
const frame = await counterGuest(wasm);
const before = frame(false, 0, 0);
assert.ok(before.join(' ').includes('Counter'));
assert.ok(before.includes('0'));
const after = frame(true, 344, 728);
assert.ok(after.includes('1'), JSON.stringify(after));
assert.ok(frame(false, 0, 0).includes('1'), 'the next frame retains the new count');
const counterJson = JSON.stringify([manifest, files]);
await writeFile(join(build, 'flutter-counter.json'), counterJson);
assertAppleJscStack(join(build, 'osprey-browser.wasm'), runtime, 'Flosprey Dart Counter', 'project.json', counterJson);
console.log(`Compiled the Flosprey Dart Counter to ${wasm.length} bytes. A tap changed the rendered count from 0 to 1.`);
