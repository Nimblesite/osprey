// The Module Explorer [EDITOR-MODULE-EXPLORER]: each workspace project's code tree
// (namespace, module, member) and sources from the compiler's checked source graph, and its dependencies
// and verification findings from the Osprey package client. Nothing here resolves names; a manifest is read only
// to name and describe its project (module-projects.ts), and a failed source shows its failure, never an empty tree.
import { execFile } from "child_process";
import * as fs from "fs";
import * as path from "path";
import {
  commands, EventEmitter, MarkdownString, Position, Selection, ThemeColor, ThemeIcon, TreeItem,
  TreeItemCollapsibleState, Uri, window, workspace,
} from "vscode";
import type { Event, ExtensionContext, Hover, TreeDataProvider } from "vscode";
import type { FrontendRunner } from "./package-commands";
import { arrange, nextOrder, SORT_ORDERS } from "./module-arrange";
import { contextValueOf, registerModuleMenus } from "./module-explorer-menu";
import { describeProject, orderSources, plainSources, sortProjects, workspaceProjects } from "./module-projects";
import type { SortOrder } from "./module-arrange";

export const MODULE_EXPLORER_VIEW = "osprey.moduleExplorer";
export const OPEN_SOURCE_COMMAND = "osprey.modules.open";
export const REFRESH_COMMAND = "osprey.modules.refresh";
export const MANAGE_PACKAGES_COMMAND = "osprey.modules.managePackages";
const SORT_COMMANDS: Readonly<Record<SortOrder, string>> = {
  alphabetical: "osprey.modules.sortAlphabetical", source: "osprey.modules.sortSource", kind: "osprey.modules.sortKind",
};
const FILTER_COMMAND = "osprey.modules.filter";
const CLEAR_FILTER_COMMAND = "osprey.modules.clearFilter";
const SORT_KEY = "osprey.modules.sortOrder";
const GRAPH_TIMEOUT_MS = 120_000;
const NO_LOCK_CODE = "tree.no-lock";

/** One namespace, module or member a source declares. Lines are one-based, columns zero-based. */
export interface Declaration {
  readonly kind: string;
  readonly name: string;
  readonly source: string;
  readonly line: number;
  readonly column: number;
}

export interface SourceGraph {
  readonly sources: readonly string[];
  readonly declarations: readonly Declaration[];
}

export type Loaded<T> = { readonly ok: T } | { readonly error: string };

export interface ModuleNode {
  readonly id: string;
  readonly label: string;
  readonly parent?: ModuleNode;
  readonly icon?: string;
  /** The theme colour id tinting `icon`. */
  readonly color?: string;
  readonly description?: string;
  readonly tooltip?: string;
  /** Opens here when selected. */
  readonly location?: { readonly file: string; readonly line: number; readonly column: number };
  readonly children?: readonly ModuleNode[];
  /** The project this node loads on expansion. */
  readonly projectRoot?: string;
  /** The declaration kind of a code element. */
  readonly kind?: string;
  /** The file a source row stands for, so the file-icon theme draws it. */
  readonly resource?: string;
  /** A code element's fully qualified name. */
  readonly qualified?: string;
  /** A dependency row's package. */
  readonly packageKey?: string;
}

/** A workspace project's root node, whose children load from the compiler and package client. */
export type ProjectNode = ModuleNode & { readonly projectRoot: string };

const isProject = (node: ModuleNode): node is ProjectNode => node.projectRoot !== undefined;

function isDeclaration(item: any): item is Declaration {
  return typeof item?.kind === "string" && typeof item?.name === "string" &&
    typeof item?.source === "string" && Number.isSafeInteger(item?.line) && Number.isSafeInteger(item?.column);
}

/** Reject anything but a complete graph, so a partial one cannot read as a small project. */
export function parseSourceGraph(text: string): SourceGraph | undefined {
  try {
    const graph = JSON.parse(text);
    return Array.isArray(graph?.sources) && graph.sources.every((source: unknown) => typeof source === "string") &&
      Array.isArray(graph?.declarations) && graph.declarations.every(isDeclaration)
      ? { sources: graph.sources, declarations: graph.declarations }
      : undefined;
  } catch {
    return undefined;
  }
}

