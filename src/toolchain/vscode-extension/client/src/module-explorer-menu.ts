// The Module Explorer's context menus [EDITOR-MODULE-EXPLORER-MENUS]: every row a user can act on carries a
// `contextValue`, and package.json's `view/item/context` menu offers that row's actions. A project builds, runs,
// debugs, tests and checks through the compiler in a terminal task; a source runs, debugs and tests alone; a code
// element opens, finds its references and renames through the language server; a dependency opens the package
// manager. Every row with a file reveals it and copies its path.
import * as fs from "fs";
import * as path from "path";
import {
  commands,
  debug,
  env,
  ProcessExecution,
  Task,
  TaskScope,
  tasks,
  Uri,
  window,
  workspace,
} from "vscode";
import type { ExtensionContext } from "vscode";
import type { ModuleNode } from "./module-explorer";
import { readManifest } from "./module-projects";

export const CONTEXT = {
  project: "ospreyProject",
  file: "ospreyFile",
  code: "ospreyCode",
  dependency: "ospreyDependency",
  localDependency: "ospreyDependency.local",
} as const;

/** The compiler arguments of each terminal action, given the project or file it acts on. */
export const TASK_ARGS: Readonly<Record<string, (target: string) => string[]>> =
  {
    build: (target) => ["build", target],
    run: (target) => [target, "--run"],
    test: (target) => ["test", target],
    check: (target) => [target, "--check"],
  };

const ACTION_TITLES: Readonly<Record<string, string>> = {
  build: "Build",
  run: "Run",
  test: "Test",
  check: "Check",
};

/** The `contextValue` that selects a row's menu; rows that stand for nothing a user can act on get none. */
export function contextValueOf(node: ModuleNode): string | undefined {
  if (node.projectRoot !== undefined) return CONTEXT.project;
  if (node.packageKey !== undefined)
    return node.checkout ? CONTEXT.localDependency : CONTEXT.dependency;
  if (node.kind !== undefined) return `${CONTEXT.code}.${node.kind}`;
  if (node.resource !== undefined) return CONTEXT.file;
  return undefined;
}

/** The project a row belongs to: the nearest ancestor that is a project. */
export function owningProject(
  node: ModuleNode | undefined,
): string | undefined {
  for (let at = node; at; at = at.parent)
    if (at.projectRoot !== undefined) return at.projectRoot;
  return undefined;
}

/** The file a row stands for: a project's manifest, a dependency's local checkout, a source, or a code element's file. */
export function rowFile(node: ModuleNode): string | undefined {
  if (node.projectRoot !== undefined)
    return path.join(node.projectRoot, "osprey.toml");
  if (node.checkout !== undefined)
    return path.resolve(owningProject(node) ?? "", node.checkout);
  return node.resource ?? node.location?.file;
}

/** The project's entry source from its manifest, or why there is none. */
export function projectEntry(
  root: string,
): { readonly file: string } | { readonly error: string } {
  const manifest = path.join(root, "osprey.toml");
  const entry = fs.existsSync(manifest)
    ? readManifest(fs.readFileSync(manifest, "utf8")).entry
    : undefined;
  return entry
    ? { file: path.resolve(root, entry) }
    : {
        error: `The project ${path.basename(root)} has no entry in its osprey.toml, so there is nothing to debug. Add entry = "main.osp" under [project].`,
      };
}

/** What a terminal action acts on: the project folder, or a single source. */
function taskTarget(node: ModuleNode): string | undefined {
  return node.projectRoot ?? node.resource;
}

function runTask(
  action: string,
  node: ModuleNode,
  compiler: () => string,
): Thenable<unknown> | undefined {
  const target = taskTarget(node);
  const args = TASK_ARGS[action];
  if (!target || !args) return undefined;
  const cwd = node.projectRoot ?? path.dirname(target);
  const folder =
    workspace.getWorkspaceFolder(Uri.file(cwd)) ?? TaskScope.Workspace;
  const name = `${ACTION_TITLES[action]} ${path.basename(target)}`;
  const task = new Task(
    { type: "osprey", action, target },
    folder,
    name,
    "osprey",
    new ProcessExecution(compiler(), args(target), { cwd }),
  );
  return tasks.executeTask(task);
}

