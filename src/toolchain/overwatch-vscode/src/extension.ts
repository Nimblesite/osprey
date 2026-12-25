// The VS Code extension ([OVERWATCH-VSIX-SIGNALS]). What it shows and starts is
// decided in Osprey, by the controller and the dashboard. This file hands them
// the events of the editor and puts what they answer on the screen.

import * as fs from "node:fs";
import * as path from "node:path";
import * as vscode from "vscode";
import { LanguageClient } from "vscode-languageclient/node";
import { Dashboard } from "./dashboard";
import { insideOf, Scans } from "./hostBridge";
import { Controller, type ExtFindingTarget, type ExtLspConfig, type ExtStatusBar, type ExtTreeRow } from "./wasmHost";

const SECTION = "overwatch";
const BATCH_MS = 200;

const currentFolder = (): string => vscode.workspace.workspaceFolders?.[0]?.uri.fsPath ?? "";

const settings = (): vscode.WorkspaceConfiguration => vscode.workspace.getConfiguration(SECTION);

/** Tells the controller what the editor's settings are. */
function sendSettings(controller: Controller): Promise<unknown> {
  const names = Object.keys(controller.state.settings);
  return controller.dispatch("ext:settings", Object.fromEntries(names.map((name) => [name, settings().get(name)])));
}

async function openLocation(file: string, line: number): Promise<void> {
  const place = new vscode.Position(Math.max(0, line - 1), 0);
  await vscode.window.showTextDocument(vscode.Uri.file(file), { preview: false, selection: new vscode.Range(place, place) });
}

// --- What the editor shows ---

const TONES = { none: undefined, good: "testing.iconPassed", warning: "editorWarning.foreground", error: "errorForeground" };
const BACKGROUNDS = { none: undefined, warning: "statusBarItem.warningBackground", error: "statusBarItem.errorBackground" };

const colorOf = (name: string | undefined): vscode.ThemeColor | undefined => (name === undefined ? undefined : new vscode.ThemeColor(name));

function treeItem(row: ExtTreeRow): vscode.TreeItem {
  const item = new vscode.TreeItem(row.label);
  item.id = row.id;
  item.description = row.description;
  item.tooltip = row.tooltip === "" ? undefined : row.tooltip;
  item.iconPath = new vscode.ThemeIcon(row.icon, colorOf(TONES[row.tone]));
  item.contextValue = row.kind;
  if (row.command !== "") item.command = { command: row.command, title: row.label, arguments: [row] };
  return item;
}

/** Calls `show` now and whenever the controller has drawn `region` again. */
function onRegion(controller: Controller, region: keyof Controller["state"]["revisions"], show: () => void): vscode.Disposable {
  return controller.subscribe((next, before) => {
    if (next.revisions[region] !== before?.revisions[region]) show();
  });
}

function showTree(controller: Controller, view: string, region: "findingsTree" | "engineTree"): vscode.Disposable {
  const changes = new vscode.EventEmitter<void>();
  const provider = { onDidChangeTreeData: changes.event, getTreeItem: treeItem, getChildren: () => [...controller.state[region]] };
  return vscode.Disposable.from(vscode.window.registerTreeDataProvider(view, provider), onRegion(controller, region, () => changes.fire()), changes);
}

function showStatus(controller: Controller): vscode.Disposable {
  const item = vscode.window.createStatusBarItem(vscode.StatusBarAlignment.Left, 95);
  item.command = "overwatch.openDashboard";
  const draw = ({ text, tooltip, tone }: ExtStatusBar): void => {
    item.text = text;
    item.tooltip = tooltip;
    item.backgroundColor = colorOf(BACKGROUNDS[tone]);
    item.show();
  };
  return vscode.Disposable.from(onRegion(controller, "statusBar", () => draw(controller.state.statusBar)), item);
}

// --- The language server ---

