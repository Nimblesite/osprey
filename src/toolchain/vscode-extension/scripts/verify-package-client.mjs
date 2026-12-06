import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
const extension = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
for (const name of ["wasi", "wasi-runner", "wasi-worker"]) {
  const file = path.join(extension, "out/client/src/osprey-ui", `${name}.js`);
  if (!fs.existsSync(file) || fs.statSync(file).size === 0) throw new Error(`Missing bundled WASI runtime module: ${file}`);
}
// The shipped bundle: the compiler and its WASI modules. The package manager is
// Nimblesite/osprey-packages' to ship and the proof workbench Nimblesite/osprey-native's [REPO-SPLIT];
// `--packages` requires the package test fixtures `make _vsix_bundle_packages` stages for the
// extension's CI tests.
const packages = process.argv.includes("--packages");
const os = process.platform === "win32" ? "win32" : process.platform === "darwin" ? "darwin" : "linux";
const bundle = path.join(extension, "bin", `${os}-${process.arch === "arm64" ? "arm64" : "x64"}`);
if (packages) {
  const client = path.join(bundle, process.platform === "win32" ? "osprey-pkg.exe" : "osprey-pkg");
  if (!fs.existsSync(client)) throw new Error(`Missing package client: ${client}. Run make _vsix_bundle_packages.`);
  const artifact = path.join(bundle, "package-workspace.wasm");
  if (!fs.existsSync(artifact)) throw new Error(`Missing bundled package workspace: ${artifact}. Run make _vsix_bundle_packages.`);
  const bytes = fs.readFileSync(artifact);
  if (!WebAssembly.validate(bytes)) throw new Error(`Invalid package workspace WASM: ${artifact}`);
  const exports = WebAssembly.Module.exports(new WebAssembly.Module(bytes));
  const required = ["_start", "memory", "osprey_app_argument", "osprey_app_open", "osprey_app_event",
    "osp_native_open", "osp_native_frame_commit", "osp_native_frame_discard", "osp_native_acquire",
    "osp_native_child", "osp_native_length", "osp_native_view", "osp_native_release", "malloc", "free"];
  for (const entry of required) {
    if (!exports.some(item => item.name === entry)) throw new Error(`Missing native boundary export ${entry} in package workspace: ${artifact}`);
  }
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
