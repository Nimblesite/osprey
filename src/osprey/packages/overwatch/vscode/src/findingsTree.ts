import * as vscode from "vscode";
import type { OverwatchFinding, OverwatchReport, OverwatchSettings } from "./types";

export type SeverityFilter = "all" | "suspect" | "review";

export class FindingTreeItem extends vscode.TreeItem {
  constructor(public readonly finding: OverwatchFinding) {
    super(finding.code.symbol, vscode.TreeItemCollapsibleState.None);
    const best = finding.neighbors[0];
    this.description = `${finding.topScore.toFixed(2)} · ${finding.code.path}:${finding.code.startLine}`;
    this.tooltip = new vscode.MarkdownString(
      `**${finding.code.symbol}** (\`${finding.severity}\`, score \`${finding.topScore.toFixed(3)}\`)\n\n` +
        `${finding.hypothesis}\n\n` +
        (best ? `Closest test: \`${best.testPath}::${best.testSymbol}:${best.testStartLine}\`` : ""),
    );
    this.contextValue = "overwatch.finding";
    const isHigh = finding.severity === "Overfitted" || finding.severity === "Suspect";
    this.iconPath = new vscode.ThemeIcon(
      isHigh ? "warning" : "info",
      new vscode.ThemeColor(isHigh ? "editorError.foreground" : "editorWarning.foreground"),
    );
    this.command = {
      command: "overwatch.openDashboard",
      title: "Inspect in Overwatch Dashboard",
      arguments: [finding.code.id],
    };
  }
}

export class FindingsTreeProvider implements vscode.TreeDataProvider<vscode.TreeItem> {
  private readonly emitter = new vscode.EventEmitter<vscode.TreeItem | undefined>();
  public readonly onDidChangeTreeData = this.emitter.event;
  private report: OverwatchReport | undefined;
  private filter: SeverityFilter = "all";
  private scanning = false;

  public setScanning(active: boolean): void {
    this.scanning = active;
    this.emitter.fire(undefined);
  }

  public setReport(report: OverwatchReport | undefined): void {
    this.report = report;
    this.scanning = false;
    this.emitter.fire(undefined);
  }

  public setFilter(filter: SeverityFilter): void {
    this.filter = filter;
    this.emitter.fire(undefined);
  }

  public getFilter(): SeverityFilter {
    return this.filter;
  }

  public getTreeItem(element: vscode.TreeItem): vscode.TreeItem {
    return element;
  }

  public getChildren(): vscode.TreeItem[] {
    if (this.scanning) {
      const busy = new vscode.TreeItem("Scanning workspace…");
      busy.iconPath = new vscode.ThemeIcon("sync~spin");
      return [busy];
    }
    if (!this.report) {
      const empty = new vscode.TreeItem("Run Overwatch scan to inspect workspace");
      empty.iconPath = new vscode.ThemeIcon("shield");
      empty.command = { command: "overwatch.rescan", title: "Scan Workspace" };
      return [empty];
    }
    const items = this.report.findings.filter((f) => {
      if (this.filter === "suspect") return f.severity === "Suspect" || f.severity === "Overfitted";
      if (this.filter === "review") return f.severity === "NeedsReview";
      return true;
    });
    if (items.length === 0) {
      const clean = new vscode.TreeItem("Zero overfitting detected");
      clean.description = `${this.report.stats.codeUnits} Code -> ${this.report.stats.testUnits} Test`;
      clean.iconPath = new vscode.ThemeIcon("pass-filled", new vscode.ThemeColor("testing.iconPassed"));
      clean.command = { command: "overwatch.openDashboard", title: "Open Dashboard" };
      return [clean];
    }
    return items.map((finding) => new FindingTreeItem(finding));
  }
}

export class EngineTreeProvider implements vscode.TreeDataProvider<vscode.TreeItem> {
  private readonly emitter = new vscode.EventEmitter<vscode.TreeItem | undefined>();
  public readonly onDidChangeTreeData = this.emitter.event;
  private report: OverwatchReport | undefined;
  private settings: OverwatchSettings | undefined;

  public update(settings: OverwatchSettings, report: OverwatchReport | undefined): void {
    this.settings = settings;
    this.report = report;
    this.emitter.fire(undefined);
  }

  public getTreeItem(element: vscode.TreeItem): vscode.TreeItem {
    return element;
  }

  public getChildren(): vscode.TreeItem[] {
    const s = this.settings;
    const r = this.report;
    const modelItem = new vscode.TreeItem("Embedding Model");
    modelItem.description = s ? `${s.provider}:${s.model}` : "local:local-hash-v1";
    modelItem.iconPath = new vscode.ThemeIcon("sparkle");
    modelItem.command = { command: "overwatch.pickEmbeddingModel", title: "Pick Embedding Model" };

    const partitionItem = new vscode.TreeItem("Partition");
    partitionItem.description = r ? `${r.stats.codeUnits} Code -> ${r.stats.testUnits} Test` : "Not indexed";
    partitionItem.iconPath = new vscode.ThemeIcon("lock");

    const deltaItem = new vscode.TreeItem("Incremental Index");
    deltaItem.description = r
      ? r.stats.added + r.stats.updated === 0 && r.stats.unchanged > 0
        ? `${r.stats.unchanged} cached (0 embeds)`
        : `+${r.stats.added} ~${r.stats.updated} · ${r.stats.unchanged} cached`
      : "Idle";
    deltaItem.iconPath = new vscode.ThemeIcon("database");

    const dashItem = new vscode.TreeItem("Open Osprey Native Dashboard");
    dashItem.iconPath = new vscode.ThemeIcon("shield");
    dashItem.command = { command: "overwatch.openDashboard", title: "Open Dashboard" };

    return [modelItem, partitionItem, deltaItem, dashItem];
  }
}