/** Keeps a language server running that is started as the controller says. */
function runLanguageServer(controller: Controller): vscode.Disposable {
  let client: LanguageClient | undefined;
  let last: Promise<void> = Promise.resolve();
  const tell = (status: string): Promise<unknown> => controller.dispatch("ext:lspStatus", { status });

  const restart = async (wanted: ExtLspConfig | undefined): Promise<void> => {
    await client?.stop().catch(() => undefined);
    client = undefined;
    if (!wanted?.enabled) return void (await tell("stopped"));
    await tell("starting");
    // Without a `transport` it talks over stdin and stdout, and nothing is added to the arguments.
    const server = { command: wanted.command, args: [...wanted.args], options: { cwd: wanted.cwd } };
    client = new LanguageClient(SECTION, "Overwatch", server, { documentSelector: [...wanted.documentSelector], initializationOptions: wanted.initializationOptions });
    await client.start().then(() => tell("running"), () => tell("error"));
  };

  const queue = (wanted: ExtLspConfig | undefined): void => void (last = last.then(() => restart(wanted)).catch(() => undefined));
  const watching = onRegion(controller, "lspConfig", () => queue(controller.state.lsp));
  return { dispose: () => { watching.dispose(); queue(undefined); } };
}

// --- Commands ---

/** What `.mcp.json` says already. */
function mcpSettings(file: string): Record<string, unknown> {
  if (!fs.existsSync(file)) return {};
  try {
    return JSON.parse(fs.readFileSync(file, "utf8")) as Record<string, unknown>;
  } catch (error) {
    throw new Error(`.mcp.json is not JSON, so it stays as it is: ${String(error)}`);
  }
}

/** Adds the MCP server to `.mcp.json`. */
function registerMcp(controller: Controller): string {
  const file = path.join(controller.state.workspaceRoot, ".mcp.json");
  const known = mcpSettings(file);
  const servers = { ...(known.mcpServers as Record<string, unknown> | undefined), overwatch: controller.state.mcpServer };
  fs.writeFileSync(file, `${JSON.stringify({ ...known, mcpServers: servers }, null, 2)}\n`);
  return "Added the Overwatch MCP server to .mcp.json.";
}

/** Lets a person choose a judge, and keeps the choice in the editor's settings. */
async function pickJudge(controller: Controller): Promise<void> {
  const chosen = await vscode.window.showQuickPick([...controller.state.judges], { title: "Which judge should read beside the rules?", matchOnDetail: true });
  if (chosen === undefined) return;
  const entries = Object.entries(chosen.settings);
  if (entries.length === 0) return void (await vscode.commands.executeCommand("workbench.action.openSettings", `@ext:nimblesite.overwatch`));
  for (const [name, value] of entries) {
    const inFolder = settings().inspect(name)?.workspaceValue !== undefined;
    await settings().update(name, value, inFolder ? vscode.ConfigurationTarget.Workspace : vscode.ConfigurationTarget.Global);
  }
}

async function pickFilter(controller: Controller): Promise<void> {
  const chosen = await vscode.window.showQuickPick([...controller.state.filters], { title: "Which findings should be listed?" });
  if (chosen !== undefined) await controller.dispatch("ext:filter", { filter: chosen.filter });
}

