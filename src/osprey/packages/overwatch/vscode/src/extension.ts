// Paper-thin stateless VS Code extension shell ([OVERWATCH-VSIX-SIGNALS]).
// ALL state, Osprey `Signal<T>` reactivity, keyed projection revisions, LSP config/args/
// documentSelector, CLI scan args, status bar text, tree rows, model presets, MCP config,
// and AI briefs are compiled from pure Osprey into `assets/overwatch-ext.wasm` and
// `assets/overwatch-ui.wasm`. TypeScript ONLY binds VS Code host API handles.

import * as fs from "node:fs";
import * as path from "node:path";
import * as vscode from "vscode";
import { LanguageClient, TransportKind, type LanguageClientOptions, type ServerOptions } from "vscode-languageclient/node";
import { OverwatchDashboard } from "./dashboard";
import {
  execOverwatchScan,
  OverwatchWasmHost,
  type ExtFindingTarget,
  type ExtLspConfig,
  type ExtSettingsInput,
  type ExtTreeRow,
} from "./wasmHost";

function readSettings(): ExtSettingsInput {
  const cfg = vscode.workspace.getConfiguration("overwatch");
  return {
    binaryPath: cfg.get<string>("binaryPath", ""),
    analysisMode: cfg.get<string>("scan.mode", "both"),
    provider: cfg.get<string>("embedding.provider", "local"),
    model: cfg.get<string>("embedding.model", "local-hash-v1"),
    embeddingUrl: cfg.get<string>("embedding.url", ""),
    apiKeyEnv: cfg.get<string>("embedding.apiKeyEnv", ""),
    highThreshold: String(cfg.get<number>("scan.highThreshold", 0.52)),
    reviewThreshold: String(cfg.get<number>("scan.reviewThreshold", 0.42)),
    judgeMode: cfg.get<string>("judge.mode", "off"),
    lspEnabled: cfg.get<boolean>("lsp.enabled", true),
  };
}

function activeWorkspaceRoot(): string {
  return vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? "";
}

function workspaceRelPath(root: string, fsPath: string): string | undefined {
  if (!root) return undefined;
  const rel = path.relative(root, fsPath).replace(/\\/g, "/");
  if (!rel || rel.startsWith("..") || rel.startsWith(".overwatch/") || rel.startsWith(".git/")) {
    return undefined;
  }
  return rel;
}

function toneColor(tone: ExtTreeRow["tone"]): vscode.ThemeColor | undefined {
  if (tone === "error") return new vscode.ThemeColor("errorForeground");
  if (tone === "warning") return new vscode.ThemeColor("editorWarning.foreground");
  if (tone === "good") return new vscode.ThemeColor("testing.iconPassed");
  return undefined;
}

function createWasmTreeProvider(
  host: OverwatchWasmHost,
  key: "findingsTree" | "engineTree",
): vscode.TreeDataProvider<ExtTreeRow> & vscode.Disposable {
  const emitter = new vscode.EventEmitter<void>();
  const unsub = host.subscribe((next, prev) => {
    if (!prev || next.revisions[key] !== prev.revisions[key]) {
      emitter.fire();
    }
  });
  return {
    onDidChangeTreeData: emitter.event,
    getTreeItem(row: ExtTreeRow): vscode.TreeItem {
      const item = new vscode.TreeItem(row.label, vscode.TreeItemCollapsibleState.None);
      item.id = row.id;
      item.description = row.description || undefined;
      if (row.tooltip) item.tooltip = new vscode.MarkdownString(row.tooltip);
      if (row.icon) item.iconPath = new vscode.ThemeIcon(row.icon, toneColor(row.tone));
      if (row.contextValue) item.contextValue = row.contextValue;
      if (row.command) {
        item.command = {
          command: row.command,
          title: row.label,
          arguments: row.findingId ? [row.findingId] : undefined,
        };
      }
      return item;
    },
    getChildren(): ExtTreeRow[] {
      return [...host.state[key]];
    },
    dispose(): void {
      unsub();
      emitter.dispose();
    },
  };
}