function attach(parent: ModuleNode, build: (self: ModuleNode) => readonly ModuleNode[]): ModuleNode {
  const self = parent as { children?: readonly ModuleNode[] };
  self.children = build(parent);
  return parent;
}

function stateNode(parent: ModuleNode, key: string, label: string, detail: string, icon = "error"): ModuleNode {
  return { id: `${parent.id}/${key}`, parent, label, description: detail, tooltip: detail, icon };
}

/** A source row: its file name, its folder from the workspace beside it, and the icon theme's icon. */
function fileNode(parent: ModuleNode, file: string): ModuleNode {
  return {
    id: `${parent.id}/${file}`, parent, label: path.basename(file), description: workspace.asRelativePath(path.dirname(file), false),
    resource: file, location: { file, line: 1, column: 0 },
  };
}

/** Files in no module, straight under the project: the project's own first, then shared roots. A module's file is reached through its module. */
function looseFiles(project: ModuleNode, root: string, files: readonly string[], declarations: readonly Declaration[] = []): ModuleNode[] {
  const inModule = new Set(declarations.filter((item) => item.kind === "module").map((item) => item.source));
  return orderSources(root, files.filter((file) => !inModule.has(file))).map((file) => fileNode(project, file));
}

/** Codicon and theme colour per declaration kind, as the editor's outline colours symbols. */
const KIND_ICONS: Readonly<Record<string, readonly [string, string]>> = {
  namespace: ["symbol-namespace", "symbolIcon.namespaceForeground"],
  // Codicons draw symbol-module as the namespace braces; a module must not read as a namespace.
  module: ["symbol-structure", "symbolIcon.moduleForeground"],
  function: ["symbol-function", "symbolIcon.functionForeground"],
  extern: ["symbol-interface", "symbolIcon.interfaceForeground"],
  type: ["symbol-class", "symbolIcon.classForeground"],
  effect: ["symbol-event", "symbolIcon.eventForeground"],
  variable: ["symbol-variable", "symbolIcon.variableForeground"],
};

const byLabel = (a: ModuleNode, b: ModuleNode) => a.label.localeCompare(b.label);
const isScope = (item: Declaration) => item.kind === "namespace" || item.kind === "module";

function declarationNode(parent: ModuleNode, item: Declaration, scope: string): ModuleNode {
  const label = scope ? item.name.slice(scope.length + 2) : item.name;
  const [icon, color] = KIND_ICONS[item.kind] ?? ["symbol-misc", undefined];
  const home = isScope(item) ? "" : `@${item.source}`;
  return {
    id: `${parent.id}/${item.kind}:${label}${home}`, parent, label, icon, color, tooltip: `${item.kind} ${item.name}`,
    kind: item.kind, qualified: item.name, location: { file: item.source, line: item.line, column: item.column },
  };
}

/** Declarations nested by qualified name; a scope declared in several files is one node. */
function declarationNodes(parent: ModuleNode, items: readonly Declaration[]): ModuleNode[] {
  const scopes = new Map(items.filter(isScope).reverse().map((item) => [item.name, item] as const));
  const entries = [...scopes.values(), ...items.filter((item) => !isScope(item))];
  const owner = (name: string) => [...scopes.keys()].filter((scope) => name.startsWith(`${scope}::`))
    .reduce((best, scope) => (scope.length > best.length ? scope : best), "");
  const build = (node: ModuleNode, scope: string): ModuleNode[] => entries
    .filter((item) => owner(item.name) === scope)
    .map((item) => attach(declarationNode(node, item, scope), (self) => (isScope(item) ? build(self, item.name) : [])))
    .sort(byLabel);
  return build(parent, "");
}

/** One package of `osprey-pkg tree --graph`, the editor's projection of the lock. */
export interface LockedPackage {
  readonly key: string;
  readonly version: string;
  readonly dependencies: readonly string[];
  readonly findings: readonly string[];
  readonly present: boolean;
  /** The local checkout standing in for this release, when one does. */
  readonly override?: string;
}

export interface PackageGraph {
  readonly direct: readonly string[];
  readonly packages: readonly LockedPackage[];
  readonly findings: readonly string[];
}

const isTextList = (value: any): value is string[] =>
  Array.isArray(value) && value.every((item) => typeof item === "string");

