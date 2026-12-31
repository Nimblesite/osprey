// Test discovery timeout, process-tree termination, hidden-folder exclusion,
// and bounded queue concurrency (#1034).

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import { makeDiscoveryQueue } from "../../client/src/test-discovery-queue";
import {
  isBuildOutput,
  refreshSuite,
  refreshTestFile,
} from "../../client/src/test-explorer-items";
import { runCompiler } from "../../client/src/test-explorer-process";

function writeHangingCompiler(dir: string, grandchildPidFile?: string): string {
  const script = path.join(dir, "hang.cjs");
  const spawnChild = grandchildPidFile
    ? [
        "const fs = require('fs');",
        "const { spawn } = require('child_process');",
        "const child = spawn(process.execPath, ['-e', 'setInterval(() => {}, 60000)'], { stdio: 'ignore' });",
        `fs.writeFileSync(${JSON.stringify(grandchildPidFile)}, String(child.pid));`,
      ]
    : [];
  fs.writeFileSync(script, [...spawnChild, "setInterval(() => {}, 60000);"].join("\n"));
  const exe = path.join(dir, process.platform === "win32" ? "osprey-hang.cmd" : "osprey-hang");
  const launcher = process.platform === "win32"
    ? `@echo off\r\n"${process.execPath}" "${script}"\r\n`
    : `#!/bin/sh\nexec "${process.execPath}" "${script}"\n`;
  fs.writeFileSync(exe, launcher, { mode: 0o755 });
  return exe;
}

function pidAlive(pid: number): boolean {
  try {
    process.kill(pid, 0);
    return true;
  } catch {
    return false;
  }
}

async function waitUntilDead(pid: number, limitMs = 2000): Promise<boolean> {
  const deadline = Date.now() + limitMs;
  while (Date.now() < deadline) {
    if (!pidAlive(pid)) return true;
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  return !pidAlive(pid);
}

suite("Test Explorer discovery timeout and bounds (#1034)", () => {
  test("runCompiler kills a hanging compiler and its grandchild at the timeout", async function () {
    this.timeout(10_000);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "osprey-1034-proc-"));
    const pidFile = path.join(dir, "grandchild.pid");
    try {
      const fake = writeHangingCompiler(dir, pidFile);
      const started = Date.now();
      const result = await runCompiler(fake, ["--list-tests"], dir, process.env, undefined, 1200);
      assert.strictEqual(result.exitCode, -1);
      assert.strictEqual(result.timedOut, true);
      assert.match(result.stderr, /Timed out after 1200 ms/);
      assert.ok(Date.now() - started < 5000, "settled promptly at the timeout");
      const pid = Number(fs.readFileSync(pidFile, "utf8").trim());
      assert.ok(Number.isSafeInteger(pid) && pid > 0, `recorded grandchild pid: ${pid}`);
      assert.strictEqual(await waitUntilDead(pid), true, "grandchild process was killed too");
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

function writeHangingFixtures(dir: string) {
  const fake = writeHangingCompiler(dir);
  const fileUri = vscode.Uri.file(path.join(dir, "hang.test.osp"));
  const manifestUri = vscode.Uri.file(path.join(dir, "osprey.toml"));
  fs.writeFileSync(fileUri.fsPath, 'test("never", fn() => expect(1, 1))\n');
  fs.writeFileSync(manifestUri.fsPath, '[project]\nname = "hang-suite"\n');
  return { fake, fileUri, manifestUri };
}

  test("refreshTestFile and refreshSuite show the timeout error on a hanging compiler", async function () {
    this.timeout(10_000);
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "osprey-1034-ui-"));
    const controller = vscode.tests.createTestController("osprey-1034-timeout", "Timeout");
    try {
      const { fake, fileUri, manifestUri } = writeHangingFixtures(dir);
      const fileItem = await refreshTestFile(controller, fileUri, fake, undefined, 300);
      assert.match(String(fileItem.error), /Timed out after 300 ms/);
      assert.strictEqual(fileItem.children.size, 0);
      const suiteItem = await refreshSuite(controller, manifestUri, fake, undefined, 300);
      assert.ok(suiteItem, "timed-out project suite surfaces an error item");
      assert.match(String(suiteItem.error), /Timed out after 300 ms/);
    } finally {
      controller.dispose();
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  test("isBuildOutput excludes hidden directories such as .git and .worktrees", () => {
    const root = vscode.workspace.workspaceFolders?.[0]?.uri ?? vscode.Uri.file(os.tmpdir());
    for (const hidden of [".git", ".worktrees", ".claude"]) {
      const uri = vscode.Uri.joinPath(root, hidden, "copy", "a.test.osp");
      assert.strictEqual(isBuildOutput(uri), true, hidden);
    }
    assert.strictEqual(isBuildOutput(vscode.Uri.joinPath(root, "tests", "a.test.osp")), false);
  });

  test("makeDiscoveryQueue caps default concurrency so discovery never takes every core", async () => {
    let [active, peak] = [0, 0];
    const schedule = makeDiscoveryQueue(async () => {
      active += 1;
      peak = Math.max(peak, active);
      await new Promise((resolve) => setTimeout(resolve, 25));
      active -= 1;
    });
    const uris = Array.from({ length: 12 }, (_, i) => vscode.Uri.file(`/work/p${i}/osprey.toml`));
    await schedule(uris);
    assert.ok(peak >= 2 && peak <= 4, `expected 2..=4 concurrent discovery workers, saw ${peak}`);
  });
});