function createWasmLspTransport(host: OverwatchWasmHost): vscode.Disposable {
  let client: LanguageClient | undefined;
  let chain: Promise<void> = Promise.resolve();
  let disposed = false;

  const stop = async (): Promise<void> => {
    if (!client) {
      if (!disposed) await host.dispatch("ext:lspStatus", { status: "stopped" });
      return;
    }
    const cur = client;
    client = undefined;
    try {
      await cur.stop();
    } finally {
      if (!disposed) await host.dispatch("ext:lspStatus", { status: "stopped" });
    }
  };

  const reconcile = async (cfg: ExtLspConfig): Promise<void> => {
    if (disposed || !cfg.enabled || !cfg.key) {
      await stop();
      return;
    }
    await stop();
    if (disposed) return;
    await host.dispatch("ext:lspStatus", { status: "starting" });
    const serverOptions: ServerOptions = {
      command: cfg.command,
      args: [...cfg.args],
      transport: TransportKind.stdio,
      options: { cwd: cfg.cwd },
    };
    const clientOptions: LanguageClientOptions = {
      documentSelector: [...cfg.documentSelector],
      initializationOptions: cfg.initializationOptions,
    };
    const next = new LanguageClient("overwatch", "Overwatch Overfitting LSP", serverOptions, clientOptions);
    client = next;
    try {
      await next.start();
      if (!disposed && client === next) await host.dispatch("ext:lspStatus", { status: "running" });
    } catch {
      if (client === next) client = undefined;
      if (!disposed) await host.dispatch("ext:lspStatus", { status: "error" });
    }
  };

  const unsub = host.subscribe((next, prev) => {
    if (!prev || next.revisions.lspConfig !== prev.revisions.lspConfig) {
      const snap = next.lsp;
      chain = chain.then(() => reconcile(snap), () => reconcile(snap));
    }
  });

  return {
    dispose(): void {
      disposed = true;
      unsub();
      chain = chain.then(stop, stop);
    },
  };
}

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  const host = await OverwatchWasmHost.start(context.extensionPath, activeWorkspaceRoot(), readSettings());

  const openLocation = async (filePath: string, line: number): Promise<void> => {
    const uri = vscode.Uri.file(filePath);
    const doc = await vscode.workspace.openTextDocument(uri);
    const editor = await vscode.window.showTextDocument(doc, { preview: false });
    const pos = new vscode.Position(Math.max(0, line - 1), 0);
    editor.selection = new vscode.Selection(pos, pos);
    editor.revealRange(new vscode.Range(pos, pos), vscode.TextEditorRevealType.InCenter);
  };

  const statusItem = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 95);
  statusItem.command = "overwatch.openDashboard";
  const unsubStatus = host.subscribe((next, prev) => {
    if (!prev || next.revisions.statusBar !== prev.revisions.statusBar) {
      statusItem.text = next.statusBar.text;
      statusItem.tooltip = next.statusBar.tooltip;
      statusItem.backgroundColor =
        next.statusBar.tone === "warning"
          ? new vscode.ThemeColor("statusBarItem.warningBackground")
          : next.statusBar.tone === "error"
            ? new vscode.ThemeColor("statusBarItem.errorBackground")
            : undefined;
      statusItem.show();
    }
  });

  const findingsTree = createWasmTreeProvider(host, "findingsTree");
  const engineTree = createWasmTreeProvider(host, "engineTree");
  const lspTransport = createWasmLspTransport(host);
  const dashboard = new OverwatchDashboard(context, host, openLocation);

  const runScan = async (changedFile?: string): Promise<void> => {
    if (!host.state.workspaceRoot) return;
    const st = await host.dispatch("ext:beginScan", changedFile ? { changedFile } : {});
    try {
      const rawJson = await execOverwatchScan(st.binaryPath, st.scanArgs, st.workspaceRoot);
      await host.dispatch(
        "ext:commitReport",
        changedFile ? { ticket: st.activeTicket, clearedFile: changedFile } : { ticket: st.activeTicket },
        rawJson,
      );
    } catch (err) {
      const msg = err instanceof Error ? err.message : String(err);
      const after = await host.dispatch("ext:failScan", { ticket: st.activeTicket, message: msg });
      if (after.phase === "error" && after.activeTicket === st.activeTicket) {
        void vscode.window.showErrorMessage(`Overwatch delta sync failed: ${msg}`);
      }
    }
  };

  const resolveTarget = (item?: ExtTreeRow | string): ExtFindingTarget | undefined => {
    const id = typeof item === "string" ? item : item?.findingId;
    if (id) return host.state.findingTargets.find((t) => t.id === id);
    return host.state.selectedFinding ?? undefined;
  };

  context.subscriptions.push(
    { dispose: () => { unsubStatus(); statusItem.dispose(); host.dispose(); } },
    findingsTree,
    engineTree,
    lspTransport,
    dashboard,
    vscode.workspace.onDidChangeConfiguration(async (e) => {
      if (e.affectsConfiguration("overwatch")) {
        await host.dispatch("ext:settings", readSettings() as Record<string, unknown>);
        void runScan();
      }
    }),
    vscode.workspace.onDidChangeWorkspaceFolders(async () => {
      await host.dispatch("ext:workspace", { workspaceRoot: activeWorkspaceRoot() });
      void runScan();
    }),
    vscode.workspace.onDidChangeTextDocument((e) => {
      const rel = workspaceRelPath(host.state.workspaceRoot, e.document.uri.fsPath);
      if (rel) void host.dispatch("ext:markDirty", { path: rel });
    }),
    vscode.workspace.onDidSaveTextDocument((doc) => {
      const rel = workspaceRelPath(host.state.workspaceRoot, doc.uri.fsPath);
      if (!rel) return;
      void host.dispatch("ext:queueWatch", { path: rel });
      void runScan(rel);
    }),
    vscode.window.registerTreeDataProvider("overwatch.findings", findingsTree),
    vscode.window.registerTreeDataProvider("overwatch.engine", engineTree),
    vscode.commands.registerCommand("overwatch.openDashboard", async (findingId?: string) => {
      const root = host.state.workspaceRoot;
      if (!root) {
        void vscode.window.showInformationMessage("Open a workspace folder to launch Overwatch.");
        return;
      }
      if (typeof findingId === "string" && findingId !== "") {
        await host.dispatch("ext:select", { id: findingId });
      }
      await dashboard.open(root);
    }),
    vscode.commands.registerCommand("overwatch.rescan", () => runScan()),
    vscode.commands.registerCommand("overwatch.pickEmbeddingModel", async () => {
      const chosen = await vscode.window.showQuickPick([...host.state.modelPresets], {
        title: "Overwatch: Select Embedding Model",
        placeHolder: `Current: ${host.state.settings.provider}:${host.state.settings.model}`,
        matchOnDescription: true,
        matchOnDetail: true,
      });
      if (!chosen) return;
      let provider = chosen.provider;
      let model = chosen.model;
      let embeddingUrl = "";
      let apiKeyEnv = "";
      if (chosen.askCustom) {
        const p = await vscode.window.showQuickPick(["local", "ollama", "openai-compat", "gemini"], {
          title: "Step 1/4 — Embedding Provider",
        });
        if (!p) return;
        provider = p;
        const m = await vscode.window.showInputBox({
          title: "Step 2/4 — Embedding Model ID",
          value: host.state.settings.model,
        });
        if (!m?.trim()) return;
        model = m.trim();
        const u = await vscode.window.showInputBox({
          title: "Step 3/4 — Custom Base URL (leave empty for default)",
          value: host.state.settings.embeddingUrl,
        });
        if (u === undefined) return;
        embeddingUrl = u.trim();
        const k = await vscode.window.showInputBox({
          title: "Step 4/4 — API Key Env Var (leave empty for provider default)",
          value: host.state.settings.apiKeyEnv,
        });
        if (k === undefined) return;
        apiKeyEnv = k.trim();
      }
      const cfg = vscode.workspace.getConfiguration("overwatch");
      await cfg.update("embedding.provider", provider, vscode.ConfigurationTarget.Workspace);
      await cfg.update("embedding.model", model, vscode.ConfigurationTarget.Workspace);
      await cfg.update("embedding.url", embeddingUrl, vscode.ConfigurationTarget.Workspace);
      await cfg.update("embedding.apiKeyEnv", apiKeyEnv, vscode.ConfigurationTarget.Workspace);
      await host.dispatch("ext:settings", { provider, model, embeddingUrl, apiKeyEnv });
      await runScan();
    }),
    vscode.commands.registerCommand("overwatch.filterSeverity", async () => {
      const chosen = await vscode.window.showQuickPick(
        [
          { label: "All findings", key: "all" },
          { label: "Likely placeholders only", key: "suspect" },
          { label: "Worth checking only", key: "review" },
        ],
        { title: "Overwatch: Filter Findings" },
      );
      if (chosen) await host.dispatch("ext:filter", { filter: chosen.key });
    }),
    vscode.commands.registerCommand("overwatch.openCode", async (item?: ExtTreeRow) => {
      const target = resolveTarget(item);
      if (target) await openLocation(target.codePath, target.codeLine);
    }),
    vscode.commands.registerCommand("overwatch.openMirroredTest", async (item?: ExtTreeRow) => {
      const target = resolveTarget(item);
      if (target?.test) await openLocation(target.test.path, target.test.line);
    }),
    vscode.commands.registerCommand("overwatch.copyAiBrief", async (item?: ExtTreeRow) => {
      const target = resolveTarget(item);
      if (!target) return;
      await vscode.env.clipboard.writeText(target.aiBrief);
      void vscode.window.showInformationMessage(`Copied anti-overfit brief for \`${target.symbol}\`.`);
    }),
    vscode.commands.registerCommand("overwatch.registerMcp", async () => {
      const root = host.state.workspaceRoot;
      if (!root) return;
      const mcpPath = path.join(root, ".mcp.json");
      let existing: Record<string, unknown> = {};
      if (fs.existsSync(mcpPath)) {
        try {
          existing = JSON.parse(fs.readFileSync(mcpPath, "utf8")) as Record<string, unknown>;
        } catch {
          existing = {};
        }
      }
      const servers = (existing.mcpServers as Record<string, unknown> | undefined) ?? {};
      servers.overwatch = host.state.mcpServer;
      fs.writeFileSync(mcpPath, JSON.stringify({ ...existing, mcpServers: servers }, null, 2) + "\n", "utf8");
      void vscode.window.showInformationMessage("Registered Overwatch MCP server in .mcp.json.");
    }),
  );

  if (host.state.workspaceRoot) {
    void runScan();
  }
}

export function deactivate(): void {
  // Cleaned up via context.subscriptions
}
