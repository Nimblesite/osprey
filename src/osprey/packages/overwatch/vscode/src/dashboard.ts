import { randomBytes } from "node:crypto";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import * as vscode from "vscode";
import { document as askDoc, required, type Ask, type Completion } from "./osprey-ui/asks";
import { renderWorkspace } from "./osprey-ui/render";
import { createWorkspaceSession, type WorkspaceSession } from "./osprey-ui/session";
import { compileWasi } from "./osprey-ui/wasi";
import { startNativeRuntime } from "./osprey-ui/wasi-runner";
import { workspaceHtml } from "./osprey-ui/webview-html";
import { runOverwatchScan, type OverwatchReport, type OverwatchSettings } from "./types";

const MAX_TEXT = 4 * 1024 * 1024;

function isDarkTheme(): boolean {
  const kind = vscode.window.activeColorTheme.kind;
  return kind !== vscode.ColorThemeKind.Light && kind !== vscode.ColorThemeKind.HighContrastLight;
}

function safeReadWorkspaceFile(workspaceRoot: string, filePath: string): { path: string; text: string; error: string } {
  try {
    const resolvedRoot = fs.realpathSync(workspaceRoot);
    const candidate = path.isAbsolute(filePath) ? filePath : path.join(resolvedRoot, filePath);
    const resolved = fs.realpathSync(candidate);
    if (!resolved.startsWith(resolvedRoot + path.sep) && resolved !== resolvedRoot) {
      return { path: filePath, text: "", error: "Path escapes workspace root" };
    }
    const text = fs.readFileSync(resolved, "utf8");
    return { path: filePath, text: text.slice(0, MAX_TEXT), error: "" };
  } catch (err) {
    return { path: filePath, text: "", error: err instanceof Error ? err.message : String(err) };
  }
}

function hostArgsMap(ask: Ask): Map<string, string> {
  const out = new Map<string, string>();
  const flat = ask.texts(3);
  for (let i = 0; i + 1 < flat.length; i += 2) {
    out.set(flat[i] ?? "", flat[i + 1] ?? "");
  }
  return out;
}

export class OverwatchDashboard {
  private panel: vscode.WebviewPanel | undefined;
  private session: WorkspaceSession | undefined;
  private compiledModule: Promise<WebAssembly.Module> | undefined;
  private abortController: AbortController | undefined;
  private watcherDisposables: vscode.Disposable[] = [];
  private pendingWatchResolve: ((changedRel: string) => void) | undefined;
  private debounceTimer: NodeJS.Timeout | undefined;
  private queuedChangedRel: string | undefined;

  constructor(
    private readonly context: vscode.ExtensionContext,
    private readonly getBinary: () => string,
    private readonly getSettings: () => OverwatchSettings,
    private readonly onReportUpdated: (report: OverwatchReport) => void,
    private readonly openLocationInEditor: (filePath: string, line: number) => Promise<void>,
  ) {}

  private isIgnoredRel(rel: string): boolean {
    const norm = rel.replace(/\\/g, "/");
    return (
      norm === "" ||
      norm.startsWith(".git/") ||
      norm.startsWith(".overwatch/") ||
      norm.startsWith("target/") ||
      norm.startsWith("node_modules/") ||
      norm.includes("/.git/") ||
      norm.includes("/.overwatch/") ||
      norm.includes("/node_modules/")
    );
  }

  public notifyFileChanged(workspaceRoot: string, fsPath: string): void {
    const rel = path.relative(workspaceRoot, fsPath).replace(/\\/g, "/");
    if (rel.startsWith("..") || this.isIgnoredRel(rel)) return;
    this.queuedChangedRel = rel;
    if (this.debounceTimer) clearTimeout(this.debounceTimer);
    this.debounceTimer = setTimeout(() => {
      const target = this.queuedChangedRel;
      this.queuedChangedRel = undefined;
      if (target && this.pendingWatchResolve) {
        const resolve = this.pendingWatchResolve;
        this.pendingWatchResolve = undefined;
        resolve(target);
      }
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
    const settings = this.getSettings();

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
      const sliceKey = required(ask, 3, "slice");
      const files = ask.texts(1).map((p) => safeReadWorkspaceFile(workspaceRoot, p));
      return {
        ...askDoc({ files: files.map(({ path: p, error }) => ({ path: p, error })) }),
        slices: [{ key: sliceKey, text: JSON.stringify({ files }) }],
      };
    }

    if (ask.kind === "host-call") {
      const op = ask.text(2);
      const args = hostArgsMap(ask);
      const sliceKey = ask.text(6);

      if (op === "scan") {
        const current = this.getSettings();
        const scanSettings: OverwatchSettings = {
          ...current,
          analysisMode: args.get("mode") || current.analysisMode || "both",
          provider: args.get("provider") || current.provider,
          model: args.get("model") || current.model,
          embeddingUrl: args.get("embeddingUrl") ?? current.embeddingUrl,
          apiKeyEnv: args.get("apiKeyEnv") ?? current.apiKeyEnv,
          highThreshold: Number(args.get("highThreshold")) || current.highThreshold,
          reviewThreshold: Number(args.get("reviewThreshold")) || current.reviewThreshold,
          judgeMode: args.get("judgeMode") || current.judgeMode,
        };
        const root = args.get("root") || workspaceRoot;
        const { report, rawJson } = await runOverwatchScan(this.getBinary(), root, scanSettings);
        this.onReportUpdated(report);
        return {
          ...askDoc({ ok: true }),
          slices: [{ key: sliceKey || "report", text: rawJson }],
        };
      }

      if (op === "watchDelta") {
        const current = this.getSettings();
        const scanSettings: OverwatchSettings = {
          ...current,
          analysisMode: args.get("mode") || current.analysisMode || "both",
          provider: args.get("provider") || current.provider,
          model: args.get("model") || current.model,
          embeddingUrl: args.get("embeddingUrl") ?? current.embeddingUrl,
          apiKeyEnv: args.get("apiKeyEnv") ?? current.apiKeyEnv,
          highThreshold: Number(args.get("highThreshold")) || current.highThreshold,
          reviewThreshold: Number(args.get("reviewThreshold")) || current.reviewThreshold,
          judgeMode: args.get("judgeMode") || current.judgeMode,
        };
        const root = args.get("root") || workspaceRoot;
        const changedRel = await new Promise<string>((resolve) => {
          if (this.queuedChangedRel) {
            const rel = this.queuedChangedRel;
            this.queuedChangedRel = undefined;
            resolve(rel);
            return;
          }
          this.pendingWatchResolve = resolve;
        });
        if (!changedRel) {
          return { ...askDoc({ ok: true }), slices: [{ key: sliceKey || "watch", text: "" }] };
        }
        const { report, rawJson } = await runOverwatchScan(this.getBinary(), root, scanSettings, changedRel);
        this.onReportUpdated(report);
        return {
          ...askDoc({ ok: true, changedRel }),
          slices: [{ key: sliceKey || "watch", text: rawJson }],
        };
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
  }
}
