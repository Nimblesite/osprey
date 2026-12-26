#!/usr/bin/env node
// Builds the extension: the controller, the dashboard and the program from their
// Osprey sources, and the TypeScript around them. OSPREY names the compiler,
// which needs its WebAssembly runtime (`make _runtime_wasm`).
import { spawn } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const extension = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const repository = resolve(extension, "../../..");
const overwatch = join(repository, "src/osprey/packages/overwatch");
const views = join(repository, "src/toolchain/vscode-extension");
const osprey = resolve(process.env.OSPREY ?? join(repository, "target/release/osprey"));

const run = (command, args) =>
  new Promise((done, failed) => {
    let output = "";
    const child = spawn(command, args, { cwd: extension });
    child.stdout.on("data", (text) => (output += text));
    child.stderr.on("data", (text) => (output += text));
    child.on("error", failed);
    child.on("close", (code) => (code === 0 ? done() : failed(new Error(`${command} ${args.join(" ")}\n${output}`))));
  });

const compile = (project, ...options) => run(osprey, [project, "--compile", "--memory=arc", ...options]);
const bundle = (entry, output, ...options) => run(join(extension, "node_modules/.bin/esbuild"), [entry, "--bundle", `--outfile=${join("out", output)}`, ...options]);
const forNode = ["--platform=node", "--format=cjs", "--target=node20", "--external:vscode"];

for (const folder of ["assets", "bin", "out"]) mkdirSync(join(extension, folder), { recursive: true });
copyFileSync(join(overwatch, "ui/assets/overwatch.css"), join(extension, "assets/overwatch.css"));
if (!existsSync(join(views, "client/src/osprey-ui/generated/native-abi.ts"))) {
  await run(process.execPath, [join(views, "scripts/generate-native-abi.mjs")]);
}
await Promise.all([
  compile(join(overwatch, "ext"), "--target=wasm32", "-o", join(extension, "assets/overwatch-ext.wasm")),
  compile(join(overwatch, "ui"), "--target=wasm32", "-o", join(extension, "assets/overwatch-ui.wasm")),
  compile(overwatch, "-o", join(extension, "bin", process.platform === "win32" ? "overwatch.exe" : "overwatch")),
  run(join(extension, "node_modules/.bin/tsc"), ["--noEmit"]),
  bundle("src/extension.ts", "extension.js", ...forNode),
  bundle(join(views, "client/src/osprey-ui/wasi-worker.ts"), "wasi-worker.js", ...forNode),
  bundle(join(views, "client/src/osprey-ui/webview/main.ts"), "webview.js", "--platform=browser", "--format=esm", "--target=es2022"),
]);
console.log(`Built the extension in ${extension}`);
