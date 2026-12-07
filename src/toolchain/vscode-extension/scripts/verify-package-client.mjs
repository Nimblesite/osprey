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
if (packages) {
  const client = path.join(bundle, process.platform === "win32" ? "osprey-pkg.exe" : "osprey-pkg");
  if (!fs.existsSync(client)) throw new Error(`Missing package client: ${client}. Run make _vsix_bundle_packages.`);
  const artifact = path.join(bundle, "package-workspace.wasm");
  if (!fs.existsSync(artifact)) throw new Error(`Missing bundled package workspace: ${artifact}. Run make _vsix_bundle_packages.`);
  nativeModule(artifact, "package workspace");
}

// The local package registry [PACKAGE-LOCAL-REGISTRY]: the server, never packages; it
// serves a folder in the extension's storage. Not staged on Windows yet (its tree
// walk needs POSIX find).
if (packages && process.platform !== "win32") {
  const server = path.join(bundle, "osprey-registry");
  if (!fs.existsSync(server)) throw new Error(`Missing bundled local registry server: ${server}. Run make _vsix_bundle_packages.`);
  const registry = path.join(bundle, "registry");
  if (fs.existsSync(registry)) throw new Error(`The VSIX bundles no packages, but ${registry} exists. Run make _vsix_bundle_packages.`);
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
const declared = folders.length ? JSON.parse(sourced("package.json")).contributes.commands.map(item => item.command) : [];
const abi = folders.length ? /SHARED_FINGERPRINT = "([0-9a-f]+)"/.exec(sourced("client/src/osprey-ui/generated/native-abi.ts"))?.[1] : undefined;
const bundled = folders.map((folder) => {
  const read = name => { try { return JSON.parse(fs.readFileSync(path.join(folder, name), "utf8")); } catch { throw new Error(`Missing or malformed ${name} in bundled application: ${folder}`); } };
  const host = read("vscode-host.json"), release = read("bundle.json");
  if (release.abi !== abi) throw new Error(`Bundled application ${folder} was built for native ABI ${release.abi}; this extension speaks ${abi}`);
  if (!declared.includes(host.command)) throw new Error(`Bundled application command ${host.command} is not declared in package.json`);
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