function isLockedPackage(item: any): item is LockedPackage {
  return typeof item?.key === "string" && typeof item?.version === "string" && typeof item?.present === "boolean" &&
    isTextList(item?.dependencies) && isTextList(item?.findings) &&
    (item?.override === undefined || typeof item.override === "string");
}

/** Reject anything but a complete graph, so a partial one cannot read as a safe dependency. */
export function parsePackageGraph(text: string): PackageGraph | undefined {
  try {
    const graph = JSON.parse(text);
    return isTextList(graph?.direct) && isTextList(graph?.findings) &&
      Array.isArray(graph?.packages) && graph.packages.every(isLockedPackage)
      ? { direct: graph.direct, packages: graph.packages, findings: graph.findings }
      : undefined;
  } catch {
    return undefined;
  }
}

function packageNode(owner: ModuleNode, key: string, graph: PackageGraph, ancestors: readonly string[]): ModuleNode {
  const locked = graph.packages.find((item) => item.key === key);
  const role = ancestors.length ? "transitive" : "direct";
  const problems = [...(locked?.findings ?? []), ...(locked && !locked.present ? ["not installed"] : [])];
  const node: ModuleNode = {
    id: `${owner.id}/${key}`, parent: owner, label: key, packageKey: key,
    icon: !locked || problems.length ? "warning" : "package",
    description: [
      locked?.version ?? "not locked", role, ...(locked?.override ? [`local: ${locked.override}`] : []), ...problems,
    ].join(" · "),
    tooltip: problems.join("\n") || undefined,
  };
  const trail = [...ancestors, key];
  return attach(node, (self) => (locked?.dependencies ?? [])
    .filter((next) => !trail.includes(next))
    .map((next) => packageNode(self, next, graph, trail)));
}

function dependencyNodes(self: ModuleNode, packages: Loaded<PackageGraph>): readonly ModuleNode[] {
  if ("error" in packages) {
    return [stateNode(self, "unavailable", "Dependencies unavailable", packages.error)];
  }
  const graph = packages.ok;
  const states = graph.findings.map((code) => code === NO_LOCK_CODE
    ? stateNode(self, code, "No lock file", "Versions are unknown until the project is locked.", "warning")
    : stateNode(self, code, "Verification finding", code, "warning"));
  const direct = graph.direct.map((key) => packageNode(self, key, graph, []));
  return states.length || direct.length
    ? [...states, ...direct]
    : [stateNode(self, "none", "No dependencies", "The package client reports none.", "info")];
}

/** The groups under one project, from what the compiler and package client answered. */
export function projectChildren(
  project: ProjectNode, graph: Loaded<SourceGraph>, packages: Loaded<PackageGraph>,
): ModuleNode[] {
  const root = project.projectRoot;
  const group = (key: string, label: string, icon: string) =>
    ({ id: `${project.id}/${key}`, parent: project, label, icon }) as ModuleNode;
  const dependencies = attach(group("dependencies", "Dependencies", "package"), (self) =>
    dependencyNodes(self, packages));
  if ("error" in graph) {
    return [stateNode(project, "analysis", "Analysis failed", graph.error), dependencies];
  }
  const declarations = !graph.ok.sources.length
    ? [stateNode(project, "none", "No sources", "The compiler found none in this project.", "info")]
    : graph.ok.declarations.length
      ? declarationNodes(project, graph.ok.declarations)
      : [stateNode(project, "empty", "No declarations", "The compiler found none in this project.", "info")];
  return [
    ...declarations,
    ...looseFiles(project, root, graph.ok.sources, graph.ok.declarations),
    dependencies,
  ];
}

/** The first module declared in `file`, searched depth first. */
function moduleOf(nodes: readonly ModuleNode[], file: string): ModuleNode | undefined {
  for (const node of nodes) {
    if (node.kind === "module" && node.location?.file === file) return node;
    const inner = moduleOf(node.children ?? [], file);
    if (inner) return inner;
  }
  return undefined;
}

export interface ModuleExplorerDeps {
  projectRoots(): Thenable<readonly string[]> | readonly string[];
  sourceGraph(root: string): Promise<Loaded<SourceGraph>>;
  packageGraph(root: string): Promise<Loaded<PackageGraph>>;
  /** Files found without running anything, for an untrusted workspace. */
  plainSources(root: string): Thenable<readonly string[]>;
  /** Whether this project has unsaved edits the compiler cannot see. */
  hasUnsavedEdits(root: string): boolean;
  trusted(): boolean;
}

