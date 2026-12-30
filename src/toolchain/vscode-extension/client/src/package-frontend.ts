// The Osprey package frontend wire contract ([PACKAGE-API],
// osprey-packages src/manager/README.md). The frontend binary (`osprey-pkg`, built by
// `osprey build src/manager/cli` in osprey-packages) has no argv builtin, so it reads ONE
// command line from stdin; because that line splits on whitespace, paths with
// spaces can never appear in it — the extension instead spawns with
// `cwd` at the project root and passes `--project .`. The answer is one
// canonical JSON line `{"lines":[…],"status":N}` ([PACKAGE-API] Reports::json)
// followed by the process's final `status: N` line: the editor requires the
// JSON's SEMANTIC status and also rejects process failures.

import { execFile } from "child_process";

/** The `--json` report the frontend prints: reason lines and a status. */
export interface PkgReport {
  readonly status: number;
  readonly lines: readonly string[];
}

function isReportShape(value: any): value is PkgReport {
  return (
    Number.isSafeInteger(value?.status) &&
    value.status >= 0 &&
    Array.isArray(value?.lines) &&
    value.lines.every((line: any) => typeof line === "string")
  );
}

/**
 * The JSON report line in frontend stdout, or undefined when stdout is not
 * one. The trailing `status: N` process line is deliberately NOT the answer:
 * a zero process exit alone cannot prove semantic success.
 */
export function parseFrontendReport(stdout: string): PkgReport | undefined {
  for (const line of stdout.split("\n").reverse()) {
    const trimmed = line.trim();
    if (!trimmed.startsWith("{")) {
      continue;
    }
    try {
      const parsed = JSON.parse(trimmed);
      if (isReportShape(parsed)) {
        return parsed;
      }
    } catch {
      // Not JSON — keep scanning.
    }
  }
  return undefined;
}

/** How the extension launches the frontend: an executable with an argument array, never a shell. */
export interface FrontendSpawnDeps {
  execFile: typeof execFile;
}

/** Why the client could not run, in words the user can act on. */
function launchFailure(
  error: Error & { code?: unknown },
  executable: string,
): Error {
  return error.code === "ENOENT"
    ? new Error(
        `The Osprey package client \`${executable}\` was not found. Install it with \`brew install nimblesite/tap/osprey-pkg\`, or set \`osprey.packages.frontendPath\`.`,
      )
    : new Error(`The Osprey package client failed: ${error.message}`);
}

function completeFrontend(
  executable: string,
  error: Error | null,
  stdout: string,
  stderr: string,
  resolve: (report: PkgReport) => void,
  reject: (reason: Error) => void,
): void {
  const report = parseFrontendReport(stdout);
  // A failed exit that still answered a failing report carries the client's own reason.
  if (error && report && report.status !== 0) {
    resolve(report);
    return;
  }
  if (error) {
    reject(launchFailure(error, executable));
    return;
  }
  if (report) resolve(report);
  else
    reject(
      new Error(
        `The Osprey package frontend did not answer with a JSON report: ${String(stderr || stdout).trim()}`,
      ),
    );
}

/** Return the semantic report; transport/process failures always reject. */
export function runFrontendCommand(
  executable: string,
  command: string,
  cwd: string,
  spawn: FrontendSpawnDeps = { execFile },
): Promise<PkgReport> {
  return new Promise((resolve, reject) => {
    const child = spawn.execFile(
      executable,
      [],
      { cwd, timeout: 120_000, maxBuffer: 16 * 1024 * 1024, windowsHide: true },
      (error, stdout, stderr) =>
        completeFrontend(
          executable,
          error,
          String(stdout),
          String(stderr),
          resolve,
          reject,
        ),
    );
    child?.stdin?.once?.("error", reject);
    child?.stdin?.end(command + "\n", () => undefined);
  });
}
