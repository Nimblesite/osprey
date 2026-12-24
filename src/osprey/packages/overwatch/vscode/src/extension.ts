import * as fs from "node:fs";
import * as path from "node:path";
import * as vscode from "vscode";
import { OverwatchDashboard } from "./dashboard";
import { EngineTreeProvider, FindingsTreeProvider, type FindingTreeItem, type SeverityFilter } from "./findingsTree";
import { OverwatchLspManager } from "./lspClient";
import { pickEmbeddingModel } from "./modelPicker";
import {
  buildAntiOverfitBrief,
  resolveBinary,
  runOverwatchScan,
  type OverwatchFinding,
  type OverwatchReport,
  type OverwatchSettings,
} from "./types";

function readSettings(): OverwatchSettings {
  const cfg = vscode.workspace.getConfiguration("overwatch");
  return {
    binaryPath: cfg.get<string>("binaryPath", ""),
    analysisMode: cfg.get<string>("scan.mode", "both"),
    provider: cfg.get<string>("embedding.provider", "local"),
    model: cfg.get<string>("embedding.model", "local-hash-v1"),
    embeddingUrl: cfg.get<string>("embedding.url", ""),
    apiKeyEnv: cfg.get<string>("embedding.apiKeyEnv", ""),
    highThreshold: cfg.get<number>("scan.highThreshold", 0.52),
    reviewThreshold: cfg.get<number>("scan.reviewThreshold", 0.42),
    judgeMode: cfg.get<string>("judge.mode", "off"),
    lspEnabled: cfg.get<boolean>("lsp.enabled", true),
  };
}