const HOVER_SEPARATOR = "\n\n---\n\n";
const SYMBOL_ICON = "symbol-";
/** A code element (namespace, module or member) leaves its tooltip undefined, as VS Code resolves only that, for the editor's hover. */
const hoversInEditor = (node: ModuleNode) => node.icon?.startsWith(SYMBOL_ICON) === true && node.location !== undefined;

/** Every hover's text: a string part as itself, a Markdown part by its value, separated by rules. */
function hoverText(hovers: readonly Hover[]): string {
  return hovers.flatMap((hover) => hover.contents)
    .map((part) => (typeof part === "string" ? part : part.value))
    .join(HOVER_SEPARATOR);
}

/** The column of `label` on `line` at or after `from`; undefined when it is not there. */
function labelColumn(line: string, label: string, from: number): number | undefined {
  const column = line.indexOf(label, from);
  return column < 0 ? undefined : column;
}

/** The editor's own hover at a node's name in its file; undefined when the name or any hover is missing. */
async function editorHover(node: ModuleNode): Promise<string | undefined> {
  const location = node.location;
  if (!location) return undefined;
  const document = await workspace.openTextDocument(Uri.file(location.file));
  const line = location.line - 1;
  if (line < 0 || line >= document.lineCount) return undefined;
  const column = labelColumn(document.lineAt(line).text, node.label, location.column);
  if (column === undefined) return undefined;
  const hovers = await commands.executeCommand<Hover[]>("vscode.executeHoverProvider", document.uri, new Position(line, column));
  return hovers.length ? hoverText(hovers) : undefined;
}

/** The tree; a project's children load on expansion and reload on refresh. */
export class ModuleExplorerProvider implements TreeDataProvider<ModuleNode> {
  private readonly changed = new EventEmitter<ModuleNode | undefined>();
  private readonly loaded = new Map<string, Promise<ModuleNode[]>>();
  readonly onDidChangeTreeData: Event<ModuleNode | undefined> = this.changed.event;

  sortOrder: SortOrder = "alphabetical";
  filterText = "";

  constructor(private readonly deps: ModuleExplorerDeps) {}

  /** Advance to the next sort order and answer it. */
  nextSort(): SortOrder {
    this.sortOrder = nextOrder(this.sortOrder);
    this.changed.fire(undefined);
    return this.sortOrder;
  }

  /** Keep only code elements naming `text`; blank text clears the filter. */
  filterBy(text: string): void {
    this.filterText = text.trim().toLowerCase();
    this.changed.fire(undefined);
  }

  refresh(): void {
    this.loaded.clear();
    this.changed.fire(undefined);
  }

  getParent(node: ModuleNode): ModuleNode | undefined {
    return node.parent;
  }

  getTreeItem(node: ModuleNode): TreeItem {
    const expandable = node.projectRoot !== undefined || (node.children?.length ?? 0) > 0;
    const item = new TreeItem(node.label, expandable ? TreeItemCollapsibleState.Collapsed : TreeItemCollapsibleState.None);
    item.id = node.id;
    item.description = node.description;
    item.tooltip = hoversInEditor(node) ? undefined : isProject(node) && node.tooltip ? new MarkdownString(node.tooltip) : node.tooltip;
    item.iconPath = node.icon ? new ThemeIcon(node.icon, node.color ? new ThemeColor(node.color) : undefined) : undefined;
    item.resourceUri = node.resource ? Uri.file(node.resource) : undefined;
    item.contextValue = contextValueOf(node);
    item.command = node.location
      ? { command: OPEN_SOURCE_COMMAND, title: "Open", arguments: [node.location] }
      : undefined;
    return item;
  }

  /** A code element's hover is the editor's hover at its name, or its kind and name when the editor has none. */
  async resolveTreeItem(item: TreeItem, node: ModuleNode): Promise<TreeItem> {
    if (hoversInEditor(node)) item.tooltip = await editorHover(node).then((hover) => (hover ? new MarkdownString(hover) : node.tooltip));
    return item;
  }

