// Running the compiler for Test Explorer ([TESTING-VSCODE]): spawn it, collect
// its output, and kill its whole process tree when a run is cancelled.

import { spawn, type ChildProcess } from "child_process";
import type { Readable } from "stream";
import * as vscode from "vscode";
import { type ExecResult } from "./test-explorer-parse";

// On POSIX the compiler child is spawned detached (its own process group) so
// cancellation can kill the WHOLE tree: `osprey --run` execs the compiled test
// binary as a grandchild, and killing only osprey would leave a hanging test
// running forever.
const POSIX = process.platform !== "win32";

// killProcessTree hard-kills a compiler invocation and everything it spawned.
// Whatever cannot be killed as a tree is killed by itself (#1034).
function killProcessTree(child: ChildProcess): void {
  if (child.pid === undefined || !(POSIX ? killGroup(child.pid) : killWindowsTree(child))) {
    child.kill("SIGKILL");
  }
}

// The process group; false when it is gone or the child leads none.
function killGroup(pid: number): boolean {
  try {
    return process.kill(-pid, "SIGKILL");
  } catch {
    return false;
  }
}

// `taskkill /T` finds the descendants through their living parent, so the
// child must not be killed beside it, only after it failed.
function killWindowsTree(child: ChildProcess): boolean {
  const killer = spawn("taskkill", ["/pid", String(child.pid), "/T", "/F"], { stdio: "ignore", windowsHide: true });
  killer.on("error", () => child.kill("SIGKILL"));
  killer.on("exit", (code) => code === 0 || child.kill("SIGKILL"));
  return true;
}

function collectOutput(stream: Readable): () => string {
  let data = "";
  stream.setEncoding("utf8");
  stream.on("data", (chunk: string) => (data += chunk));
  return () => data;
}

function armDeadline(
  child: ChildProcess,
  token: vscode.CancellationToken | undefined,
  timeoutMs: number | undefined,
  onStop: (timeoutMessage?: string) => void,
): () => void {
  const cancel = token?.onCancellationRequested(() => { killProcessTree(child); onStop(); });
  const timer = timeoutMs !== undefined && timeoutMs > 0
    ? setTimeout(() => { killProcessTree(child); onStop(`Timed out after ${timeoutMs} ms.\n`); }, timeoutMs)
    : undefined;
  return () => { if (timer !== undefined) clearTimeout(timer); cancel?.dispose(); };
}

// runCompiler spawns the osprey compiler and resolves (never rejects) with the
// process outcome. spawn — not execFile — is deliberate: no maxBuffer cap to
// truncate verbose test output, and `detached` enables the group kill above. A
// spawn failure (e.g. ENOENT) maps to exit -1 with the message in stderr.
// Cancellation or timeout (#1034) kills the whole process tree AND settles the
// promise immediately, so discovery or a run never hangs forever.
export function runCompiler(
  command: string,
  args: readonly string[],
  cwd: string,
  env: NodeJS.ProcessEnv,
  token?: vscode.CancellationToken,
  timeoutMs?: number,
): Promise<ExecResult> {
  return new Promise((resolve) => {
    const child = spawn(command, [...args], { cwd, env, detached: POSIX });
    // A compiler that reads stdin sees its end, instead of waiting for input nobody writes.
    child.stdin?.end();
    const stdout = collectOutput(child.stdout);
    const stderr = collectOutput(child.stderr);
    let prefix = "";
    let settled = false;
    let disarm: () => void = () => {};
    const settle = (exitCode: number, timedOut = false): void => {
      if (settled) return;
      settled = true;
      disarm();
      const base = { stdout: stdout(), stderr: `${prefix}${stderr()}`, exitCode };
      resolve(timedOut ? { ...base, timedOut: true } : base);
    };
    disarm = armDeadline(child, token, timeoutMs, (timeoutMessage) => {
      if (timeoutMessage) prefix += timeoutMessage;
      settle(-1, timeoutMessage !== undefined);
    });
    child.on("error", (error) => {
      prefix += `${error.message}\n`;
      settle(-1);
    });
    child.on("close", (code) => settle(code ?? -1));
  });
}
