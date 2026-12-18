// The Module Explorer's Dependencies rows [EDITOR-MODULE-EXPLORER]: the package client's
// `tree --graph` answer, parsed and shown as rows under a project.
import type { Loaded, ModuleNode } from "./module-explorer";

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

export function dependencyNodes(self: ModuleNode, packages: Loaded<PackageGraph>): readonly ModuleNode[] {
  if ("error" in packages) {
    return [stateNode(self, "unavailable", "Dependencies unavailable", packages.error)];
  }
  const graph = packages.ok;
  // A missing lock file is a normal state, and with nothing to lock no state at all (#597).
  const states = graph.findings.filter((code) => code !== NO_LOCK_CODE || graph.direct.length)
    .map((code) => code === NO_LOCK_CODE
      ? stateNode(self, code, "No lock file", "Versions are unknown until the project is locked.", "info")
      : stateNode(self, code, "Verification finding", code, "warning"));
  const direct = graph.direct.map((key) => packageNode(self, key, graph, []));
  return states.length || direct.length
    ? [...states, ...direct]
    : [stateNode(self, "none", "No dependencies", "The package client reports none.", "info")];
}