  async getChildren(node?: ModuleNode): Promise<ModuleNode[]> {
    if (!node) {
      const projects = (await this.deps.projectRoots()).map((root): ProjectNode =>
        ({ id: root, projectRoot: root, icon: "project", ...describeProject(root) }));
      return sortProjects(projects, this.sortOrder);
    }
    if (!isProject(node)) {
      const shown = arrange(node.children ?? [], this.sortOrder, this.filterText);
      return shown.length || !node.children?.length ? shown : [stateNode(node, "no-match", "No matches", this.filterText, "info")];
    }
    const pending = this.loaded.get(node.projectRoot) ?? this.withLoading(this.load(node));
    this.loaded.set(node.projectRoot, pending);
    const rows = await pending;
    const firstCode = rows.findIndex((child) => child.kind !== undefined);
    if (firstCode < 0) return rows;
    let lastCode = firstCode;
    for (let i = rows.length - 1; i > firstCode; i -= 1) {
      if (rows[i]?.kind !== undefined) { lastCode = i; break; }
    }
    const shown = arrange(rows.slice(firstCode, lastCode + 1), this.sortOrder, this.filterText);
    const body = shown.length ? shown : [stateNode(node, "no-match", "No matches", this.filterText, "info")];
    return [...rows.slice(0, firstCode), ...body, ...rows.slice(lastCode + 1)];
  }

  private withLoading(work: Promise<ModuleNode[]>): Promise<ModuleNode[]> {
    return Promise.resolve(window.withProgress({ location: { viewId: MODULE_EXPLORER_VIEW } }, () => work));
  }

  private async load(project: ProjectNode): Promise<ModuleNode[]> {
    const root = project.projectRoot;
    if (!this.deps.trusted()) {
      const files = await this.deps.plainSources(root);
      return [
        stateNode(project, "untrusted", "Analysis needs a trusted workspace", "Trust this workspace to let the compiler analyse it.", "shield"),
        ...looseFiles(project, root, files),
      ];
    }
    const [graph, packages] = await Promise.all([this.deps.sourceGraph(root), this.deps.packageGraph(root)]);
    const children = projectChildren(project, graph, packages);
    return this.deps.hasUnsavedEdits(root)
      ? [stateNode(project, "stale", "Unsaved edits are not analysed", "Save to refresh this project.", "warning"), ...children]
      : children;
  }

  /** The row for a file, when its project is already loaded: its own row when it is in no module, else its module. */
  async sourceNode(file: string): Promise<ModuleNode | undefined> {
    for (const pending of this.loaded.values()) {
      const rows = await pending;
      const found = rows.find((node) => node.resource === file) ?? moduleOf(rows, file);
      if (found) return found;
    }
    return undefined;
  }
}

/** Run `osprey <project> --source-graph`, answering its diagnostics on failure. */
export function compilerSourceGraph(compiler: () => string): (root: string) => Promise<Loaded<SourceGraph>> {
  return (root) => new Promise((resolve) => {
    execFile(compiler(), [root, "--source-graph", "--no-warnings"],
      { cwd: root, timeout: GRAPH_TIMEOUT_MS, maxBuffer: 64 * 1024 * 1024, windowsHide: true },
      (error, stdout, stderr) => {
        const graph = error ? undefined : parseSourceGraph(String(stdout));
        resolve(graph ? { ok: graph } : { error: String(stderr).trim() || error?.message || "The compiler answered no source graph." });
      });
  });
}

/** The locked graph with its verification findings, through the package client. */
export function clientPackageGraph(frontend: FrontendRunner): (root: string) => Promise<Loaded<PackageGraph>> {
  return async (root) => {
    try {
      const report = await frontend.run("--json tree --graph --project .", root);
      const line = report.lines.length === 1 ? report.lines[0] : undefined;
      const graph = report.status === 0 && line !== undefined ? parsePackageGraph(line) : undefined;
      const reason = report.lines.join("; ") || `status ${report.status}`;
      return graph ? { ok: graph } : { error: `The package client could not read this project (${reason}).` };
    } catch (error) {
      return { error: error instanceof Error ? error.message : String(error) };
    }
  };
}

