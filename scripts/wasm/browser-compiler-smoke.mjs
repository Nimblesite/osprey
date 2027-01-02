import assert from 'node:assert/strict';
import { readFile, readdir, writeFile } from 'node:fs/promises';
import { join } from 'node:path';
import { compileProject, compileSource, runSource } from '../../src/osprey/examples/wasm/browser-compiler.mjs';
import { runModule } from "../../src/osprey/examples/wasm/wasi-shim.mjs";
import { assertAppleJscStack } from './jsc-stack-guard.mjs';
import { CLOJURE } from '../../src/toolchain/website/src/js/playground-clojure.js';

const build = process.argv[2];
const compiler = await WebAssembly.compile(await readFile(join(build, 'osprey-browser.wasm')));
const runtime = await readFile(join(build, 'osprey_runtime_wasm_arc.wasm'));
const install = new URL('../../src/osprey/tests/effects/install/install.test.', import.meta.url);
const expected = await readFile(new URL(install.href + 'osp.expectedoutput'), 'utf8');
for (const extension of ['ospml', 'osp', 'py', 'dart']) {
  const source = await readFile(new URL(install.href + extension), 'utf8');
  const guest = await compileSource(compiler, runtime, 'main.' + extension, source);
  assert.equal((await runSource(guest)).trimEnd(), expected.trimEnd(), extension);
}
await assert.rejects(
  compileSource(compiler, runtime, 'main.dart', '# osprey: flavor=python\nprint(42)'),
  /disagree/,
);
console.log('The four playground install examples produced the expected TAP results.');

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

// [FLAVOR-CLOJURE-BOUNDARY] Each playground example in Clojure compiles and runs here; a wrong type is refused as it runs.
const clojure = source => compileSource(compiler, runtime, 'main.clj', source);
const printed = {};
for (const { label, code } of CLOJURE) printed[label] = (await runSource(await clojure(code))).trim();
assert.equal(printed.Hello, 'Hello, WebAssembly! 40 + 2 = 42');
assert.match(printed['Game of Life'], /Generation 12\n(?:[. ]+\n){3}\. \. \. \. # \. \. \. \n/);
assert.match(printed['Bank ledger'], /refused A string is not a number: "ten" nil\n\{alice 70, bob 50\}\nMoney kept\? true$/);
assert.match(printed['Any shape of data'], /^order: collection of 4\n[^]*\ntotal 21\.25$/);
assert.match(printed['Strong typing'], /1 \+ "2" -> refused: A string is not a number: "2"\n/);
await assert.rejects(clojure('(println (missing 1))'), /main\.clj:1:10: Clojure cannot find `missing` here/);
console.log(`The ${CLOJURE.length} Clojure examples ran in the browser host, and an unknown name was refused.`);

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

const SYNTAXES = { ml: 'ospml', dart: 'dart', osp: 'osp', py: 'py' };
const LISTED = { dart: 'dart_sources', py: 'python_sources' };

/** The project of `folder` with its main file in one syntax: ML's is in `folder`, the others' are in folders of their own. */
async function projectIn(folder, syntax, libraries) {
  const main = `main.${SYNTAXES[syntax]}`;
  const home = syntax === 'ml' ? '' : `${syntax}/`;
  const roots = ['source_roots = ["."]', ...(LISTED[syntax] ? [`${LISTED[syntax]} = ["${main}"]`] : [])].join('\n');
  const text = name => readFile(new URL(folder + name, repository), 'utf8');
  const beside = home ? await sourcesOf(folder + home, '') : [];
  const own = [...await sourcesOf(folder, ''), ...beside].filter(([name]) => !name.startsWith('main.'));
  const manifest = (await text('osprey.toml')).replace(/^source_roots = .*$/m, roots).replace(/^entry = .*$/m, `entry = "${main}"`);
  return [manifest, [[main, await text(home + main)], ...own, ...libraries]];
}

/** Compiles `app` in every syntax, checks FerroUI's functions it calls, and writes the bundles the playground opens. */
async function bundles(app, folder, libraries, called) {
  for (const syntax of Object.keys(SYNTAXES)) {
    const project = await projectIn(folder, syntax, libraries);
    const linked = await WebAssembly.compile(await compileProject(compiler, runtime, ...project));
    const imports = WebAssembly.Module.imports(linked).filter(item => item.module === 'ferroui').map(item => item.name);
    for (const name of called) assert.ok(imports.includes(name), `${app} in ${syntax} calls ${name}`);
    assert.ok(WebAssembly.Module.exports(linked).some(item => item.name === 'osprey_web_dispatch'), `${app} in ${syntax}`);
    const json = JSON.stringify(project);
    await writeFile(join(build, `${app}-${syntax}.json`), json);
    if (syntax === 'ml' || syntax === 'dart') assertAppleJscStack(join(build, 'osprey-browser.wasm'), runtime, `${app} in ${syntax}`, 'project.json', json);
  }
  console.log(`The browser compiler built ${app} in every syntax and linked its event boundary.`);
}

await bundles('counter', 'src/osprey/examples/wasm/ferroui/', bindingFiles, ['ferro_frame_dispatcher']);

// [FERROUI-WASM-NATIVE] The playground opens on this project: Osprey Native's Orrery, from its pinned release.
const native = 'target/ci-inputs/osprey-native/src/osprey/';
const orreryLibraries = (await Promise.all([
  [`${native}examples/orrery/src/`, 'orrery/'], [`${native}packages/native/src/`, 'native/'],
  [`${native}packages/graphics/src/`, 'graphics/'], [`${native}packages/ferroui_native/src/`, 'ferroui_native/'],
  ['src/osprey/packages/json/src/', 'json/'],
].map(([folder, place]) => sourcesOf(folder, place)))).flat().concat(bindingFiles);
await bundles('orrery', 'src/osprey/examples/wasm/orrery/', orreryLibraries,
  ['ferro_class_on_render', 'ferro_timer_start', 'ferro_draw_ellipse']);
