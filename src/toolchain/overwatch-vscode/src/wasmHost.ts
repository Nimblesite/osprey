// Runs the controller of the extension, `assets/overwatch-ext.wasm`, which is
// compiled from Osprey ([OVERWATCH-VSIX-SIGNALS]). Events go in and its whole
// state comes out. Nothing is decided here.

import { existsSync, readFileSync } from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { readAsks, sliceWrites } from "../../vscode-extension/client/src/osprey-ui/asks";
import { compileWasi } from "../../vscode-extension/client/src/osprey-ui/wasi";
import { startNativeRuntime, type FrameResult, type NativeRuntime, type OpenOptions } from "../../vscode-extension/client/src/osprey-ui/wasi-runner";
import { EVENT } from "../../vscode-extension/client/src/osprey-ui/webview/events";

export interface ExtTreeRow {
  readonly id: string;
  readonly label: string;
  readonly description: string;
  readonly tooltip: string;
  readonly icon: string;
  readonly tone: "none" | "good" | "warning" | "error";
  readonly command: string;
  readonly kind: "finding" | "note";
}

export interface ExtStatusBar {
  readonly text: string;
  readonly tooltip: string;
  readonly tone: "none" | "warning" | "error";
}

export interface ExtLspConfig {
  readonly enabled: boolean;
  readonly command: string;
  readonly args: readonly string[];
  readonly cwd: string;
  readonly documentSelector: readonly { readonly scheme: string; readonly language: string }[];
  readonly initializationOptions: Readonly<Record<string, string>>;
}

export interface ExtFindingTarget {
  readonly id: string;
  readonly symbol: string;
  readonly codePath: string;
  readonly codeLine: number;
  readonly test: { readonly path: string; readonly line: number } | null;
  readonly aiBrief: string;
}

/** The settings by their names in the editor, without `overwatch.` in front. */
export type ExtSettings = Readonly<Record<string, string | boolean>>;

/** The state as `Controller::encodeState` writes it. */
export interface ExtState {
  readonly workspaceRoot: string;
  readonly binaryPath: string;
  readonly scanArgs: readonly string[];
  readonly phase: "idle" | "scanning" | "ready" | "error";
  readonly errorMessage: string;
  readonly activeTicket: number;
  readonly revision: number;
  readonly waiting: number;
  readonly mcpServer: { readonly command: string; readonly args: readonly string[] };
  readonly selectedFindingId: string | null;
  readonly findingTargets: readonly ExtFindingTarget[];
  readonly revisions: Readonly<Record<"statusBar" | "findingsTree" | "engineTree" | "lspConfig", number>>;
  readonly settings: ExtSettings;
  readonly statusBar: ExtStatusBar;
  readonly findingsTree: readonly ExtTreeRow[];
  readonly engineTree: readonly ExtTreeRow[];
  readonly lsp: ExtLspConfig;
  readonly judges: readonly { readonly label: string; readonly detail: string; readonly settings: Readonly<Record<string, string>> }[];
  readonly filters: readonly { readonly label: string; readonly filter: string }[];
}

export type StateListener = (next: ExtState, before: ExtState | undefined) => void;

/** The program that came with the extension, or else the one on the PATH. */
export function bundledProgram(extensionPath: string): string {
  const name = process.platform === "win32" ? "overwatch.exe" : "overwatch";
  const bundled = path.join(extensionPath, "bin", name);
  return existsSync(bundled) ? bundled : name;
}

/** What a view or controller compiled from Osprey learns when it starts. */
export function openOptions(dark: boolean, given: readonly string[]): OpenOptions {
  return {
    platform: "vscode",
    now: Math.floor(Date.now() / 1000),
    offset: -new Date().getTimezoneOffset() * 60,
    home: os.homedir(),
    arguments: [...given],
    dark,
  };
}

function stateIn(result: FrameResult): ExtState | undefined {
  const written = sliceWrites(readAsks(result.runs.asks, result.runs.text)).filter((write) => write.key === "ext_state");
  const last = written.at(-1);
  return last === undefined ? undefined : (JSON.parse(last.text) as ExtState);
}

/** The running controller. Events are handled one after the other. */
export class Controller {
  private readonly listeners = new Set<StateListener>();
  private last: Promise<unknown> = Promise.resolve();
  private disposed = false;

  private constructor(
    private readonly runtime: NativeRuntime,
    private readonly stop: AbortController,
    private current: ExtState,
  ) {}

  public static async start(extensionPath: string, workspaceRoot: string): Promise<Controller> {
    const compiled = await compileWasi(readFileSync(path.join(extensionPath, "assets", "overwatch-ext.wasm")));
    const stop = new AbortController();
    const runtime = startNativeRuntime(compiled, stop.signal);
    const opened = await runtime.open(openOptions(true, ["--root", workspaceRoot, "--bin", bundledProgram(extensionPath)]));
    const first = stateIn(opened);
    if (first === undefined) {
      runtime.dispose();
      throw new Error("The controller of the extension did not start.");
    }
    return new Controller(runtime, stop, first);
  }

  public get state(): ExtState {
    return this.current;
  }

  /** Calls `listener` now and after every event. */
  public subscribe(listener: StateListener): { dispose(): void } {
    this.listeners.add(listener);
    listener(this.current, undefined);
    return { dispose: () => void this.listeners.delete(listener) };
  }

  /** Hands an event to the controller, and `payload` with it. */
  public dispatch(name: string, detail: Readonly<Record<string, unknown>> = {}, payload?: string): Promise<ExtState> {
    const next = this.last.then(() => this.handle(name, detail, payload));
    this.last = next.catch(() => undefined);
    return next;
  }

  private async handle(name: string, detail: Readonly<Record<string, unknown>>, payload?: string): Promise<ExtState> {
    if (this.disposed) return this.current;
    if (payload !== undefined) this.runtime.hold("payload", payload);
    const event = { kind: EVENT.completed, ordinal: 0, words: name, detail: JSON.stringify(detail), x: 0, y: 0, down: true, shift: false };
    const next = stateIn(await this.runtime.event(event));
    if (next !== undefined) {
      const before = this.current;
      this.current = next;
      for (const listener of this.listeners) listener(next, before);
    }
    return this.current;
  }

  public dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    this.listeners.clear();
    this.runtime.dispose();
    this.stop.abort();
  }
}