function isWithin(root: string, file: string): boolean {
  const relative = path.relative(root, file);
  return relative !== "" && !relative.startsWith("..") && !path.isAbsolute(relative);
}

/** Whether `file`, with symlinks resolved, lies under one of `roots`. */
export function isContained(file: string, roots: readonly string[]): boolean {
  try {
    const real = fs.realpathSync(file);
    return roots.some((root) => isWithin(fs.realpathSync(root), real));
  } catch {
    return false;
  }
}

/** Open a source at its position, refusing anything outside `roots`. */
export async function openSource(location: NonNullable<ModuleNode["location"]>, roots: readonly string[]): Promise<void> {
  if (!isContained(location.file, roots)) {
    window.showErrorMessage(`${location.file} is outside this workspace.`);
    return;
  }
  const document = await workspace.openTextDocument(Uri.file(location.file));
  const line = Math.min(Math.max(location.line - 1, 0), Math.max(document.lineCount - 1, 0));
  const start = document.lineAt(line).range.start.translate(0, location.column);
  await window.showTextDocument(document, { selection: new Selection(start, start), preview: true });
}

/** Register the view, its commands, and refresh on source and manifest changes. */
export function registerModuleExplorer(
  context: ExtensionContext, compiler: () => string, frontend: FrontendRunner,
): ModuleExplorerProvider {
  const provider = new ModuleExplorerProvider({
    projectRoots: workspaceProjects,
    sourceGraph: compilerSourceGraph(compiler),
    packageGraph: clientPackageGraph(frontend),
    plainSources,
    hasUnsavedEdits: (root) => workspace.textDocuments.some((doc) => doc.isDirty && isWithin(root, doc.fileName)),
    trusted: () => workspace.isTrusted,
  });
  const view = window.createTreeView(MODULE_EXPLORER_VIEW, { treeDataProvider: provider, showCollapseAll: true });
  const showSort = (order: SortOrder) => {
    void context.workspaceState.update(SORT_KEY, order);
    void commands.executeCommand("setContext", SORT_KEY, order);
  };
  const showFilter = (text: string) => {
    provider.filterBy(text);
    view.description = provider.filterText ? `Filter: ${provider.filterText}` : undefined;
    void commands.executeCommand("setContext", "osprey.modules.filtered", provider.filterText !== "");
  };
  const roots = () => (workspace.workspaceFolders ?? []).map((folder) => folder.uri.fsPath);
  registerModuleMenus(context, compiler, (location) => openSource(location, roots()));
  const saved = context.workspaceState.get<SortOrder>(SORT_KEY);
  provider.sortOrder = saved && SORT_ORDERS.includes(saved) ? saved : provider.sortOrder;
  showSort(provider.sortOrder);
  const watcher = workspace.createFileSystemWatcher("**/{*.osp,*.ospml,*.py,osprey.toml,osprey.lock}");
  context.subscriptions.push(
    view,
    watcher,
    commands.registerCommand(REFRESH_COMMAND, () => provider.refresh()),
    ...SORT_ORDERS.map((order) => commands.registerCommand(SORT_COMMANDS[order], () => showSort(provider.nextSort()))),
    commands.registerCommand(FILTER_COMMAND, async () => {
      const text = await window.showInputBox({ prompt: "Show code elements whose name contains", value: provider.filterText });
      if (text !== undefined) showFilter(text);
    }),
    commands.registerCommand(CLEAR_FILTER_COMMAND, () => showFilter("")),
    commands.registerCommand(OPEN_SOURCE_COMMAND, (location: NonNullable<ModuleNode["location"]>) =>
      openSource(location, roots())),
    commands.registerCommand(MANAGE_PACKAGES_COMMAND, (node?: ModuleNode) =>
      commands.executeCommand("osprey.packages.open", node?.projectRoot ? Uri.file(node.projectRoot) : undefined)),
    watcher.onDidChange(() => provider.refresh()),
    watcher.onDidCreate(() => provider.refresh()),
    watcher.onDidDelete(() => provider.refresh()),
    window.onDidChangeActiveTextEditor(async (editor) => {
      const node = editor && view.visible ? await provider.sourceNode(editor.document.uri.fsPath) : undefined;
      if (node) await view.reveal(node, { select: true, focus: false });
    }),
  );
  return provider;
}
