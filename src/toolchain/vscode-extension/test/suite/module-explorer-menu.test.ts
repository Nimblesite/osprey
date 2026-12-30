import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as sinon from "sinon";
import * as vscode from "vscode";
import {
  ModuleExplorerProvider,
  projectChildren,
  type ModuleNode,
  type ProjectNode,
} from "../../client/src/module-explorer";
import {
  CONTEXT,
  menuCommands,
  projectEntry,
  TASK_ARGS,
} from "../../client/src/module-explorer-menu";
import { extensionRoot } from "./osprey-test-env";
import { activateWithServer } from "./profiler-kit";

type MenuEntry = {
  readonly command: string;
  readonly when?: string;
  readonly group?: string;
};

/** Whether a menu `when` clause holds for a Modules view row of `viewItem`. Only the forms package.json uses. */
function holds(when: string, viewItem: string | undefined): boolean {
  return when
    .split("&&")
    .map((clause) => clause.trim())
    .every((clause) => {
      const equal = /^(view|viewItem) == (\S+)$/.exec(clause);
      if (equal)
        return (
          (equal[1] === "view" ? "osprey.moduleExplorer" : viewItem) ===
          equal[2]
        );
      const regex = /^viewItem =~ \/(.+)\/$/.exec(clause);
      if (regex)
        return (
          viewItem !== undefined && new RegExp(regex[1] ?? "").test(viewItem)
        );
      return false;
    });
}

const MENUS: readonly MenuEntry[] = JSON.parse(
  fs.readFileSync(path.join(extensionRoot, "package.json"), "utf8"),
).contributes.menus["view/item/context"];

/** The commands a right-click on a row of `viewItem` shows, split into inline buttons and the context menu. */
function menuOf(viewItem: string | undefined): {
  inline: string[];
  menu: string[];
} {
  const shown = MENUS.filter(
    (entry) => entry.when && holds(entry.when, viewItem),
  );
  const name = (entry: MenuEntry) =>
    entry.command.replace(/^osprey\.modules\./, "");
  return {
    inline: shown
      .filter((entry) => entry.group?.startsWith("inline"))
      .map(name)
      .sort(),
    menu: shown
      .filter((entry) => !entry.group?.startsWith("inline"))
      .map(name)
      .sort(),
  };
}

