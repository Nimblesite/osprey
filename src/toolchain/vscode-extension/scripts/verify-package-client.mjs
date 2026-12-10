import { createHash } from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
const extension = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
for (const name of ["wasi", "wasi-runner", "wasi-worker"]) {
  const file = path.join(extension, "out/client/src/osprey-ui", `${name}.js`);
  if (!fs.existsSync(file) || fs.statSync(file).size === 0) throw new Error(`Missing bundled WASI runtime module: ${file}`);
}
// The shipped bundle: the compiler, its WASI modules and the Osprey Native applications picked up
// from their deployed releases (`--apps`, below). The package manager is Nimblesite/osprey-packages'
// to ship [REPO-SPLIT]; `--packages` requires the package test fixtures `make _vsix_bundle_packages` stages for the
// extension's CI tests.
const packages = process.argv.includes("--packages");
/** A WASM application that speaks the native boundary the panel host drives. */
function nativeModule(artifact, label) {
  const bytes = fs.readFileSync(artifact);
  if (!WebAssembly.validate(bytes)) throw new Error(`Invalid ${label} WASM: ${artifact}`);
  const exports = WebAssembly.Module.exports(new WebAssembly.Module(bytes));
  const required = ["_start", "memory", "osprey_app_argument", "osprey_app_open", "osprey_app_event",
    "osp_native_open", "osp_native_frame_commit", "osp_native_frame_discard", "osp_native_acquire",
    "osp_native_child", "osp_native_length", "osp_native_view", "osp_native_release", "malloc", "free"];
  for (const entry of required) {
    if (!exports.some(item => item.name === entry)) throw new Error(`Missing native boundary export ${entry} in ${label}: ${artifact}`);
  }
}
const os = process.platform === "win32" ? "win32" : process.platform === "darwin" ? "darwin" : "linux";
const bundle = path.join(extension, "bin", `${os}-${process.arch === "arm64" ? "arm64" : "x64"}`);
/** One staged package-test part, which must (or, with `absent`, must not) exist. */
function staged(name, problem, absent = false) {
  const file = path.join(bundle, name);
  if (fs.existsSync(file) === absent) throw new Error(`${problem}: ${file}. Run make _vsix_bundle_packages.`);
  return file;
}
if (packages) {
  staged(process.platform === "win32" ? "osprey-pkg.exe" : "osprey-pkg", "Missing package client");
  nativeModule(staged("package-workspace.wasm", "Missing bundled package workspace"), "package workspace");
}

// The local package registry [PACKAGE-LOCAL-REGISTRY]: the server, never packages; it
// serves a folder in the extension's storage. Not staged on Windows yet (its tree
// walk needs POSIX find).
if (packages && process.platform !== "win32") {
  staged("osprey-registry", "Missing bundled local registry server");
  staged("registry", "The VSIX bundles no packages, but this exists", true);
}

// The Osprey Native applications bundled whole from their deployed releases [EDITOR-VSIX-WORKBENCH]:
// `--apps <command>...` names the commands package.json declares for them; each must be bundled,
// complete, built for this extension's native ABI, and no bundled application may go undeclared.
const wanted = process.argv.includes("--apps") ? process.argv.slice(process.argv.indexOf("--apps") + 1).filter(item => !item.startsWith("--")) : [];
const apps = path.join(bundle, "apps");
const folders = fs.existsSync(apps) ? fs.readdirSync(apps).map(name => path.join(apps, name)) : [];
/** The release's own file list must be exactly what is bundled: nothing missing, changed, added, empty or a Git LFS pointer. */
function wholeFiles(folder, listed) {
  const found = fs.readdirSync(folder, { recursive: true, withFileTypes: true }).filter(entry => entry.isFile())
    .map(entry => path.relative(folder, path.join(entry.parentPath, entry.name)).split(path.sep).join("/")).filter(name => name !== "bundle.json");
  for (const name of found) {
    const bytes = fs.readFileSync(path.join(folder, name));
    if (bytes.length === 0) throw new Error(`Empty bundled application file: ${name} in ${folder}`);
    if (bytes.length < 1024 && bytes.toString("utf8").startsWith("version https://git-lfs.github.com/spec/")) throw new Error(`Bundled application file is a Git LFS pointer: ${name} in ${folder}`);
    if (listed[name] !== createHash("sha256").update(bytes).digest("hex")) throw new Error(`Bundled application file ${name} is not the one its release lists: ${folder}`);
  }
  for (const name of Object.keys(listed)) if (!found.includes(name)) throw new Error(`Missing bundled application file ${name}: ${folder}`);
  return found;
}
const sourced = (file) => fs.readFileSync(path.join(extension, file), "utf8");
const manifest = folders.length ? JSON.parse(sourced("package.json")) : undefined;
const declared = manifest ? manifest.contributes.commands.map(item => item.command) : [];
const fileMenus = manifest ? (manifest.contributes.menus?.["explorer/context"] ?? []) : [];
const abi = folders.length ? /SHARED_FINGERPRINT = "([0-9a-f]+)"/.exec(sourced("client/src/osprey-ui/generated/native-abi.ts"))?.[1] : undefined;
function checkFileMenus(command, opens) {
  if (!Array.isArray(opens?.files) || opens.files.length === 0) return;
  const regexes = fileMenus.filter(item => item.command === command && typeof item.when === "string")
    .map(item => /resourceFilename\s*=~\s*\/(.+)\/([a-z]*)/.exec(item.when)).filter(Boolean).map(m => new RegExp(m[1], m[2]));
  for (const entry of opens.files) {
    const sample = `sample${String(entry.pattern).slice(1)}`;
    if (!regexes.some(regex => regex.test(sample))) throw new Error(`package.json explorer/context does not offer ${command} for ${entry.pattern}`);
  }
}
const bundled = folders.map((folder) => {
  const read = name => { try { return JSON.parse(fs.readFileSync(path.join(folder, name), "utf8")); } catch { throw new Error(`Missing or malformed ${name} in bundled application: ${folder}`); } };
  const host = read("vscode-host.json"), release = read("bundle.json");
  if (release.abi !== abi) throw new Error(`Bundled application ${folder} was built for native ABI ${release.abi}; this extension speaks ${abi}`);
  if (!declared.includes(host.command)) throw new Error(`Bundled application command ${host.command} is not declared in package.json`);
  checkFileMenus(host.command, host.opens);
  const assets = path.join(folder, String(host.assets));
  if (typeof release.files !== "object" || release.files === null) throw new Error(`bundle.json lists no files: ${folder}`);
  if (!wholeFiles(folder, release.files).some(name => name.startsWith(`${host.assets}/`))) throw new Error(`Missing bundled application assets: ${assets}`);
  const artifact = path.join(folder, String(host.artifact));
  if (!fs.existsSync(artifact)) throw new Error(`Missing bundled application artifact: ${artifact}`);
  nativeModule(artifact, "bundled application");
  for (const name of [host.stylesheet, host.symbols, host.icon]) {
    if (name !== undefined && !fs.existsSync(path.join(assets, String(name)))) throw new Error(`Missing bundled application asset ${name}: ${assets}`);
  }
  return host.command;
});
for (const command of wanted) {
  if (!bundled.includes(command)) throw new Error(`Missing bundled application for ${command}. Run make _vsix_bundle_workbench.`);
}
