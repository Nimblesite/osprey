// Paper-thin VS Code WebviewPanel adapter for compiled `assets/overwatch-ui.wasm`
// wired to compiled `assets/overwatch-ext.wasm` via `OverwatchWasmHost`.
// Zero local application state, zero TS signal runtime, zero CLI arg construction.

import { randomBytes } from "node:crypto";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import * as vscode from "vscode";
import { document as askDoc, type Ask, type Completion } from "../../vscode-extension/client/src/osprey-ui/asks";
import { renderWorkspace } from "../../vscode-extension/client/src/osprey-ui/render";
import { createWorkspaceSession, type WorkspaceSession } from "../../vscode-extension/client/src/osprey-ui/session";
import { compileWasi } from "../../vscode-extension/client/src/osprey-ui/wasi";
import { startNativeRuntime } from "../../vscode-extension/client/src/osprey-ui/wasi-runner";
import { workspaceHtml } from "../../vscode-extension/client/src/osprey-ui/webview-html";
import { handleReadTextsAsk, handleScanOrWatchOp, hostArgsMap, isIgnoredRel } from "./hostBridge";
import { type OverwatchWasmHost } from "./wasmHost";

function isDarkTheme(): boolean {
  const kind = vscode.window.activeColorTheme.kind;
  return kind !== vscode.ColorThemeKind.Light && kind !== vscode.ColorThemeKind.HighContrastLight;
}

