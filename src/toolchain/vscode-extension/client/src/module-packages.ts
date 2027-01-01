// The Module Explorer's Dependencies rows [EDITOR-MODULE-EXPLORER]: the package client's
// `tree --graph` answer, parsed and shown as rows under a project.
import type { Loaded, ModuleNode } from "./module-explorer";
import { FOLDER_ASKED } from "./module-projects";
import { MANIFEST_FILE, type FrontendRunner } from "./package-commands";
import * as path from "path";

const NO_LOCK_CODE = "tree.no-lock";

export function attach(parent: ModuleNode, build: (self: ModuleNode) => readonly ModuleNode[]): ModuleNode {
  const self = parent as { children?: readonly ModuleNode[] };
  self.children = build(parent);
  return parent;
}

export function stateNode(parent: ModuleNode, key: string, label: string, detail: string, icon = "error"): ModuleNode {
  return { id: `${parent.id}/${key}`, parent, label, description: detail, tooltip: detail, icon };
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

/** The version part of a row: the lock's version, else what the manifest asks for, else "not locked". */
function versionParts(locked: LockedPackage | undefined, asked: string | undefined, role: string): string[] {
  if (locked) return [locked.version, role];
  return asked ? [asked, role, "not locked"] : ["not locked", role];
}

/** A dependency's hover: its lock state, its role, what was asked of it, where it comes from and what verification found (#497). */
function packageHover(locked: LockedPackage | undefined, direct: boolean, asked: string | undefined, problems: readonly string[]): string {
  return [
    locked ? `Locked at ${locked.version}` : "Not locked",
    direct ? "Direct dependency" : "Transitive dependency",
    ...(asked ? [`Requires ${asked}`] : []),
    ...(locked?.override ? [`Local checkout: ${locked.override}`] : []),
    ...problems,
  ].join("\n");
}

function packageNode(
  owner: ModuleNode, key: string, graph: PackageGraph, ancestors: readonly string[], asked?: string,
): ModuleNode {
  const locked = graph.packages.find((item) => item.key === key);
  const problems = [...(locked?.findings ?? []), ...(locked && !locked.present ? ["not installed"] : [])];
  const node: ModuleNode = {
    id: `${owner.id}/${key}`, parent: owner, label: key, packageKey: key, checkout: locked?.override,
    // Only a real finding warns; an unlocked dependency is a state its description and hover state (#497).
    icon: problems.length ? "warning" : "package",
    color: problems.length ? undefined : "symbolIcon.packageForeground",
    description: [
      ...versionParts(locked, asked, ancestors.length ? "transitive" : "direct"),
      ...(locked?.override ? [`local: ${locked.override}`] : []), ...problems,
    ].join(" · "),
    tooltip: packageHover(locked, !ancestors.length, asked, problems),
  };
  const trail = [...ancestors, key];
  return attach(node, (self) => (locked?.dependencies ?? [])
    .filter((next) => !trail.includes(next))
    .map((next) => packageNode(self, next, graph, trail)));
}

/** "Dependencies unavailable", opening the line of `osprey.toml` at fault, when there is one (#1051). */
function unavailable(self: ModuleNode, error: string, line?: number): ModuleNode {
  const row = stateNode(self, "unavailable", "Dependencies unavailable", error);
  const root = self.parent?.projectRoot;
  return root && line ? { ...row, location: { file: path.join(root, MANIFEST_FILE), line, column: 0 } } : row;
}

/** The dependencies the compiler reads from a folder, which the package client leaves to it (#1051). */
function folderNodes(self: ModuleNode, graph: PackageGraph, asked: Readonly<Record<string, string>>): ModuleNode[] {
  return Object.entries(asked)
    .filter(([key, text]) => text.startsWith(FOLDER_ASKED) && !graph.direct.includes(key))
    .map(([key, text]) => ({
      id: `${self.id}/${key}`, parent: self, label: key, icon: "package", color: "symbolIcon.packageForeground",
      description: `${text} · direct`, tooltip: `Direct dependency\nRead from the ${text}`,
    }));
}

/** A project's Dependencies rows; `asked` is what its manifest asks of each direct dependency (#597). */
export function dependencyNodes(
  self: ModuleNode, packages: Loaded<PackageGraph>, asked: Readonly<Record<string, string>> = {},
): readonly ModuleNode[] {
  if ("error" in packages) {
    return [unavailable(self, packages.error, packages.line)];
  }
  const graph = packages.ok;
  // A missing lock file is a normal state, and with nothing to lock no state at all (#597).
  const states = graph.findings.filter((code) => code !== NO_LOCK_CODE || graph.direct.length)
    .map((code) => code === NO_LOCK_CODE
      ? stateNode(self, code, "No lock file", "Versions are unknown until the project is locked.", "info")
      : stateNode(self, code, "Verification finding", code, "warning"));
  const direct = [
    ...graph.direct.map((key) => packageNode(self, key, graph, [], Object.prototype.hasOwnProperty.call(asked, key) ? asked[key] : undefined)),
    ...folderNodes(self, graph, asked),
  ];
  return states.length || direct.length
    ? [...states, ...direct]
    : [stateNode(self, "none", "No dependencies", "The package client reports none.", "info")];
}

const MANIFEST_FAULT = /^manifest\.([\w-]+)(?:\.([\w-]+))? at (\d+):\d+$/;
const NO_PROJECT = `${MANIFEST_FILE} has no [project] table. Add one with a name and its source_roots.`;

/** The client's reason in words: which part of which line of `osprey.toml` it can't read, and what to do (#1051). */
function unreadable(reason: string): { readonly error: string; readonly line?: number } {
  const [, table = "", field, at] = MANIFEST_FAULT.exec(reason) ?? [];
  if (!at) return { error: `The package client could not read this project (${reason}).` };
  if (table === "project" && field === "missing") return { error: NO_PROJECT, line: Number(at) };
  const part = [table, ...(field ? [field] : [])].join(" ").replace(/-/g, " ");
  return { error: `The package client can't read line ${at} of ${MANIFEST_FILE} (${part}). Select this row to open that line and correct it.`, line: Number(at) };
}

/** The locked graph with its verification findings, through the package client. */
export function clientPackageGraph(frontend: FrontendRunner): (root: string) => Promise<Loaded<PackageGraph>> {
  return async (root) => {
    try {
      const report = await frontend.run("--json tree --graph --project .", root);
      const line = report.lines.length === 1 ? report.lines[0] : undefined;
      const graph = report.status === 0 && line !== undefined ? parsePackageGraph(line) : undefined;
      const reason = report.lines.join("; ") || `status ${report.status}`;
      return graph ? { ok: graph } : unreadable(reason);
    } catch (error) {
      return { error: error instanceof Error ? error.message : String(error) };
    }
  };
}
