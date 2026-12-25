#!/usr/bin/env node
// Packages the built extension for this machine only: it carries the
// `overwatch` program, which `scripts/build.mjs` compiled here.
import { execFileSync } from "node:child_process";
import { dirname, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const extension = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const target = `${process.platform}-${process.arch}`;
const output = resolve(extension, "../../../target", `overwatch-${target}.vsix`);

execFileSync("npx", ["--yes", "@vscode/vsce@4.1.1", "package", "--target", target, "--out", output], {
  cwd: extension,
  shell: process.platform === "win32",
  stdio: "inherit",
});