function activeWorkspaceRoot(): string | undefined {
  return vscode.workspace.workspaceFolders?.[0]?.uri.fsPath;
}

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  const findingsTree = new FindingsTreeProvider();
  const engineTree = new EngineTreeProvider();
  const lspManager = new OverwatchLspManager();
  let lastReport: OverwatchReport | undefined;

  const statusBar = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 95);
  statusBar.command = "overwatch.openDashboard";
  statusBar.tooltip = "Overwatch — Click to open Osprey Native Overfitting Radar";
  statusBar.show();

  const updateChrome = (settings: OverwatchSettings, report: OverwatchReport | undefined): void => {
    lastReport = report;
    findingsTree.setReport(report);
    engineTree.update(settings, report);
    if (!report) {
      statusBar.text = `$(shield) Overwatch · ${settings.model}`;
      statusBar.backgroundColor = undefined;
      return;
    }
    const count = report.findings.length;
    if (count === 0) {
      statusBar.text = `$(shield) Overwatch: Clean · ${report.embeddingModel}`;
      statusBar.backgroundColor = undefined;
    } else {
      statusBar.text = `$(warning) Overwatch: ${count} overfit${count === 1 ? "" : "s"} · ${report.embeddingModel}`;
      statusBar.backgroundColor = new vscode.ThemeColor("statusBarItem.warningBackground");
    }
  };

  const openLocation = async (filePath: string, line: number): Promise<void> => {
    const uri = vscode.Uri.file(filePath);
    const doc = await vscode.workspace.openTextDocument(uri);
    const editor = await vscode.window.showTextDocument(doc, { preview: false });
    const pos = new vscode.Position(Math.max(0, line - 1), 0);
    editor.selection = new vscode.Selection(pos, pos);
    editor.revealRange(new vscode.Range(pos, pos), vscode.TextEditorRevealType.InCenter);
  };

  const getBinary = (): string => resolveBinary(context.extensionPath, readSettings().binaryPath);

  const dashboard = new OverwatchDashboard(
    context,
    getBinary,
    readSettings,
    (report) => updateChrome(readSettings(), report),
    openLocation,
  );

  const rescan = async (changedFile?: string): Promise<void> => {
    const root = activeWorkspaceRoot();
    if (!root) return;
    const settings = readSettings();
    findingsTree.setScanning(true);
    statusBar.text = "$(sync~spin) Overwatch: Syncing delta…";
    try {
      const { report } = await runOverwatchScan(getBinary(), root, settings, changedFile);
      updateChrome(settings, report);
    } catch (err) {
      findingsTree.setScanning(false);
      const msg = err instanceof Error ? err.message : String(err);
      statusBar.text = "$(error) Overwatch: Sync error";
      void vscode.window.showErrorMessage(`Overwatch delta sync failed: ${msg}`);
    }
  };

  const findingFromArg = (item?: FindingTreeItem | OverwatchFinding): OverwatchFinding | undefined => {
    if (!item) return lastReport?.findings[0];
    return "finding" in item ? item.finding : item;
  };

  context.subscriptions.push(
    statusBar,
    dashboard,
    { dispose: () => { void lspManager.stop(); } },
    vscode.workspace.onDidSaveTextDocument((doc) => {
      const root = activeWorkspaceRoot();
      if (!root) return;
      const rel = path.relative(root, doc.uri.fsPath).replace(/\\/g, "/");
      if (!rel.startsWith("..") && !rel.startsWith(".overwatch/") && !rel.startsWith(".git/")) {
        void rescan(rel);
      }
    }),
    vscode.window.registerTreeDataProvider("overwatch.findings", findingsTree),
    vscode.window.registerTreeDataProvider("overwatch.engine", engineTree),
    vscode.commands.registerCommand("overwatch.openDashboard", async () => {
      const root = activeWorkspaceRoot();
      if (!root) {
        void vscode.window.showInformationMessage("Open a workspace folder to launch Overwatch.");
        return;
      }
      await dashboard.open(root);
    }),
    vscode.commands.registerCommand("overwatch.rescan", () => rescan()),
    vscode.commands.registerCommand("overwatch.pickEmbeddingModel", async () => {
      const changed = await pickEmbeddingModel();
      if (!changed) return;
      const root = activeWorkspaceRoot();
      if (root) {
        await lspManager.start(getBinary(), root, readSettings());
        await rescan();
      }
    }),
    vscode.commands.registerCommand("overwatch.filterSeverity", async () => {
      const chosen = await vscode.window.showQuickPick(
        [
          { label: "All findings", key: "all" as SeverityFilter },
          { label: "Suspect / Overfitted only", key: "suspect" as SeverityFilter },
          { label: "Needs Review only", key: "review" as SeverityFilter },
        ],
        { title: "Overwatch: Filter Findings" },
      );
      if (chosen) findingsTree.setFilter(chosen.key);
    }),
    vscode.commands.registerCommand("overwatch.openCode", async (item?: FindingTreeItem) => {
      const root = activeWorkspaceRoot();
      const f = findingFromArg(item);
      if (root && f) await openLocation(path.join(root, f.code.path), f.code.startLine);
    }),
    vscode.commands.registerCommand("overwatch.openMirroredTest", async (item?: FindingTreeItem) => {
      const root = activeWorkspaceRoot();
      const f = findingFromArg(item);
      const top = f?.neighbors[0];
      if (root && top) await openLocation(path.join(root, top.testPath), top.testStartLine);
    }),
    vscode.commands.registerCommand("overwatch.copyAiBrief", async (item?: FindingTreeItem) => {
      const f = findingFromArg(item);
      if (!f) return;
      await vscode.env.clipboard.writeText(buildAntiOverfitBrief(f));
      void vscode.window.showInformationMessage(`Copied anti-overfit brief for \`${f.code.symbol}\`.`);
    }),
    vscode.commands.registerCommand("overwatch.registerMcp", async () => {
      const root = activeWorkspaceRoot();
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
      servers.overwatch = { command: getBinary(), args: ["mcp", root] };
      fs.writeFileSync(mcpPath, JSON.stringify({ ...existing, mcpServers: servers }, null, 2) + "\n", "utf8");
      void vscode.window.showInformationMessage("Registered Overwatch MCP server in .mcp.json.");
    }),
  );

  const root = activeWorkspaceRoot();
  const initialSettings = readSettings();
  updateChrome(initialSettings, undefined);
  if (root) {
    void lspManager.start(getBinary(), root, initialSettings);
    void rescan();
  }
}

export function deactivate(): void {
  // Cleaned up via context.subscriptions
}