export class OverwatchDashboard implements vscode.Disposable {
  private panel: vscode.WebviewPanel | undefined;
  private session: WorkspaceSession | undefined;
  private compiledModule: Promise<WebAssembly.Module> | undefined;
  private abortController: AbortController | undefined;
  private watcherDisposables: vscode.Disposable[] = [];
  private pendingWatchResolve: ((changedRel: string) => void) | undefined;
  private debounceTimer: NodeJS.Timeout | undefined;
  private unsubscribeHost: (() => void) | undefined;

  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly host: OverwatchWasmHost,
    private readonly openLocationInEditor: (filePath: string, line: number) => Promise<void>,
  ) {}

  public notifyFileChanged(workspaceRoot: string, fsPath: string): void {
    const rel = path.relative(workspaceRoot, fsPath).replace(/\\/g, "/");
    if (rel.startsWith("..") || isIgnoredRel(rel)) return;
    if (this.debounceTimer) clearTimeout(this.debounceTimer);
    this.debounceTimer = setTimeout(() => {
      void this.host.dispatch("ext:queueWatch", { path: rel });
    }, 100);
  }

  public async open(workspaceRoot: string): Promise<void> {
    if (this.panel) {
      this.panel.reveal(vscode.ViewColumn.One);
      return;
    }

    const wasmPath = path.join(this.context.extensionPath, "assets", "overwatch-ui.wasm");
    const cssPath = path.join(this.context.extensionPath, "assets", "overwatch.css");
    if (!this.compiledModule) {
      this.compiledModule = compileWasi(fs.readFileSync(wasmPath));
    }
    const module = await this.compiledModule;

    const panel = vscode.window.createWebviewPanel("overwatch.dashboard", "Overwatch — Overfitting Radar", vscode.ViewColumn.One, {
      enableScripts: true,
      retainContextWhenHidden: true,
      localResourceRoots: [
        vscode.Uri.file(path.join(this.context.extensionPath, "out")),
        vscode.Uri.file(path.join(this.context.extensionPath, "assets")),
        vscode.Uri.file(path.join(this.context.extensionPath, "media")),
      ],
    });
    panel.iconPath = vscode.Uri.file(path.join(this.context.extensionPath, "media", "overwatch-activity.svg"));
    this.panel = panel;
    await this.host.dispatch("ext:dashboardOpen", { open: true });

    // Wake any parked WASM `watchDelta` capability when `overwatch-ext.wasm` queues a file delta.
    this.unsubscribeHost = this.host.subscribe((next) => {
      if (next.pendingWatchFile && this.pendingWatchResolve) {
        const consumed = next.pendingWatchFile;
        const resolve = this.pendingWatchResolve;
        this.pendingWatchResolve = undefined;
        void this.host.dispatch("ext:consumeWatch");
        resolve(consumed);
      }
    });

    const watcher = vscode.workspace.createFileSystemWatcher(new vscode.RelativePattern(workspaceRoot, "**/*"));
    this.watcherDisposables = [
      watcher,
      watcher.onDidChange((uri) => this.notifyFileChanged(workspaceRoot, uri.fsPath)),
      watcher.onDidCreate((uri) => this.notifyFileChanged(workspaceRoot, uri.fsPath)),
      watcher.onDidDelete((uri) => this.notifyFileChanged(workspaceRoot, uri.fsPath)),
      vscode.workspace.onDidSaveTextDocument((doc) => this.notifyFileChanged(workspaceRoot, doc.uri.fsPath)),
    ];

    const ac = new AbortController();
    this.abortController = ac;
    const settings = this.host.state.settings;

    const session = createWorkspaceSession({
      runtime: startNativeRuntime(module, ac.signal),
      send: (message) => {
        void panel.webview.postMessage(message);
      },
      execute: async (ask) => this.executeCapability(ask, workspaceRoot),
      draw: (frame, regions, slices) =>
        renderWorkspace({
          regions,
          slices,
          theme: frame.theme,
          brand: false,
          loadingText: "Indexing workspace with Overwatch…",
        }),
      report: (error) => {
        void vscode.window.showErrorMessage(`Overwatch UI: ${error.message}`);
      },
    });
    this.session = session;

    const scriptUri = panel.webview.asWebviewUri(vscode.Uri.file(path.join(this.context.extensionPath, "out", "webview.js"))).toString();
    const stylesheetUri = fs.existsSync(cssPath)
      ? panel.webview.asWebviewUri(vscode.Uri.file(cssPath)).toString()
      : undefined;

    panel.webview.html = workspaceHtml({
      nonce: randomBytes(18).toString("base64"),
      assetUri: "",
      scriptUri,
      cspSource: panel.webview.cspSource,
      loadingText: "Starting Overwatch Osprey Native engine…",
      stylesheetUri,
    });

    const launchArgs = [
      "--root",
      workspaceRoot,
      "--provider",
      settings.provider,
      "--model",
      settings.model,
      "--url",
      settings.embeddingUrl,
      "--api-key-env",
      settings.apiKeyEnv,
    ];

    panel.webview.onDidReceiveMessage((raw) => {
      if (typeof raw === "object" && raw !== null && (raw as Record<string, unknown>).type === "ready") {
        void session.start({
          platform: "vscode",
          now: Math.floor(Date.now() / 1000),
          offset: -new Date().getTimezoneOffset() * 60,
          home: os.homedir(),
          arguments: launchArgs,
          dark: isDarkTheme(),
        });
        return;
      }
      session.message(raw);
    });

    panel.onDidDispose(() => {
      this.dispose();
    });
  }

  private async executeCapability(ask: Ask, workspaceRoot: string): Promise<Completion> {
    if (ask.kind === "read-texts") {
      return handleReadTextsAsk(ask, workspaceRoot);
    }

    if (ask.kind === "host-call") {
      const op = ask.text(2);
      const args = hostArgsMap(ask);
      const sliceKey = ask.text(6);

      if (op === "scan" || op === "watchDelta") {
        return handleScanOrWatchOp({
          op,
          args,
          sliceKey,
          fallbackRoot: workspaceRoot,
          host: this.host,
          setPendingWatchResolve: (resolve) => {
            this.pendingWatchResolve = resolve;
          },
        });
      }

      if (op === "openLocation") {
        const targetPath = args.get("path") ?? "";
        const targetLine = Math.max(1, Number(args.get("line") ?? "1"));
        await this.openLocationInEditor(targetPath, targetLine);
        return askDoc({ opened: true });
      }

      if (op === "copyBrief") {
        const text = args.get("text") ?? "";
        await vscode.env.clipboard.writeText(text);
        void vscode.window.showInformationMessage("Copied Overwatch anti-overfit brief to clipboard.");
        return askDoc({ copied: true });
      }
    }

    throw new Error(`Unsupported Overwatch capability: ${ask.kind}`);
  }

  public dispose(): void {
    if (this.debounceTimer) clearTimeout(this.debounceTimer);
    this.debounceTimer = undefined;
    if (this.unsubscribeHost) {
      this.unsubscribeHost();
      this.unsubscribeHost = undefined;
    }
    if (this.pendingWatchResolve) {
      this.pendingWatchResolve("");
      this.pendingWatchResolve = undefined;
    }
    for (const d of this.watcherDisposables) d.dispose();
    this.watcherDisposables = [];
    this.session?.dispose();
    this.abortController?.abort();
    this.session = undefined;
    this.abortController = undefined;
    this.panel = undefined;
    void this.host.dispatch("ext:dashboardOpen", { open: false });
  }
}
