// What the extension and its dashboard need from this machine: files of the
// workspace, and scans by the `overwatch` program ([OVERWATCH-VSIX-SIGNALS]).

import { execFile } from "node:child_process";
import * as fs from "node:fs";
import * as path from "node:path";
import { promisify } from "node:util";
import { document as answer, required, type Ask, type Completion } from "../../vscode-extension/client/src/osprey-ui/asks";
import type { Controller } from "./wasmHost";

const run = promisify(execFile);
const MAX_SOURCE = 1024 * 1024;
const MAX_REPORT = 32 * 1024 * 1024;
/** How each message that the program writes beside its report starts. */
const NAMED = "overwatch: ";

const messageOf = (error: unknown): string => (error instanceof Error ? error.message : String(error));

/** `file` as a path in the folder `root` with `/`, or nothing for a file outside. */
export function insideOf(root: string, file: string): string | undefined {
  const relative = path.relative(root, file);
  const outside = relative === "" || relative === ".." || relative.startsWith(`..${path.sep}`) || path.isAbsolute(relative);
  return root === "" || outside ? undefined : relative.split(path.sep).join("/");
}

function sourceOf(root: string, file: string): { path: string; text: string; error: string } {
  try {
    const real = fs.realpathSync(path.resolve(root, file));
    if (insideOf(fs.realpathSync(root), real) === undefined) return { path: file, text: "", error: "The file is outside of the folder." };
    return { path: file, text: fs.readFileSync(real, "utf8").slice(0, MAX_SOURCE), error: "" };
  } catch (error) {
    return { path: file, text: "", error: messageOf(error) };
  }
}

/** Answers a view that asks for source files. It gets none from outside of `root`. */
export function readSources(ask: Ask, root: string): Completion {
  const files = ask.texts(1).map((file) => sourceOf(root, file));
  return {
    ...answer({ files: files.map(({ path: file, error }) => ({ path: file, error })) }),
    slices: [{ key: required(ask, 3, "slice"), text: JSON.stringify({ files }) }],
  };
}

/** The last message in what the program writes beside its report. */
const lastSaid = (text: string): string => (text.split(/^overwatch: /m).at(-1) ?? "").trim();

/** Hears what the program writes in pieces of any size, and passes on each message once its line is whole. */
function eachSaid(tell: (message: string) => void): (piece: string) => void {
  let unfinished = "";
  return (piece) => {
    const lines = (unfinished + piece).split("\n");
    unfinished = lines.pop() ?? "";
    lines.filter((line) => line.startsWith(NAMED)).forEach((line) => tell(line.slice(NAMED.length).trim()));
  };
}

/** Starts the program and returns the report it prints. `tell` hears how far it is. */
async function reportOf(program: string, args: readonly string[], root: string, tell: (progress: string) => void): Promise<string> {
  try {
    const running = run(program, [...args], { cwd: root, maxBuffer: MAX_REPORT, windowsHide: true });
    running.child.stderr?.on("data", eachSaid(tell));
    return (await running).stdout;
  } catch (error) {
    const { code, stdout, stderr } = error as { code?: number | string; stdout?: string; stderr?: string };
    if (code === "ENOENT") throw new Error(`Cannot start ${program}. Set overwatch.binaryPath to the path of the overwatch program.`);
    // A judge that fails ends the program with an error. The report is there and says so.
    if (stdout?.trimStart().startsWith("{")) return stdout;
    throw new Error(lastSaid(stderr ?? "") || messageOf(error));
  }
}

/** A report, or why there is none. */
export type ScanResult = { readonly report: string } | { readonly problem: string };

/** Runs one scan at a time, since they share an index. What is asked for while
 *  one runs is a single scan after it. */
export class Scans {
  private readonly listeners = new Set<(result: ScanResult) => void>();
  private last: Promise<unknown> = Promise.resolve();
  private next: Promise<string> | undefined;
  private everything = false;

  public constructor(private readonly controller: Controller) {}

  /** Calls `listener` with the result of every scan. */
  public subscribe(listener: (result: ScanResult) => void): { dispose(): void } {
    this.listeners.add(listener);
    return { dispose: () => void this.listeners.delete(listener) };
  }

  /** Scans what changed, or the whole folder with `everything`. */
  public start(everything: boolean): Promise<string> {
    this.everything ||= everything;
    this.next ??= this.last.then(() => {
      const result = this.scan(this.everything);
      this.everything = false;
      this.next = undefined;
      this.last = result.catch(() => undefined);
      return result;
    });
    return this.next;
  }

  private async scan(all: boolean): Promise<string> {
    const { activeTicket: ticket, binaryPath, scanArgs, workspaceRoot } = await this.controller.dispatch("ext:beginScan", { all });
    try {
      const report = await reportOf(binaryPath, scanArgs, workspaceRoot, (message) => void this.controller.dispatch("ext:progress", { ticket, message }).catch(() => undefined));
      await this.controller.dispatch("ext:commitReport", { ticket }, report);
      this.tell({ report });
      return report;
    } catch (error) {
      const problem = messageOf(error);
      await this.controller.dispatch("ext:failScan", { ticket, message: problem });
      this.tell({ problem });
      throw error;
    }
  }

  private tell(result: ScanResult): void {
    for (const listener of this.listeners) listener(result);
  }
}

/** Keeps the latest result until the dashboard asks for the next one. */
export class Mailbox {
  private unread: ScanResult | undefined;
  private reader: ((result: ScanResult | undefined) => void) | undefined;

  public deliver(result: ScanResult): void {
    const reader = this.reader;
    this.reader = undefined;
    if (reader === undefined) this.unread = result;
    else reader(result);
  }

  /** The next result, or nothing once the mailbox is closed. */
  public next(): Promise<ScanResult | undefined> {
    const waiting = this.take();
    return waiting === undefined ? new Promise((resolve) => { this.reader = resolve; }) : Promise.resolve(waiting);
  }

  /** Takes out the result that nobody asked for yet. */
  public take(): ScanResult | undefined {
    const waiting = this.unread;
    this.unread = undefined;
    return waiting;
  }

  public close(): void {
    this.reader?.(undefined);
    this.reader = undefined;
  }
}

/** Puts `text` where the view that sent `ask` looks for it. */
export function handOver(ask: Ask, text: string): Completion {
  return { ...answer({ ok: true }), slices: [{ key: ask.text(6), text }] };
}

/** Answers the two requests of the dashboard that end in a report. */
export async function reportFor(ask: Ask, scans: Scans, mailbox: Mailbox): Promise<Completion> {
  if (ask.text(2) === "scan") {
    const report = await scans.start(true);
    mailbox.take();
    return handOver(ask, report);
  }
  const result = await mailbox.next();
  if (result !== undefined && "problem" in result) throw new Error(result.problem);
  return handOver(ask, result?.report ?? "");
}
