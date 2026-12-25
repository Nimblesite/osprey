// Paper-thin stateless TypeScript host bridge for `assets/overwatch-ext.wasm`.
// ZERO application state, ZERO signal runtime, ZERO LSP/CLI/tree/brief logic in TS:
// every reactive slice (`Signal<T>`), keyed revision (`statusBar`, `findingsTree`,
// `engineTree`, `lspConfig`), scan-ticket race guard, dirty-file projection, model
// preset, CLI arg list, and AI brief is computed by pure Osprey compiled to WASM.

import { execFile } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { promisify } from "node:util";
import { readAsks, sliceWrites } from "../../vscode-extension/client/src/osprey-ui/asks";
import { compileWasi } from "../../vscode-extension/client/src/osprey-ui/wasi";
import { startNativeRuntime, type FrameResult, type NativeRuntime } from "../../vscode-extension/client/src/osprey-ui/wasi-runner";
import { EVENT } from "../../vscode-extension/client/src/osprey-ui/webview/events";

const execFileAsync = promisify(execFile);

export interface ExtSettingsInput {
  readonly binaryPath?: string;
  readonly analysisMode?: string;
  readonly provider?: string;
  readonly model?: string;
  readonly embeddingUrl?: string;
  readonly apiKeyEnv?: string;
  readonly highThreshold?: string;
  readonly reviewThreshold?: string;
  readonly judgeMode?: string;
  readonly lspEnabled?: boolean;
}

export interface ExtTreeRow {
  readonly id: string;
  readonly label: string;
  readonly description: string;
  readonly tooltip: string;
  readonly icon: string;
  readonly tone: "none" | "good" | "warning" | "error";
  readonly contextValue: string;
  readonly command: string;
  readonly findingId: string;
}

export interface ExtStatusBar {
  readonly text: string;
  readonly tooltip: string;
  readonly tone: "none" | "warning" | "error";
}

export interface ExtLspConfig {
  readonly enabled: boolean;
  readonly key: string;
  readonly command: string;
  readonly args: readonly string[];
  readonly cwd: string;
  readonly documentSelector: readonly { readonly scheme: string; readonly language: string }[];
  readonly initializationOptions: {
    readonly embeddingProvider: string;
    readonly embeddingModel: string;
    readonly embeddingUrl: string;
    readonly apiKeyEnv: string;
  };
}

export interface ExtModelPreset {
  readonly label: string;
  readonly description: string;
  readonly detail: string;
  readonly provider: string;
  readonly model: string;
  readonly askCustom: boolean;
}

export interface ExtFindingTarget {
  readonly id: string;
  readonly symbol: string;
  readonly codePath: string;
  readonly codeLine: number;
  readonly test: { readonly path: string; readonly line: number } | null;
  readonly aiBrief: string;
}

export interface ExtStateSnapshot {
  readonly workspaceRoot: string;
  readonly binaryPath: string;
  readonly filter: string;
  readonly selectedFindingId: string;
  readonly phase: string;
  readonly errorMessage: string;
  readonly activeTicket: number;
  readonly revision: number;
  readonly lspStatus: string;
  readonly dashboardOpen: boolean;
  readonly pendingWatchFile: string;
  readonly dirtyCount: number;
  readonly findingsCount: number;
  readonly revisions: {
    readonly statusBar: number;
    readonly findingsTree: number;
    readonly engineTree: number;
    readonly lspConfig: number;
  };
  readonly settings: Required<ExtSettingsInput>;
  readonly statusBar: ExtStatusBar;
  readonly findingsTree: readonly ExtTreeRow[];
  readonly engineTree: readonly ExtTreeRow[];
  readonly lsp: ExtLspConfig;
  readonly modelPresets: readonly ExtModelPreset[];
  readonly scanArgs: readonly string[];
  readonly selectedFinding: ExtFindingTarget | null;
  readonly findingTargets: readonly ExtFindingTarget[];
  readonly lastBrief: string;
  readonly mcpServer: { readonly command: string; readonly args: readonly string[] };
}

export type StateListener = (next: ExtStateSnapshot, prev: ExtStateSnapshot | undefined) => void;

export function resolveBundledBinary(extensionPath: string): string {
  const exe = process.platform === "win32" ? "overwatch.exe" : "overwatch";
  const bundled = path.join(extensionPath, "bin", exe);
  if (fs.existsSync(bundled)) return bundled;
  const repoLocal = path.resolve(extensionPath, "../../../../../target", exe);
  if (fs.existsSync(repoLocal)) return repoLocal;
  return exe;
}