function registerCommands(controller: Controller, scans: Scans, dashboard: Dashboard): vscode.Disposable {
  // A command works on the row it was called for, or else on the selected finding.
  const aboutFinding = (act: (finding: ExtFindingTarget) => unknown) => async (row?: ExtTreeRow): Promise<void> => {
    const { selectedFindingId } = row?.kind === "finding" ? await controller.dispatch("ext:select", { id: row.id }) : controller.state;
    const finding = controller.state.findingTargets.find(({ id }) => id === selectedFindingId);
    if (finding === undefined) void vscode.window.showInformationMessage("Overwatch has no finding to show.");
    else await act(finding);
  };
  const inFolder = (act: (root: string) => unknown) => async (): Promise<void> => {
    if (controller.state.workspaceRoot === "") void vscode.window.showInformationMessage("Open a folder first.");
    else await act(controller.state.workspaceRoot);
  };
  const commands: Record<string, (row?: ExtTreeRow) => Promise<void>> = {
    openDashboard: inFolder((root) => dashboard.show(root)),
    rescan: inFolder(() => scans.start(true)),
    pickJudge: () => pickJudge(controller),
    filterSeverity: () => pickFilter(controller),
    openCode: aboutFinding((finding) => openLocation(finding.codePath, finding.codeLine)),
    openTest: aboutFinding(({ test }) => test && openLocation(test.path, test.line)),
    copyAiBrief: aboutFinding(async ({ aiBrief, symbol }) => {
      await vscode.env.clipboard.writeText(aiBrief);
      vscode.window.setStatusBarMessage(`Copied the brief about ${symbol}.`, 4000);
    }),
    registerMcp: inFolder(() => void vscode.window.showInformationMessage(registerMcp(controller))),
  };
  const failed = (error: unknown): void => void vscode.window.showErrorMessage(`Overwatch: ${error instanceof Error ? error.message : String(error)}`);
  return vscode.Disposable.from(
    ...Object.entries(commands).map(([name, run]) => vscode.commands.registerCommand(`${SECTION}.${name}`, (row?: ExtTreeRow) => run(row).catch(failed))),
  );
}

// --- Events of the editor ---

/** Something that changed on disk. A deleted path may have been a folder. */
interface Change {
  readonly path: string;
  readonly folder: boolean;
}

const isFolder = (file: string): boolean => fs.statSync(file, { throwIfNoEntry: false })?.isDirectory() ?? true;

/** Watches the folder. `act` gets what changed in quick succession at once. */
function watchFiles(controller: Controller, act: (files: readonly Change[]) => unknown): vscode.Disposable {
  const batch: Change[] = [];
  const add = ({ fsPath }: vscode.Uri): void => {
    const file = insideOf(controller.state.workspaceRoot, fsPath);
    if (file === undefined) return;
    if (batch.length === 0) setTimeout(() => void act(batch.splice(0)), BATCH_MS);
    batch.push({ path: file, folder: isFolder(fsPath) });
  };
  const files = vscode.workspace.createFileSystemWatcher("**/*");
  return vscode.Disposable.from(files, files.onDidChange(add), files.onDidCreate(add), files.onDidDelete(add));
}

/** Scans again after a file, a setting or the folder changed. */
function watchEditor(controller: Controller, scans: Scans, dashboard: Dashboard): vscode.Disposable {
  // The status bar and the tree say why a scan failed.
  const scan = (everything: boolean): void => void scans.start(everything).catch(() => undefined);
  if (controller.state.workspaceRoot !== "") scan(true);
  return vscode.Disposable.from(
    watchFiles(controller, async (files) => {
      if ((await controller.dispatch("ext:filesChanged", { files })).waiting > 0) scan(false);
    }),
    vscode.workspace.onDidChangeConfiguration(async (event) => {
      if (!event.affectsConfiguration(SECTION)) return;
      await sendSettings(controller);
      if (controller.state.workspaceRoot !== "") scan(true);
    }),
    vscode.workspace.onDidChangeWorkspaceFolders(async () => {
      if (currentFolder() === controller.state.workspaceRoot) return;
      dashboard.dispose();
      await controller.dispatch("ext:workspace", { workspaceRoot: currentFolder() });
      if (currentFolder() !== "") scan(true);
    }),
  );
}

export async function activate(context: vscode.ExtensionContext): Promise<void> {
  const controller = await Controller.start(context.extensionPath, currentFolder());
  await sendSettings(controller);
  const scans = new Scans(controller);
  const dashboard = new Dashboard(context, scans, openLocation);
  context.subscriptions.push(
    controller,
    dashboard,
    showStatus(controller),
    showTree(controller, "overwatch.findings", "findingsTree"),
    showTree(controller, "overwatch.engine", "engineTree"),
    registerCommands(controller, scans, dashboard),
    watchEditor(controller, scans, dashboard),
    runLanguageServer(controller),
  );
}