function project(files: Record<string, string>): string {
  const root = fs.realpathSync(
    fs.mkdtempSync(path.join(os.tmpdir(), "osprey-menus-")),
  );
  for (const [file, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
    fs.writeFileSync(path.join(root, file), text);
  }
  return root;
}

function flatten(nodes: readonly ModuleNode[]): ModuleNode[] {
  return nodes.flatMap((node) => [node, ...flatten(node.children ?? [])]);
}

const LOCKED = {
  key: "@org/left",
  version: "1.0.0",
  present: true,
  dependencies: [],
  findings: [],
};

suite("Module Explorer menus [EDITOR-MODULE-EXPLORER-MENUS]", () => {
  teardown(() => sinon.restore());

  test("every row a user can act on has its menu, and each action acts on that row", async function () {
    this.timeout(180_000);
    const root = project({
      "osprey.toml":
        '[project]\nname = "menus"\nsource_roots = ["src"]\nentry = "src/main.osp"\n\n[dependencies]\n"@org/left" = { epoch = 1 }\n',
      "src/main.osp": 'fn greet() = "hi"\nprint(greet())\n',
      "src/helper.osp": 'print("helper")\n',
    });
    const bare = project({
      "osprey.toml": '[project]\nname = "bare"\nsource_roots = ["."]\n',
    });
    const main = path.join(root, "src", "main.osp");
    const helper = path.join(root, "src", "helper.osp");
    const owner: ProjectNode = { id: root, label: "menus", projectRoot: root };
    const rows = flatten(
      projectChildren(
        owner,
        {
          ok: {
            sources: [main, helper],
            declarations: [
              {
                kind: "module",
                name: "app::Main",
                source: main,
                line: 1,
                column: 0,
              },
              {
                kind: "function",
                name: "app::Main::greet",
                source: main,
                line: 1,
                column: 3,
              },
              {
                kind: "type",
                name: "app::Main::Shape",
                source: main,
                line: 2,
                column: 5,
              },
            ],
          },
        },
        {
          ok: {
            direct: ["@org/left"],
            packages: [LOCKED],
            findings: ["tree.no-lock"],
          },
        },
      ),
    );
    const find = (predicate: (node: ModuleNode) => boolean, what: string) => {
      const found = rows.find(predicate);
      assert.ok(found, `the ${what} row`);
      return found;
    };
    const module = find((node) => node.kind === "module", "module");
    const fn = find((node) => node.kind === "function", "function");
    const type = find((node) => node.kind === "type", "type");
    const file = find((node) => node.resource === helper, "loose file");
    const dependency = find(
      (node) => node.packageKey === "@org/left",
      "dependency",
    );
    const group = find(
      (node) => node.label === "Dependencies",
      "Dependencies group",
    );
    const noLock = find(
      (node) => node.label === "No lock file",
      "no-lock state",
    );

    // Each row's contextValue, as the tree hands it to VS Code.
    const tree = new ModuleExplorerProvider({
      projectRoots: () => [root],
      sourceGraph: async () => ({ error: "unused" }),
      packageGraph: async () => ({ error: "unused" }),
      plainSources: async () => [],
      hasUnsavedEdits: () => false,
      trusted: () => true,
    });
    const contextOf = (node: ModuleNode) => tree.getTreeItem(node).contextValue;
    assert.deepStrictEqual(
      [owner, file, module, fn, type, dependency, group, noLock].map(contextOf),
      [
        CONTEXT.project,
        CONTEXT.file,
        "ospreyCode.module",
        "ospreyCode.function",
        "ospreyCode.type",
        CONTEXT.dependency,
        undefined,
        undefined,
      ],
    );

    // The menu each row shows, inline and on right-click.
    const reveal = ["copyPath", "revealInExplorer", "revealInOS"];
    const runs = ["check", "debug", "run", "test"];
    assert.deepStrictEqual(menuOf(CONTEXT.project), {
      inline: ["debug", "managePackages", "run"],
      menu: [
        ...runs,
        "build",
        "managePackagesFor",
        "openManifest",
        ...reveal,
      ].sort(),
    });
    assert.deepStrictEqual(menuOf(CONTEXT.file), {
      inline: ["debug", "run"],
      menu: [...runs, ...reveal].sort(),
    });
    for (const kind of [
      "module",
      "function",
      "type",
      "namespace",
      "effect",
      "variable",
      "extern",
    ]) {
      assert.deepStrictEqual(
        menuOf(`ospreyCode.${kind}`),
        {
          inline: [],
          menu: ["copyName", "findReferences", "rename", ...reveal].sort(),
        },
        kind,
      );
    }
    assert.deepStrictEqual(menuOf(CONTEXT.dependency), {
      inline: [],
      menu: ["copyName", "managePackagesFor", "openManifest"],
    });
    // A dependency with a local checkout also reveals and copies that folder (#497).
    assert.deepStrictEqual(menuOf(CONTEXT.localDependency), {
      inline: [],
      menu: [
        "copyName",
        "copyPath",
        "managePackagesFor",
        "openManifest",
        "revealInOS",
      ],
    });
    assert.deepStrictEqual(
      menuOf(undefined),
      { inline: [], menu: [] },
      "a state row offers nothing",
    );
    for (const entry of MENUS.filter((item) =>
      item.when?.includes("osprey.moduleExplorer"),
    )) {
      assert.match(
        entry.when ?? "",
        /viewItem/,
        `${entry.command} names the rows it serves`,
      );
    }

    // Terminal actions run the compiler on the project folder, or on one source in its folder.
    const compiler = "/opt/osprey/bin/osprey";
    const opened: { file: string; line: number; column: number }[] = [];
    const actions = menuCommands(
      () => compiler,
      async (location) => {
        opened.push(location);
      },
    );
    const executed: vscode.Task[] = [];
    sinon.stub(vscode.tasks, "executeTask").callsFake(async (task) => {
      executed.push(task);
      return {} as vscode.TaskExecution;
    });
    for (const action of ["build", "run", "test", "check"]) {
      await actions[`osprey.modules.${action}`]?.(owner);
      if (action !== "build") await actions[`osprey.modules.${action}`]?.(file);
    }
    const ran = executed.map((task) => {
      const execution = task.execution as vscode.ProcessExecution;
      return [
        task.name,
        execution.process,
        execution.args,
        execution.options?.cwd,
      ];
    });
    assert.deepStrictEqual(ran, [
      [`Build ${path.basename(root)}`, compiler, ["build", root], root],
      [`Run ${path.basename(root)}`, compiler, [root, "--run"], root],
      ["Run helper.osp", compiler, [helper, "--run"], path.dirname(helper)],
      [`Test ${path.basename(root)}`, compiler, ["test", root], root],
      ["Test helper.osp", compiler, ["test", helper], path.dirname(helper)],
      [`Check ${path.basename(root)}`, compiler, [root, "--check"], root],
      ["Check helper.osp", compiler, [helper, "--check"], path.dirname(helper)],
    ]);
    assert.deepStrictEqual(Object.keys(TASK_ARGS).sort(), [
      "build",
      "check",
      "run",
      "test",
    ]);
    executed.length = 0;
    for (const node of [module, fn, dependency, group])
      await actions["osprey.modules.run"]?.(node);
    assert.deepStrictEqual(executed, [], "only projects and sources run");

    // Debug launches the project's entry, or the source itself; a project with no entry says how to add one.
    const launched: vscode.DebugConfiguration[] = [];
    const startDebugging = sinon
      .stub(vscode.debug, "startDebugging")
      .callsFake(async (_folder, config) => {
        launched.push(config as vscode.DebugConfiguration);
        return true;
      });
    const errors: string[] = [];
    sinon
      .stub(vscode.window, "showErrorMessage")
      .callsFake(async (message: string) => {
        errors.push(message);
        return undefined;
      });
    await actions["osprey.modules.debug"]?.(owner);
    await actions["osprey.modules.debug"]?.(file);
    await actions["osprey.modules.debug"]?.({
      id: bare,
      label: "bare",
      projectRoot: bare,
    });
    assert.deepStrictEqual(
      launched.map((config) => [
        config.type,
        config.request,
        config.program,
        config.cwd,
      ]),
      [
        ["osprey", "launch", main, path.dirname(main)],
        ["osprey", "launch", helper, path.dirname(helper)],
      ],
    );
    assert.strictEqual(errors.length, 1);
    assert.ok(
      errors[0]?.includes("has no entry") &&
        errors[0].includes('entry = "main.osp"'),
      errors[0],
    );
    assert.deepStrictEqual(projectEntry(root), { file: main });
    assert.ok("error" in projectEntry(bare));
    startDebugging.resolves(false);
    await actions["osprey.modules.debug"]?.(file);
    assert.ok(
      errors[1]?.includes(`could not start debugging ${helper}`),
      errors[1],
    );

    // Code elements open at their name, then the editor finds references or renames there.
    const invoked: unknown[][] = [];
    const execute = sinon
      .stub(vscode.commands, "executeCommand")
      .callsFake(async (...args: unknown[]) => {
        invoked.push(args);
        return undefined as never;
      });
    await actions["osprey.modules.findReferences"]?.(fn);
    await actions["osprey.modules.rename"]?.(type);
    await actions["osprey.modules.openManifest"]?.(owner);
    // A dependency opens its own entry in its project's manifest; one the manifest does not list opens the manifest (#497).
    await actions["osprey.modules.openManifest"]?.(dependency);
    await actions["osprey.modules.openManifest"]?.({
      ...dependency,
      id: "x",
      label: "@org/deep",
      packageKey: "@org/deep",
    });
    const toml = path.join(root, "osprey.toml");
    assert.deepStrictEqual(opened, [
      { file: main, line: 1, column: 3 },
      { file: main, line: 2, column: 5 },
      { file: toml, line: 1, column: 0 },
      { file: toml, line: 7, column: 0 },
      { file: toml, line: 1, column: 0 },
    ]);
    assert.deepStrictEqual(invoked, [
      ["editor.action.referenceSearch.trigger"],
      ["editor.action.rename"],
    ]);

    // Reveal acts on the row's file: the manifest for a project, the declaring source for a code element.
    invoked.length = 0;
    for (const node of [owner, file, fn]) {
      await actions["osprey.modules.revealInExplorer"]?.(node);
      await actions["osprey.modules.revealInOS"]?.(node);
    }
    const local = flatten(
      projectChildren(
        owner,
        { ok: { sources: [], declarations: [] } },
        {
          ok: {
            direct: ["@org/left"],
            packages: [{ ...LOCKED, override: "../left" }],
            findings: [],
          },
        },
      ),
    ).find((node) => node.packageKey === "@org/left");
    assert.strictEqual(local && contextOf(local), CONTEXT.localDependency);
    assert.strictEqual(
      contextOf(dependency),
      CONTEXT.dependency,
      "a registry dependency has no folder to reveal",
    );
    assert.ok(local, "the local dependency row");
    await actions["osprey.modules.revealInOS"]?.(local);
    await actions["osprey.modules.revealInOS"]?.(dependency);
    assert.deepStrictEqual(
      invoked.map(([id, uri]) => [
        id,
        (uri as { fsPath?: string } | undefined)?.fsPath,
      ]),
      [
        ["revealInExplorer", path.join(root, "osprey.toml")],
        ["revealFileInOS", path.join(root, "osprey.toml")],
        ["revealInExplorer", helper],
        ["revealFileInOS", helper],
        ["revealInExplorer", main],
        ["revealFileInOS", main],
        ["revealFileInOS", path.resolve(root, "../left")],
      ],
    );

    // Manage Packages opens the package manager on the row's own project, from a dependency too.
    invoked.length = 0;
    await actions["osprey.modules.managePackagesFor"]?.(dependency);
    await actions["osprey.modules.managePackagesFor"]?.(owner);
    assert.deepStrictEqual(
      invoked.map(([id, uri]) => [
        id,
        (uri as { fsPath?: string } | undefined)?.fsPath,
      ]),
      [
        ["osprey.packages.open", root],
        ["osprey.packages.open", root],
      ],
    );
    execute.restore();

    // Copy puts the qualified name, the package or the path on the clipboard.
    const copied = async (id: string, node: ModuleNode) => {
      await actions[id]?.(node);
      return vscode.env.clipboard.readText();
    };
    assert.strictEqual(
      await copied("osprey.modules.copyName", fn),
      "app::Main::greet",
    );
    assert.strictEqual(
      await copied("osprey.modules.copyName", type),
      "app::Main::Shape",
    );
    assert.strictEqual(
      await copied("osprey.modules.copyName", dependency),
      "@org/left",
    );
    assert.strictEqual(await copied("osprey.modules.copyPath", owner), root);
    assert.strictEqual(await copied("osprey.modules.copyPath", file), helper);
    assert.strictEqual(await copied("osprey.modules.copyPath", fn), main);

    // The activated extension registers every menu command, and a row passed to one reaches it.
    sinon.restore();
    await activateWithServer();
    const registered = new Set(await vscode.commands.getCommands(true));
    for (const id of Object.keys(actions))
      assert.ok(registered.has(id), `${id} is registered`);
    await vscode.commands.executeCommand("osprey.modules.copyName", fn);
    assert.strictEqual(
      await vscode.env.clipboard.readText(),
      "app::Main::greet",
    );
    for (const folder of [root, bare])
      fs.rmSync(folder, { recursive: true, force: true });
  });
});