export async function execOverwatchScan(
  binaryPath: string,
  args: readonly string[],
  cwd: string,
): Promise<string> {
  try {
    const { stdout } = await execFileAsync(binaryPath, [...args], {
      cwd,
      maxBuffer: 32 * 1024 * 1024,
      env: process.env,
    });
    return stdout;
  } catch (err) {
    const e = err as { code?: number; stdout?: string; stderr?: string; message?: string };
    // Exit codes 0 (clean), 1 (suspects), and 2 (overfitted) all emit valid JSON on stdout.
    if (e.stdout && e.stdout.trim().startsWith("{")) {
      return e.stdout;
    }
    throw new Error(e.stderr?.trim() || e.message || String(err));
  }
}

function extractExtState(result: FrameResult): ExtStateSnapshot | undefined {
  const asks = readAsks(result.runs.asks, result.runs.text);
  const writes = sliceWrites(asks);
  for (let i = writes.length - 1; i >= 0; i -= 1) {
    const w = writes[i];
    if (w && w.key === "ext_state" && w.text.trim() !== "") {
      return JSON.parse(w.text) as ExtStateSnapshot;
    }
  }
  return undefined;
}

/** Stateless bridge to the live compiled Osprey WASM extension controller (`assets/overwatch-ext.wasm`). */
export class OverwatchWasmHost {
  private readonly runtime: NativeRuntime;
  private readonly ac: AbortController;
  private readonly listeners = new Set<StateListener>();
  private chain: Promise<ExtStateSnapshot> = Promise.resolve({} as ExtStateSnapshot);
  private current: ExtStateSnapshot;
  private disposed = false;

  private constructor(runtime: NativeRuntime, ac: AbortController, initial: ExtStateSnapshot) {
    this.runtime = runtime;
    this.ac = ac;
    this.current = initial;
    this.chain = Promise.resolve(initial);
  }

  public static async start(
    extensionPath: string,
    workspaceRoot: string,
    settings?: ExtSettingsInput,
    wasmPathOverride?: string,
  ): Promise<OverwatchWasmHost> {
    const wasmPath = wasmPathOverride || path.join(extensionPath, "assets", "overwatch-ext.wasm");
    const bundledBinary = resolveBundledBinary(extensionPath);
    const mod = await compileWasi(fs.readFileSync(wasmPath));
    const ac = new AbortController();
    const runtime = startNativeRuntime(mod, ac.signal);
    const opened = await runtime.open({
      now: Math.floor(Date.now() / 1000),
      offset: -new Date().getTimezoneOffset() * 60,
      platform: "vscode",
      home: os.homedir(),
      dark: true,
      arguments: ["--ext", extensionPath, "--root", workspaceRoot, "--bin", bundledBinary],
    });
    const first = extractExtState(opened);
    if (!first) {
      runtime.dispose();
      throw new Error("overwatch-ext.wasm did not emit initial ext_state slice");
    }
    const host = new OverwatchWasmHost(runtime, ac, first);
    if (settings) {
      await host.dispatch("ext:init", { extensionPath, workspaceRoot, bundledBinary, settings });
    }
    return host;
  }

  public get state(): ExtStateSnapshot {
    return this.current;
  }

  public subscribe(listener: StateListener): () => void {
    this.listeners.add(listener);
    listener(this.current, undefined);
    return () => {
      this.listeners.delete(listener);
    };
  }

  public dispatch(
    eventName: string,
    detail: Record<string, unknown> = {},
    payloadSlice?: string,
  ): Promise<ExtStateSnapshot> {
    if (this.disposed) return Promise.resolve(this.current);
    const next = this.chain.then(async () => {
      if (this.disposed) return this.current;
      if (payloadSlice !== undefined) {
        this.runtime.hold("payload", payloadSlice);
      }
      const res = await this.runtime.event({
        kind: EVENT.completed,
        ordinal: 0,
        words: eventName,
        detail: JSON.stringify(detail),
        x: 0,
        y: 0,
        down: true,
        shift: false,
      });
      const parsed = extractExtState(res);
      if (parsed) {
        const prev = this.current;
        this.current = parsed;
        for (const fn of this.listeners) {
          fn(parsed, prev);
        }
      }
      return this.current;
    });
    this.chain = next.catch(() => this.current);
    return next;
  }

  public dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    this.listeners.clear();
    this.runtime.dispose();
    this.ac.abort();
  }
}
