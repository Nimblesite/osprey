import assert from 'node:assert/strict';
import { readFile, readdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { compileProject, compileSource, runSource } from '../../src/osprey/examples/wasm/browser-compiler.mjs';
import { runModule } from "../../src/osprey/examples/wasm/wasi-shim.mjs";
import { assertAppleJscStack } from './jsc-stack-guard.mjs';

const build = process.argv[2];
const compiler = await WebAssembly.compile(await readFile(join(build, 'osprey-browser.wasm')));
const runtime = await readFile(join(build, 'osprey_runtime_wasm_arc.wasm'));
const install = new URL('../../src/osprey/tests/effects/install/install.test.', import.meta.url);
const expected = await readFile(new URL(install.href + 'osp.expectedoutput'), 'utf8');
for (const extension of ['ospml', 'osp', 'py']) {
  const source = await readFile(new URL(install.href + extension), 'utf8');
  const guest = await compileSource(compiler, runtime, 'main.' + extension, source);
  assert.equal((await runSource(guest)).trimEnd(), expected.trimEnd(), extension);
}
await assert.rejects(
  compileSource(compiler, runtime, 'main.dart', '# osprey: flavor=python\nprint(42)'),
  /disagree/,
);
console.log('The three playground install examples produced the expected TAP results.');

const examples = [
  ['main.ts', 'console.log(40 + 2);', 'console.log(missingBrowserValue);'],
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

const manifest = '[project]\nname = "browser_project"\nentry = "app/main.ospml"\n';
const project = dart => compileProject(compiler, runtime, manifest, [
  ['app/main.ospml', 'import browser_library::DartLibrary\nprint (DartLibrary::answer ())\n'],
  ['lib/library.dart', '// osprey: namespace=browser_library\n// osprey: module=DartLibrary\n' + dart],
]);
assert.equal((await runSource(await project('int answer() => 42;\n'))).trim(), '42');
await assert.rejects(project('int answer() => "wrong";\n'), /lib\/library\.dart:3:/);
// Dart constructor lowering captures its arguments at sites of its own; a message still points at the source.
const label = 'class Label { final String text; const Label(this.text); }\n';
const missing = 'Label(missingResetLabel()).text';
await assert.rejects(
  compileSource(compiler, runtime, 'main.dart', label + `void main() { print(${missing}); }`),
  /main\.dart:2:26: `missingResetLabel` is not defined/,
);
await assert.rejects(project(label + `String answer() => ${missing};\n`),
  /lib\/library\.dart:4:25: `missingResetLabel` is not defined/);
const hofDart = `sealed class UiNode {}
class UiText extends UiNode { final String data; const UiText(this.data); }
class Button extends UiNode { final int Function(int) onPressed; final UiNode child; const Button({required this.onPressed, required this.child}); }
class View { final int initial; final UiNode Function(int) build; const View({required this.initial, required this.build}); }
class OptBtn { final int Function(int)? onPressed; const OptBtn({this.onPressed}); }
UiNode button(int Function(int) onPressed, UiNode child) => Button(onPressed: onPressed, child: child);
View stateful(int initial, UiNode Function(int) build) => View(initial: initial, build: build);
OptBtn makeOpt(int Function(int)? onPressed) => OptBtn(onPressed: onPressed);
int run(View v) => switch (v.build(v.initial)) { UiText(data: final d) => d.length, Button(onPressed: final f, child: _) => f(41) };
void main() {
  final a = makeOpt(null);
  final b = makeOpt((c) => c + 1);
  print(run(stateful(0, (n) => button((c) => c + 1, UiText('ok')))) + (a.onPressed == null ? 0 : 10) + (b.onPressed != null ? 0 : 10));
}
`;
assert.equal((await runSource(await compileSource(compiler, runtime, 'main.dart', hofDart))).trim(), '42');
console.log('A mixed ML and Dart project compiled, Dart HOF wrappers forwarded callbacks into constructors, and diagnostics attributed cleanly.');

const ferroWasm = await compileSource(
  compiler, runtime, 'main.ospml',
  'extern ferro_abi_version -> int32 ![]\nprint (toInt (ferro_abi_version ()))\n',
);
await assert.rejects(
  compileSource(compiler, runtime, "main.ospml", "extern ferro_unknown_symbol -> int32 ![]\nprint (toInt (ferro_unknown_symbol ()))\n"),
  /ferro_unknown_symbol.*disabled/,
);
const ferroModule = await WebAssembly.compile(ferroWasm);
assert.deepEqual(WebAssembly.Module.imports(ferroModule).filter(entry => entry.module === 'ferroui'), [
  { module: 'ferroui', name: 'ferro_abi_version', kind: 'function' },
]);
const ferroExports = WebAssembly.Module.exports(ferroModule).map(entry => entry.name);
assert.ok(ferroExports.includes('__indirect_function_table'));
assert.ok(ferroExports.includes('osp_alloc'));
console.log('The browser compiler linked the FerroUI import, allocator, and callback table.');

const repository = new URL('../../', import.meta.url);

/** Every Osprey source directly in `folder` of this repository, named `place` in the project. */
async function sourcesOf(folder, place) {
  const names = (await readdir(new URL(folder, repository))).filter(name => /\.osp(ml)?$/.test(name)).sort();
  return Promise.all(names.map(async name => [`${place}${name}`, await readFile(new URL(folder + name, repository), 'utf8')]));
}

const bindingFiles = await sourcesOf('src/osprey/packages/ferroui/src/', 'ferroui/');
const lookup = `type Event = Add
main () =
    view = ferroviews::button ([ferroviews::onClick Add], [])
    match ferroviews::messageAt (view, 1)
        Success Add => print "event matched"
        Error message => print message
`;
const lookupProject = await compileProject(compiler, runtime, manifest, [['app/main.ospml', lookup], ...bindingFiles]);
assert.equal((await runSource(lookupProject)).trim(), 'event matched');
console.log('The FerroUI package resolved a typed event from its declared view.');

const ferroExample = new URL('../../src/osprey/examples/wasm/ferroui/', import.meta.url);
const [ferroManifest, ferroApp] = await Promise.all(['osprey.toml', 'main.ospml'].map(
  name => readFile(new URL(name, ferroExample), 'utf8'),
));
const ferroSources = [['main.ospml', ferroApp], ...bindingFiles];
const wasmCounter = await compileProject(compiler, runtime, ferroManifest, ferroSources);
const linkedCounter = await WebAssembly.compile(wasmCounter);
assert.ok(WebAssembly.Module.imports(linkedCounter).some(
  item => item.module === 'ferroui' && item.name === 'ferro_frame_dispatcher',
));
assert.ok(WebAssembly.Module.exports(linkedCounter).some(item => item.name === 'osprey_web_dispatch'));
const ferroJson = JSON.stringify([ferroManifest, ferroSources]);
await writeFile(join(build, 'ferroui-counter.json'), ferroJson);
assertAppleJscStack(join(build, 'osprey-browser.wasm'), runtime, 'FerroUI Counter', 'project.json', ferroJson);
console.log('The browser compiler built the interactive FerroUI Counter and linked its event boundary.');

// [FERROUI-WASM-NATIVE] The playground opens on this project: Osprey Native's Orrery, from its pinned release.
const native = 'target/ci-inputs/osprey-native/src/osprey/';
const orreryManifest = await readFile(new URL('src/osprey/examples/wasm/orrery/osprey.toml', repository), 'utf8');
const orrerySources = (await Promise.all([
  ['src/osprey/examples/wasm/orrery/', ''], [`${native}examples/orrery/src/`, 'orrery/'],
  [`${native}packages/native/src/`, 'native/'], [`${native}packages/graphics/src/`, 'graphics/'],
  [`${native}packages/ferroui_native/src/`, 'ferroui_native/'], ['src/osprey/packages/json/src/', 'json/'],
].map(([folder, place]) => sourcesOf(folder, place)))).flat().concat(bindingFiles);
const orrery = await WebAssembly.compile(await compileProject(compiler, runtime, orreryManifest, orrerySources));
for (const name of ['ferro_class_on_render', 'ferro_timer_start', 'ferro_draw_ellipse']) {
  assert.ok(WebAssembly.Module.imports(orrery).some(item => item.module === 'ferroui' && item.name === name), name);
}
const orreryJson = JSON.stringify([orreryManifest, orrerySources]);
await writeFile(join(build, 'orrery.json'), orreryJson);
assertAppleJscStack(join(build, 'osprey-browser.wasm'), runtime, 'Orrery', 'project.json', orreryJson);
console.log("The browser compiler built Osprey Native's Orrery, its scene painter and its clock.");