async function debugRow(node: ModuleNode): Promise<void> {
  const found =
    node.projectRoot !== undefined
      ? projectEntry(node.projectRoot)
      : node.resource
        ? { file: node.resource }
        : undefined;
  if (!found) return;
  if ("error" in found) {
    void window.showErrorMessage(found.error);
    return;
  }
  const config = {
    type: "osprey",
    name: `Debug ${path.basename(found.file)}`,
    request: "launch",
    program: found.file,
    cwd: path.dirname(found.file),
  };
  if (
    !(await debug.startDebugging(
      workspace.getWorkspaceFolder(Uri.file(found.file)),
      config,
    ))
  ) {
    void window.showErrorMessage(
      `Osprey could not start debugging ${found.file}. The Osprey Debug output says why.`,
    );
  }
}

/** Open a code element at its name, then run an editor action there (references, rename). */
async function atElement(
  node: ModuleNode,
  open: (location: NonNullable<ModuleNode["location"]>) => Promise<void>,
  action: string,
): Promise<void> {
  if (!node.location) return;
  await open(node.location);
  await commands.executeCommand(action);
}

/** The 1-based line of `key`'s entry under `[dependencies]`, or 1 when the manifest does not list it. */
function dependencyLine(text: string, key: string): number {
  let table = "";
  for (const [index, line] of text.split(/\r?\n/).entries()) {
    const header = /^\s*\[([^\]]+)\]/.exec(line);
    if (header) table = header[1]?.trim() ?? "";
    else if (
      table === "dependencies" &&
      /^\s*(["']?)([^"'=\s]+)\1\s*=/.exec(line)?.[2] === key
    )
      return index + 1;
  }
  return 1;
}

/** A project's manifest, at a dependency's own entry when the row is one (#497). */
function openManifest(
  node: ModuleNode,
  open: (location: NonNullable<ModuleNode["location"]>) => Promise<void>,
): Promise<void> | undefined {
  const root = owningProject(node);
  if (!root) return undefined;
  const file = path.join(root, "osprey.toml");
  const line =
    node.packageKey !== undefined && fs.existsSync(file)
      ? dependencyLine(fs.readFileSync(file, "utf8"), node.packageKey)
      : 1;
  return open({ file, line, column: 0 });
}

/** Every menu command, by id: what each one does with the row it was invoked on. */
export function menuCommands(
  compiler: () => string,
  open: (location: NonNullable<ModuleNode["location"]>) => Promise<void>,
): Readonly<Record<string, (node: ModuleNode) => unknown>> {
  return {
    "osprey.modules.build": (node) => runTask("build", node, compiler),
    "osprey.modules.run": (node) => runTask("run", node, compiler),
    "osprey.modules.test": (node) => runTask("test", node, compiler),
    "osprey.modules.check": (node) => runTask("check", node, compiler),
    "osprey.modules.debug": (node) => debugRow(node),
    "osprey.modules.openManifest": (node) => openManifest(node, open),
    "osprey.modules.findReferences": (node) =>
      atElement(node, open, "editor.action.referenceSearch.trigger"),
    "osprey.modules.rename": (node) =>
      atElement(node, open, "editor.action.rename"),
    "osprey.modules.copyName": (node) =>
      env.clipboard.writeText(node.qualified ?? node.packageKey ?? node.label),
    "osprey.modules.copyPath": (node) => {
      const file = rowFile(node);
      return file && env.clipboard.writeText(node.projectRoot ?? file);
    },
    "osprey.modules.revealInExplorer": (node) => {
      const file = rowFile(node);
      return (
        file && commands.executeCommand("revealInExplorer", Uri.file(file))
      );
    },
    "osprey.modules.revealInOS": (node) => {
      const file = rowFile(node);
      return file && commands.executeCommand("revealFileInOS", Uri.file(file));
    },
    "osprey.modules.managePackagesFor": (node) => {
      const root = owningProject(node);
      return commands.executeCommand(
        "osprey.packages.open",
        root ? Uri.file(root) : undefined,
      );
    },
  };
}

/** Register every menu command. */
export function registerModuleMenus(
  context: ExtensionContext,
  compiler: () => string,
  open: (location: NonNullable<ModuleNode["location"]>) => Promise<void>,
): void {
  for (const [id, run] of Object.entries(menuCommands(compiler, open))) {
    context.subscriptions.push(
      commands.registerCommand(id, (node?: ModuleNode) =>
        node ? run(node) : undefined,
      ),
    );
  }
}
