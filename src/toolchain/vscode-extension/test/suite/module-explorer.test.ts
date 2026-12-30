import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as sinon from "sinon";
import * as vscode from "vscode";
import {
  clientPackageGraph,
  compilerSourceGraph,
  isContained,
  ModuleExplorerProvider,
  openSource,
  parseSourceGraph,
  projectChildren,
  type ModuleExplorerDeps,
  type ModuleNode,
  type ProjectNode,
} from "../../client/src/module-explorer";
import {
  parsePackageGraph,
  type PackageGraph,
} from "../../client/src/module-packages";
import {
  manifestBroken,
  plainSources,
  workspaceProjects,
} from "../../client/src/module-projects";
import { runFrontendCommand } from "../../client/src/package-frontend";
import {
  extensionRoot,
  present,
  resolveBuiltOsprey,
  uriPath,
  writeStubExecutable,
} from "./osprey-test-env";
import { activateWithServer, connectEditorBrowser } from "./profiler-kit";

const labels = (nodes: readonly ModuleNode[]) =>
  nodes.map((node) => node.label);

/** Make `folder` the workspace folder of everything under it, as a single-folder workspace is. */
function stubWorkspaceFolder(folder: vscode.WorkspaceFolder): () => void {
  const owner = sinon
    .stub(vscode.workspace, "getWorkspaceFolder")
    .callsFake((uri: vscode.Uri) =>
      path.relative(folder.uri.fsPath, uri.fsPath).startsWith("..")
        ? undefined
        : folder,
    );
  const relative = sinon
    .stub(vscode.workspace, "asRelativePath")
    .callsFake((target: vscode.Uri | string) =>
      path
        .relative(
          folder.uri.fsPath,
          typeof target === "string" ? target : target.fsPath,
        )
        .split(path.sep)
        .join("/"),
    );
  return () => {
    owner.restore();
    relative.restore();
  };
}

function project(files: Record<string, string>): string {
  const root = fs.realpathSync(
    fs.mkdtempSync(path.join(os.tmpdir(), "osprey-modules-")),
  );
  for (const [file, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(root, file)), { recursive: true });
    fs.writeFileSync(path.join(root, file), text);
  }
  return root;
}

const fileEditors = () =>
  vscode.window.visibleTextEditors
    .filter((editor) => editor.document.uri.scheme === "file")
    .map((editor) => editor.document.uri.fsPath);

const LOCKED =
  '{"key":"@org/left","version":"1.0.0","present":true,"dependencies":[],"findings":[]}';
const MANIFEST =
  '[project]\nname = "demo"\nsource_roots = ["src"]\nentry = "src/main.ospml"\n';

suite("Module Explorer [EDITOR-MODULE-EXPLORER]", () => {
  const compiler = () => {
    const built = resolveBuiltOsprey();
    assert.ok(built, "build the Osprey compiler before this suite");
    return built;
  };
  const NO_LOCK = (direct: readonly string[]): PackageGraph => ({
    direct,
    packages: [],
    findings: ["tree.no-lock"],
  });
  const provider = (
    roots: string[],
    packages: readonly string[] | string,
    overrides: Partial<ModuleExplorerDeps> = {},
  ) =>
    new ModuleExplorerProvider({
      projectRoots: () => roots,
      sourceGraph: compilerSourceGraph(compiler),
      packageGraph: async () =>
        typeof packages === "string"
          ? { error: packages }
          : { ok: NO_LOCK(packages) },
      plainSources: async () => [],
      hasUnsavedEdits: () => false,
      trusted: () => true,
      ...overrides,
    });

  test("keyboard navigation selects projects, expands groups and returns to the parent", async function () {
    this.timeout(60000);
    await activateWithServer();
    const browser = await connectEditorBrowser();
    try {
      await vscode.commands.executeCommand("osprey.moduleExplorer.focus");
      const page = browser
        .contexts()
        .flatMap((context) => context.pages())
        .find((page) => page.url().includes("workbench"));
      assert.ok(page, "real VS Code workbench");
      const first = page.getByRole("treeitem", { name: /^first(?:,| |$)/ });
      const second = page.getByRole("treeitem", { name: /^second(?:,| |$)/ });
      await first.waitFor();
      await second.waitFor();
      assert.strictEqual(
        await page
          .getByRole("treeitem", { name: /^discipline(?:,| |$)/ })
          .count(),
        0,
        "a manifest with no [project] table is a package, never a project",
      );
      assert.strictEqual(
        await page.getByRole("treeitem", { name: /flock/ }).count(),
        0,
        "a gitignored leftover project never appears in the Modules view (#500)",
      );
      await page.keyboard.press("Home");
      await page.keyboard.press("ArrowDown");
      await second.and(page.locator(".focused")).waitFor();
      await page.keyboard.press("ArrowUp");
      await first.and(page.locator(".focused")).waitFor();
      await page.keyboard.press("ArrowRight");
      await first.and(page.locator('[aria-expanded="true"]')).waitFor();
      const tree = page.getByRole("tree").filter({ has: first });
      const children = tree.getByRole("treeitem", { level: 2 });
      await children.first().waitFor({ timeout: 15000 });
      await page.keyboard.press("ArrowDown");
      await children.and(page.locator(".focused")).waitFor();
      await page.keyboard.press("ArrowLeft");
      await first.and(page.locator(".focused")).waitFor();
      await page.keyboard.press("ArrowLeft");
      await first.and(page.locator('[aria-expanded="false"]')).waitFor();
    } finally {
      await browser.close();
    }
  });

  test("the real compiler's code tree: namespace, module and members with coloured icons and the editor's hover, across flavors", async () => {
    const root = project({
      "osprey.toml": MANIFEST,
      "src/main.ospml":
        '(** The whole app lives here. *)\nnamespace app\n\n(** Outer groups the inner values. *)\nmodule Outer\n    export module Inner\n        export one = 1\n    export keep x = x\n\neffect Counter\n    increment : int => Unit\n\nlimit = 3\n\nprint "${Outer::Inner::one} ${Outer::keep limit}"\n',
      "src/sub/deep.osp":
        "namespace app;\n\nmodule Deep {\n    export fn three() = 3\n}\n",
      "src/more.osp":
        "namespace app;\n\n\nmodule Extra {\n    export fn two() = 2\n    export type Shape = Circle | Square\n}\n\nextern fn strlen(s: string) -> int\n\nlet total = 0\n",
      "src/script.osp":
        "namespace app;\n\n// Notes kept beside the code, in no module.\n",
    });
    // The real server's hover is compared whole, so it gets as long as it needs; the 300 ms limit has its own test.
    const tree = provider([root], ["@org/left", "@org/right"], {
      hoverLimitMs: 60_000,
    });
    const [node] = await tree.getChildren();
    assert.ok(node, "the project node");
    assert.strictEqual(node.label, path.basename(root));
    assert.strictEqual(
      tree.getTreeItem(node).collapsibleState,
      vscode.TreeItemCollapsibleState.Collapsed,
    );

    const groups = await tree.getChildren(node);
    // Namespaces sit directly under the project (no Namespaces grouping node, #468); only a file in no module is listed beside them.
    assert.deepStrictEqual(
      labels(groups),
      ["Dependencies", "app", "script.osp"],
      "Dependencies comes first (#497)",
    );
    assert.ok(
      !labels(groups).includes("Namespaces"),
      "no Namespaces grouping node",
    );
    assert.ok(!labels(groups).includes("Sources"), "no Sources group");
    const [dependencies, mainApp, loose] = groups;
    assert.ok(
      mainApp && loose && dependencies,
      "Dependencies, the namespace and the loose file",
    );
    const child = async (parent: ModuleNode, label: string) => {
      const found = (await tree.getChildren(parent)).find(
        (item) => item.label === label,
      );
      assert.ok(found, `${label} under ${parent.label}`);
      return found;
    };
    const icon = (item: ModuleNode) => {
      const shown = tree.getTreeItem(item).iconPath as vscode.ThemeIcon;
      return [shown.id, shown.color?.id];
    };

    // project -> namespace -> module -> members: a module sits inside its namespace, never the reverse; folders and files are not code
    // elements, so a namespace three files in two folders share is one node.
    assert.strictEqual(tree.getParent(mainApp), node);
    const moreApp = mainApp;
    assert.deepStrictEqual(icon(mainApp), [
      "symbol-namespace",
      "symbolIcon.namespaceForeground",
    ]);
    assert.deepStrictEqual(labels(await tree.getChildren(mainApp)), [
      "Counter",
      "Deep",
      "Extra",
      "limit",
      "Outer",
      "strlen",
      "total",
    ]);
    const shown = async (parent: ModuleNode): Promise<ModuleNode[]> => {
      const kids = await tree.getChildren(parent);
      return [...kids, ...(await Promise.all(kids.map(shown))).flat()];
    };
    assert.ok(
      (await shown(mainApp)).every((item) => item.icon?.startsWith("symbol-")),
      "only code elements in the code tree",
    );
    const deep = await child(mainApp, "Deep");
    assert.deepStrictEqual(labels(await tree.getChildren(deep)), ["three"]);
    assert.strictEqual(
      deep.location?.file,
      path.join(root, "src", "sub", "deep.osp"),
    );
    const outer = await child(mainApp, "Outer");
    assert.deepStrictEqual(icon(outer), [
      "symbol-structure",
      "symbolIcon.moduleForeground",
    ]);
    assert.notStrictEqual(
      icon(outer)[0],
      icon(mainApp)[0],
      "a module never wears the namespace glyph",
    );
    assert.deepStrictEqual(labels(await tree.getChildren(outer)), [
      "Inner",
      "keep",
    ]);
    const inner = await child(outer, "Inner");
    assert.deepStrictEqual(labels(await tree.getChildren(inner)), ["one"]);
    assert.deepStrictEqual(icon(await child(inner, "one")), [
      "symbol-variable",
      "symbolIcon.variableForeground",
    ]);
    assert.deepStrictEqual(icon(await child(outer, "keep")), [
      "symbol-function",
      "symbolIcon.functionForeground",
    ]);
    assert.deepStrictEqual(icon(await child(mainApp, "Counter")), [
      "symbol-event",
      "symbolIcon.eventForeground",
    ]);
    assert.strictEqual((await child(mainApp, "Counter")).location?.line, 10);
    assert.strictEqual(
      tree.getTreeItem(await child(inner, "one")).collapsibleState,
      vscode.TreeItemCollapsibleState.None,
    );

    const extra = await child(moreApp, "Extra");
    assert.deepStrictEqual(labels(await tree.getChildren(extra)), [
      "Shape",
      "two",
    ]);
    assert.deepStrictEqual(icon(await child(extra, "Shape")), [
      "symbol-class",
      "symbolIcon.classForeground",
    ]);
    assert.deepStrictEqual(icon(await child(moreApp, "strlen")), [
      "symbol-interface",
      "symbolIcon.interfaceForeground",
    ]);
    assert.strictEqual(
      extra.location?.file,
      path.join(root, "src", "more.osp"),
    );
    assert.strictEqual(extra.location?.line, 4);
    assert.strictEqual(tree.getParent(extra), moreApp);
    assert.strictEqual(tree.getParent(moreApp), node);

    // The sort button cycles alphabetical -> source order -> kind, as SharpLsp's does.
    assert.strictEqual(tree.sortOrder, "alphabetical");
    assert.strictEqual(tree.nextSort(), "source");
    assert.deepStrictEqual(labels(await tree.getChildren(mainApp)), [
      "Outer",
      "Counter",
      "limit",
      "Extra",
      "strlen",
      "total",
      "Deep",
    ]);
    assert.deepStrictEqual(labels(await tree.getChildren(outer)), [
      "Inner",
      "keep",
    ]);
    assert.strictEqual(tree.nextSort(), "kind");
    assert.deepStrictEqual(labels(await tree.getChildren(mainApp)), [
      "Deep",
      "Extra",
      "Outer",
      "Counter",
      "strlen",
      "limit",
      "total",
    ]);
    assert.deepStrictEqual(labels(await tree.getChildren(extra)), [
      "Shape",
      "two",
    ]);
    assert.strictEqual(tree.nextSort(), "alphabetical");
    assert.deepStrictEqual(labels(await tree.getChildren(mainApp)), [
      "Counter",
      "Deep",
      "Extra",
      "limit",
      "Outer",
      "strlen",
      "total",
    ]);

    // The filter keeps what matches, case-insensitively, and the scopes that lead to it.
    tree.filterBy("THR");
    assert.strictEqual(tree.filterText, "thr");
    assert.deepStrictEqual(labels(await tree.getChildren(node)), [
      "Dependencies",
      "app",
      "script.osp",
    ]);
    assert.deepStrictEqual(labels(await tree.getChildren(mainApp)), ["Deep"]);
    assert.deepStrictEqual(labels(await tree.getChildren(deep)), ["three"]);
    tree.filterBy("o");
    assert.deepStrictEqual(
      labels(await tree.getChildren(mainApp)),
      ["Counter", "Extra", "Outer", "total"],
      "Extra stays for its member two",
    );
    assert.deepStrictEqual(labels(await tree.getChildren(outer)), ["Inner"]);
    tree.nextSort();
    assert.deepStrictEqual(
      labels(await tree.getChildren(mainApp)),
      ["Outer", "Counter", "Extra", "total"],
      "sort applies to filtered rows",
    );
    tree.nextSort();
    tree.nextSort();
    tree.filterBy("zzz");
    const none = present(
      (await tree.getChildren(node))[1],
      "the no-matches row (after Dependencies)",
    );
    assert.deepStrictEqual(
      [none.label, none.description, none.icon],
      ["No matches", "zzz", "info"],
      "a filter that hides all says so",
    );
    tree.filterBy("  ");
    assert.strictEqual(tree.filterText, "");
    assert.deepStrictEqual(labels(await tree.getChildren(mainApp)), [
      "Counter",
      "Deep",
      "Extra",
      "limit",
      "Outer",
      "strlen",
      "total",
    ]);
    assert.deepStrictEqual(
      labels(await tree.getChildren(node)),
      ["Dependencies", "app", "script.osp"],
      "clearing the filter restores the project's rows",
    );
    assert.strictEqual(
      (await child(moreApp, "strlen")).location?.file,
      path.join(root, "src", "more.osp"),
    );
    assert.strictEqual(
      (await child(mainApp, "limit")).location?.file,
      path.join(root, "src", "main.ospml"),
    );

    // A member's tree hover is the editor's own hover at its name, word for word.
    await activateWithServer();
    const registered = await vscode.commands.getCommands(true);
    const manifest = JSON.parse(
      fs.readFileSync(path.join(extensionRoot, "package.json"), "utf8"),
    );
    const titleBar = manifest.contributes.menus["view/title"].filter(
      (entry: { when: string }) =>
        entry.when.includes("view == osprey.moduleExplorer"),
    );
    for (const [command, when] of [
      [
        "osprey.modules.sortAlphabetical",
        "osprey.modules.sortOrder == alphabetical",
      ],
      ["osprey.modules.sortSource", "osprey.modules.sortOrder == source"],
      ["osprey.modules.sortKind", "osprey.modules.sortOrder == kind"],
      ["osprey.modules.filter", "view == osprey.moduleExplorer"],
      ["osprey.modules.clearFilter", "osprey.modules.filtered"],
    ]) {
      assert.ok(command && when, "a title-bar command and its when clause");
      assert.ok(registered.includes(command), `${command} is registered`);
      assert.ok(
        titleBar.some(
          (entry: { command: string; when: string }) =>
            entry.command === command && entry.when.includes(when),
        ),
        `${command} is a title-bar button shown when ${when}`,
      );
    }
    for (const [scope, name, line] of [
      [outer, "keep", 7],
      [extra, "two", 4],
      [mainApp, "limit", 12],
    ] as const) {
      const member = await child(scope, name);
      const document = await vscode.workspace.openTextDocument(
        member.location?.file ?? "",
      );
      const at = new vscode.Position(
        line,
        document.lineAt(line).text.indexOf(name),
      );
      const editor = await vscode.commands.executeCommand<vscode.Hover[]>(
        "vscode.executeHoverProvider",
        document.uri,
        at,
      );
      const expected = editor
        .flatMap((hover) => hover.contents)
        .map((part) => (typeof part === "string" ? part : part.value))
        .join("\n\n---\n\n");
      assert.ok(
        expected.includes(name),
        `the editor hovers ${name}: ${expected}`,
      );
      const item = tree.getTreeItem(member);
      // VS Code resolves only what getTreeItem left undefined, so a preset tooltip would hide the editor's hover.
      assert.strictEqual(
        item.tooltip,
        undefined,
        `${name} leaves its tooltip for the editor's hover`,
      );
      const resolved = await tree.resolveTreeItem(item, member);
      assert.strictEqual(
        (resolved.tooltip as vscode.MarkdownString | undefined)?.value,
        expected,
        name,
      );
    }
    // Namespaces and modules hover as the editor does at their names, with their docs.
    for (const [scope, line, words] of [
      [mainApp, 1, "The whole app lives here."],
      [outer, 4, "Outer groups the inner values."],
    ] as const) {
      const document = await vscode.workspace.openTextDocument(
        scope.location?.file ?? "",
      );
      const at = new vscode.Position(
        line,
        document.lineAt(line).text.indexOf(scope.label),
      );
      const editor = await vscode.commands.executeCommand<vscode.Hover[]>(
        "vscode.executeHoverProvider",
        document.uri,
        at,
      );
      const expected = editor
        .flatMap((hover) => hover.contents)
        .map((part) => (typeof part === "string" ? part : part.value))
        .join("\n\n---\n\n");
      assert.ok(
        expected.includes(words),
        `the editor hovers ${scope.label} with its docs: ${expected}`,
      );
      const item = tree.getTreeItem(scope);
      assert.strictEqual(
        item.tooltip,
        undefined,
        `${scope.label} leaves its tooltip for the editor's hover`,
      );
      const resolved = await tree.resolveTreeItem(item, scope);
      assert.strictEqual(
        (resolved.tooltip as vscode.MarkdownString | undefined)?.value,
        expected,
        scope.label,
      );
    }

    // A source row is its file name, its folder beside it and the icon theme's icon for its type (#445).
    assert.strictEqual(
      tree.getParent(loose),
      node,
      "the loose file sits directly under its project",
    );
    assert.deepStrictEqual(
      await tree.getChildren(loose),
      [],
      "a file row has no children",
    );
    for (const row of [loose]) {
      const item = tree.getTreeItem(row);
      assert.deepStrictEqual(
        [item.resourceUri?.fsPath, item.iconPath],
        [row.location?.file, undefined],
        `${row.label} takes the theme's file icon`,
      );
      assert.strictEqual(
        row.description,
        vscode.workspace.asRelativePath(
          path.dirname(row.location?.file ?? ""),
          false,
        ),
      );
    }
    assert.deepStrictEqual(labels(await tree.getChildren(dependencies)), [
      "No lock file",
      "@org/left",
      "@org/right",
    ]);
    assert.strictEqual(
      await tree.sourceNode(path.join(root, "src", "script.osp")),
      loose,
      "revealing a loose file finds its row",
    );
    const revealed = await tree.sourceNode(path.join(root, "src", "more.osp"));
    assert.deepStrictEqual(
      [revealed?.label, revealed?.kind],
      ["Extra", "module"],
      "revealing a module's file finds its module",
    );

    // Selecting a module opens its file at its declaration.
    const command = tree.getTreeItem(extra).command;
    assert.strictEqual(command?.command, "osprey.modules.open");
    await openSource(command.arguments?.[0], [root]);
    const editor = vscode.window.activeTextEditor;
    assert.strictEqual(
      editor?.document.uri.fsPath,
      uriPath(path.join(root, "src", "more.osp")),
    );
    assert.strictEqual(editor?.selection.active.line, 3);

    // A refresh after an edit answers the new membership, and the ids stay put.
    fs.writeFileSync(
      path.join(root, "src", "more.osp"),
      "namespace app;\n\nmodule Renamed {\n    export fn two() = 2\n}\n",
    );
    tree.refresh();
    const again = await tree.getChildren(node);
    const againApp = present(
      again[1],
      "the refreshed namespace node, after Dependencies",
    );
    assert.strictEqual(againApp.id, mainApp.id);
    assert.deepStrictEqual(labels(await tree.getChildren(againApp)), [
      "Counter",
      "Deep",
      "limit",
      "Outer",
      "Renamed",
    ]);
    await vscode.commands.executeCommand("workbench.action.closeActiveEditor");
    // Windows holds the just-closed editor's file for a moment.
    fs.rmSync(root, {
      recursive: true,
      force: true,
      maxRetries: 10,
      retryDelay: 100,
    });
  });

  // #445: thirty projects called `tests` must read apart, sort, show their own files first without `../`,
  // and hover their manifest.
  test("projects are named, described, sorted and hovered from their manifests; sources read as files", async () => {
    const workspaceRoot = project({
      "core/src/shared.osp": "namespace core;\n\nfn one() = 1\n",
      "core/osprey.toml": '[project]\nname = "core"\nsource_roots = ["src"]\n',
      "cli/tests/osprey.toml":
        '[project]\nname = "tests"\nsource_roots = ["src", "../../core/src"]\nentry = "src/main.osp"\n',
      "cli/tests/src/main.osp": 'namespace cli_tests;\n\nprint("cli")\n',
      "cli/tests/src/a_tests.osp": "namespace cli_tests;\n\nfn two() = 2\n",
      "api/tests/osprey.toml":
        '[project]\nname = "tests"\nsource_roots = ["src"]\n',
      "api/tests/src/main.osp": "namespace api_tests;\n\nfn three() = 3\n",
      "report/osprey.toml":
        '[project]\nname = "report"\nsource_roots = ["src"]\nentry = "src/main.osp"\n\n' +
        '[package]\nname = "@demo/report"\nversion = "1.2.0"\nsummary = "Reports for the sample registry" # shown beside it\n\n' +
        '[dependencies]\n"@osprey/json" = "1"\nfs = { path = "../fs" }\n\n[system.python]\ncapability = "python/interop"\n',
      "report/src/main.osp": "namespace report;\n\nfn four() = 4\n",
    });
    const folder = {
      uri: vscode.Uri.file(workspaceRoot),
      name: "packages",
      index: 0,
    } satisfies vscode.WorkspaceFolder;
    const restore = stubWorkspaceFolder(folder);
    try {
      const roots = ["report", "cli/tests", "core", "api/tests"].map((dir) =>
        path.join(workspaceRoot, dir),
      );
      const tree = provider(roots, []);
      const projects = await tree.getChildren();
      assert.deepStrictEqual(
        labels(projects),
        ["@demo/report", "api/tests", "cli/tests", "core"],
        "alphabetical by name, every name unique",
      );
      assert.deepStrictEqual(
        projects.map((node) => node.description),
        ["Reports for the sample registry", undefined, undefined, undefined],
        "a summary describes its project; a path label needs no description, and no row shows an absolute path",
      );
      tree.sortOrder = "source";
      assert.deepStrictEqual(
        labels(await tree.getChildren()),
        ["api/tests", "cli/tests", "core", "@demo/report"],
        "Source order is path order",
      );
      tree.sortOrder = "alphabetical";

      const report = present(projects[0], "the report project");
      const hover = tree.getTreeItem(report).tooltip;
      assert.ok(
        hover instanceof vscode.MarkdownString,
        "a project hovers as Markdown",
      );
      for (const line of [
        "**@demo/report** 1.2.0",
        "Reports for the sample registry",
        "Manifest: `report/osprey.toml`",
        "Entry: `src/main.osp`",
        "Source roots: `src`",
        "Dependencies: `@osprey/json`, `fs`",
        "Capabilities: `python/interop`",
      ]) {
        assert.ok(
          hover.value.includes(line),
          `the hover shows ${line}: ${hover.value}`,
        );
      }
      const bare = tree.getTreeItem(present(projects[3], "the core project"))
        .tooltip as vscode.MarkdownString;
      assert.ok(
        bare.value.includes("Dependencies: none") &&
          !bare.value.includes("Entry:"),
        bare.value,
      );

      const cli = present(projects[2], "the cli tests project");
      const children = await tree.getChildren(cli);
      // None of these files declares a module, so each is listed directly under the project beside its namespaces, with no Namespaces or Sources group.
      assert.deepStrictEqual(
        labels(children),
        [
          "Dependencies",
          "cli_tests",
          "core",
          "a_tests.osp",
          "main.osp",
          "shared.osp",
        ],
        "Dependencies, then namespaces, own sources first, then the shared root",
      );
      const rows = children.slice(3, 6);
      assert.deepStrictEqual(
        rows.map((row) => row.description),
        ["cli/tests/src", "cli/tests/src", "core/src"],
      );
      assert.ok(
        rows.every(
          (row) =>
            !row.label.includes("..") && !row.description?.includes(".."),
        ),
        "no source reads as ../",
      );
      assert.ok(
        rows.every((row) => row.parent === cli),
        "each file sits directly under its project",
      );
    } finally {
      restore();
      fs.rmSync(workspaceRoot, { recursive: true, force: true });
    }
  });

  test("failures show as failures, never as an empty project", async () => {
    const broken = project({
      "osprey.toml": MANIFEST,
      "src/main.ospml": "module\n",
    });
    const tree = provider([broken], "The package client is not installed.");
    const fired: Array<ModuleNode | undefined> = [];
    const sub = tree.onDidChangeTreeData((target) => fired.push(target));
    const [node] = await tree.getChildren();
    const groups = await tree.getChildren(node);
    assert.deepStrictEqual(
      fired,
      [],
      "expanding a failing project must not synchronously fire a root refresh mid-expand",
    );
    await new Promise((resolve) => setTimeout(resolve, 10));
    assert.deepStrictEqual(
      fired,
      [node],
      "a newly failed project repaints only itself after getChildren resolves",
    );
    sub.dispose();
    assert.deepStrictEqual(labels(groups), ["Analysis failed", "Dependencies"]);
    const failedGroup = present(groups[0], "the failed group");
    assert.ok(
      failedGroup.description?.includes("main.ospml"),
      failedGroup.description,
    );
    assert.deepStrictEqual(
      [failedGroup.location?.file, failedGroup.location?.line],
      [path.join(broken, "src", "main.ospml"), 1],
      "Analysis failed opens the first reported line (#598)",
    );
    const failedItem = tree.getTreeItem(present(node, "the broken project"));
    assert.strictEqual(
      (failedItem.iconPath as vscode.ThemeIcon).id,
      "error",
      "a project whose analysis failed is red, collapsed too (#598)",
    );
    assert.strictEqual(
      ((failedItem.iconPath as vscode.ThemeIcon).color as vscode.ThemeColor).id,
      "list.errorForeground",
    );
    const iconOf = (row: ModuleNode | undefined) =>
      (
        tree.getTreeItem(present(row, "a project row"))
          .iconPath as vscode.ThemeIcon
      ).id;
    tree.filterBy("main");
    assert.strictEqual(
      iconOf((await tree.getChildren())[0]),
      "error",
      "a failed project stays red when the tree repaints (#598)",
    );
    tree.filterBy("");
    tree.refresh();
    assert.strictEqual(
      iconOf((await tree.getChildren())[0]),
      "project",
      "a refresh forgets it until the project loads again, so a fixed project is never left red",
    );
    await tree.getChildren(
      present((await tree.getChildren())[0], "the reloaded project"),
    );
    assert.strictEqual(
      iconOf((await tree.getChildren())[0]),
      "error",
      "and red again once it loads and still fails",
    );

    // A manifest the language server reports broken is red before the project is ever expanded (#598).
    const reported = new Set([broken]);
    const unexpanded = provider([broken, "/healthy"], [], {
      manifestBroken: (root) => reported.has(root),
    });
    const iconsById = async () =>
      Object.fromEntries(
        (await unexpanded.getChildren()).map((row) => [row.id, iconOf(row)]),
      );
    assert.deepStrictEqual(await iconsById(), {
      [broken]: "error",
      "/healthy": "project",
    });
    const repainted: Array<ModuleNode | undefined> = [];
    const repaintSub = unexpanded.onDidChangeTreeData((target) =>
      repainted.push(target),
    );
    const takeRepainted = () => repainted.splice(0, repainted.length);
    unexpanded.repaint();
    assert.deepStrictEqual(
      takeRepainted(),
      [],
      "repaint with unchanged manifest diagnostics fires nothing",
    );
    reported.clear();
    unexpanded.repaint();
    const restored = takeRepainted();
    assert.strictEqual(
      restored.length,
      1,
      "repaint fires only the project whose manifest status changed",
    );
    assert.strictEqual(restored[0]?.id, broken);
    assert.strictEqual(
      iconOf(restored[0]),
      "project",
      "fixed manifest restores the project icon in place",
    );
    reported.add(broken);
    unexpanded.repaint();
    const brokenAgain = takeRepainted();
    assert.strictEqual(brokenAgain.length, 1);
    assert.strictEqual(
      iconOf(brokenAgain[0]),
      "error",
      "broken manifest paints the project red in place",
    );
    repaintSub.dispose();
    reported.clear();
    assert.deepStrictEqual(
      await iconsById(),
      { [broken]: "project", "/healthy": "project" },
      "and plain again once it is fixed",
    );
    const manifestUri = vscode.Uri.file(path.join(broken, "osprey.toml"));
    const lsp = vscode.languages.createDiagnosticCollection(
      "osprey-test-manifest",
    );
    assert.strictEqual(
      manifestBroken(broken),
      false,
      "no diagnostics, not broken",
    );
    lsp.set(manifestUri, [
      new vscode.Diagnostic(
        new vscode.Range(2, 0, 2, 5),
        "unknown",
        vscode.DiagnosticSeverity.Warning,
      ),
    ]);
    assert.strictEqual(
      manifestBroken(broken),
      false,
      "a warning alone is not broken",
    );
    lsp.set(manifestUri, [
      new vscode.Diagnostic(
        new vscode.Range(2, 0, 2, 5),
        "bad value",
        vscode.DiagnosticSeverity.Error,
      ),
    ]);
    assert.strictEqual(
      manifestBroken(broken),
      true,
      "an error on osprey.toml is broken",
    );
    assert.strictEqual(
      manifestBroken("/healthy"),
      false,
      "only that project's manifest counts",
    );
    lsp.dispose();

    // A manifest the compiler cannot read opens at its own line.
    const badManifest = project({
      "osprey.toml": '[project]\nname = "demo"\nsource_roots = 5\n',
      "src/main.ospml": 'print "x"\n',
    });
    const manifestTree = provider([badManifest], []);
    const [manifestNode] = await manifestTree.getChildren();
    const [manifestFailed] = await manifestTree.getChildren(
      present(manifestNode, "the bad-manifest project"),
    );
    assert.strictEqual(
      present(manifestFailed, "its failure row").label,
      "Analysis failed",
    );
    assert.deepStrictEqual(
      [manifestFailed?.location?.file, manifestFailed?.location?.line],
      [path.join(badManifest, "osprey.toml"), 3],
    );
    fs.rmSync(badManifest, { recursive: true, force: true });
    const healthy = projectChildren(
      { id: "p", label: "p", projectRoot: "/p" },
      { error: "The compiler answered no source graph." },
      { ok: NO_LOCK([]) },
    );
    assert.strictEqual(
      healthy[0]?.location,
      undefined,
      "a failure naming no line opens nothing",
    );
    const [state] = await tree.getChildren(
      present(groups[1], "the Dependencies group"),
    );
    assert.ok(state, "the dependency state row");
    assert.strictEqual(state.label, "Dependencies unavailable");
    assert.strictEqual(
      state.description,
      "The package client is not installed.",
    );

    const missing = await compilerSourceGraph(() =>
      path.join(broken, "no-such-compiler"),
    )(broken);
    assert.ok(
      "error" in missing && missing.error.includes("ENOENT"),
      "a missing compiler is named by its spawn error",
    );
    const silent = writeStubExecutable(
      path.join(broken, "silent-compiler"),
      "",
    );
    assert.deepStrictEqual(
      await compilerSourceGraph(() => silent)(broken),
      { error: "The compiler answered no source graph." },
      "a compiler that succeeds without a graph is a failure, not an empty project",
    );
    fs.rmSync(broken, { recursive: true, force: true });

    // An untrusted workspace runs nothing, says why, and can still navigate its files.
    let ran = false;
    const untrusted = provider(["/project"], [], {
      sourceGraph: async () => {
        ran = true;
        return { error: "ran" };
      },
      packageGraph: async () => {
        ran = true;
        return { error: "ran" };
      },
      plainSources: async () => ["/project/b.osp", "/project/a.osp"],
      trusted: () => false,
    });
    const [only] = await untrusted.getChildren();
    assert.ok(only, "the untrusted project node");
    const shown = await untrusted.getChildren(only);
    // Without analysis no file is known to be in a module, so every file is listed directly under the project.
    assert.deepStrictEqual(labels(shown), [
      "Analysis needs a trusted workspace",
      "a.osp",
      "b.osp",
    ]);
    assert.ok(
      shown
        .slice(1)
        .every((row) => row.parent === only && row.location?.line === 1),
      "files open at their first line",
    );
    assert.strictEqual(ran, false);
    const bare: ModuleNode = { id: "/project/bare", label: "bare" };
    const leaf = untrusted.getTreeItem(bare);
    assert.deepStrictEqual(
      [leaf.collapsibleState, leaf.iconPath, leaf.contextValue, leaf.command],
      [vscode.TreeItemCollapsibleState.None, undefined, undefined, undefined],
      "a bare node is an inert leaf",
    );
    assert.deepStrictEqual(
      await untrusted.getChildren(bare),
      [],
      "and has no children",
    );

    // Unsaved edits are stated, not hidden behind a clean answer.
    const stale = project({
      "osprey.toml": MANIFEST,
      "src/main.ospml": 'print "x"\n',
    });
    const dirty = provider([stale], [], { hasUnsavedEdits: () => true });
    const [staleNode] = await dirty.getChildren();
    assert.strictEqual(
      labels(await dirty.getChildren(staleNode))[0],
      "Unsaved edits are not analysed",
    );
    fs.rmSync(stale, { recursive: true, force: true });
  });

  test("navigation stays inside the authorized roots, through symlinks too", async () => {
    const inside = project({ "a.osp": "print(1)\n" });
    const outside = project({ "secret.osp": "print(2)\n" });
    fs.symlinkSync(
      path.join(outside, "secret.osp"),
      path.join(inside, "link.osp"),
    );
    assert.ok(isContained(path.join(inside, "a.osp"), [inside]));
    assert.ok(!isContained(path.join(outside, "secret.osp"), [inside]));
    assert.ok(!isContained(path.join(inside, "link.osp"), [inside]));
    assert.ok(
      !isContained(
        path.join(inside, "..", path.basename(outside), "secret.osp"),
        [inside],
      ),
    );
    assert.ok(!isContained(path.join(inside, "missing.osp"), [inside]));
    assert.ok(!isContained(inside, [inside]));

    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    await openSource(
      { file: path.join(outside, "secret.osp"), line: 1, column: 0 },
      [inside],
    );
    assert.deepStrictEqual(fileEditors(), [], "an escape opens nothing");
    await openSource({ file: path.join(inside, "a.osp"), line: 1, column: 0 }, [
      inside,
    ]);
    assert.deepStrictEqual(fileEditors(), [
      uriPath(path.join(inside, "a.osp")),
    ]);
    await vscode.commands.executeCommand("workbench.action.closeAllEditors");
    fs.rmSync(inside, {
      recursive: true,
      force: true,
      maxRetries: 10,
      retryDelay: 100,
    });
    fs.rmSync(outside, {
      recursive: true,
      force: true,
      maxRetries: 10,
      retryDelay: 100,
    });
  });

  test("the real package client answers per project, and a manifest change shows after a refresh", async () => {
    const client = path.resolve(
      extensionRoot,
      "..",
      "..",
      "..",
      "target",
      process.platform === "win32" ? "osprey-pkg.exe" : "osprey-pkg",
    );
    assert.ok(
      fs.existsSync(client),
      "build target/osprey-pkg before this suite",
    );
    const frontend = {
      run: (command: string, cwd: string) =>
        runFrontendCommand(client, command, cwd),
    };
    const manifest = (deps: string) =>
      `[project]\nname = "demo"\nsource_roots = ["src"]\ndefault_namespace = "demo"\n\n[dependencies]\n${deps}`;
    const source = { "src/main.ospml": 'print "x"\n' };
    const first = project({ ...source, "osprey.toml": manifest("") });
    const second = project({
      ...source,
      "osprey.toml": manifest('"@org/other" = { epoch = 1 }\n'),
    });
    const tree = provider([first, second], [], {
      packageGraph: clientPackageGraph(frontend),
    });
    const dependencies = async (node: ModuleNode) => {
      const groups = await tree.getChildren(node);
      return tree.getChildren(
        groups.find((group) => group.label === "Dependencies"),
      );
    };

    // Two projects in one workspace answer independently.
    const roots = await tree.getChildren();
    const one = roots.find((node) => node.projectRoot === first);
    const two = roots.find((node) => node.projectRoot === second);
    assert.ok(one && two, "both projects");
    assert.deepStrictEqual(labels(await dependencies(one)), [
      "No dependencies",
    ]);
    assert.deepStrictEqual(labels(await dependencies(two)), [
      "No lock file",
      "@org/other",
    ]);
    assert.strictEqual(
      present((await dependencies(two))[1], "the @org/other row").description,
      "epoch 1 · direct · not locked",
    );

    // An edit made outside the view shows after a refresh.
    fs.writeFileSync(
      path.join(first, "osprey.toml"),
      manifest('"@org/added" = { epoch = 2 }\n'),
    );
    assert.deepStrictEqual(
      labels(await dependencies(one)),
      ["No dependencies"],
      "the loaded answer holds until a refresh",
    );
    tree.refresh();
    assert.deepStrictEqual(labels(await dependencies(one)), [
      "No lock file",
      "@org/added",
    ]);
    assert.deepStrictEqual(labels(await dependencies(two)), [
      "No lock file",
      "@org/other",
    ]);

    // A manifest the client rejects is that client's error, never an empty list.
    fs.writeFileSync(path.join(first, "osprey.toml"), "[project]\n");
    tree.refresh();
    const broken = present(
      (await dependencies(one))[0],
      "the failed Dependencies group",
    );
    assert.strictEqual(broken.label, "Dependencies unavailable");
    assert.ok((broken.description ?? "").length > 0);
    fs.rmSync(first, { recursive: true, force: true });
    fs.rmSync(second, { recursive: true, force: true });
  });

  test("the locked graph nests dependencies and shows what verification found", () => {
    const owner: ProjectNode = { id: "p", label: "p", projectRoot: "/p" };
    const moduleFile = {
      kind: "module",
      name: "app::M",
      source: "/p/m.osp",
      line: 3,
      column: 0,
    };
    const source = {
      ok: { sources: ["/p/a.osp", "/p/m.osp"], declarations: [moduleFile] },
    };
    const [none, modules, loose, extra] = projectChildren(owner, source, {
      ok: { direct: [], packages: [], findings: [] },
    });
    assert.ok(
      modules && loose && none,
      "Dependencies, the declaration and the loose file",
    );
    assert.strictEqual(modules.label, "app::M");
    assert.strictEqual(
      extra,
      undefined,
      "the module's file is not listed again",
    );
    assert.strictEqual(
      projectChildren(
        owner,
        { ok: { sources: ["/p/a.osp"], declarations: [] } },
        { ok: NO_LOCK([]) },
      )[1]?.label,
      "No declarations",
      "files alone are not code elements",
    );
    const empty = present(
      projectChildren(
        owner,
        { ok: { sources: [], declarations: [] } },
        { ok: NO_LOCK([]) },
      )[1],
      "the empty project notice",
    );
    assert.strictEqual(empty.label, "No sources");
    assert.deepStrictEqual(
      [loose.label, loose.parent, loose.location?.file],
      ["a.osp", owner, "/p/a.osp"],
      "a file in no module sits under the project",
    );
    assert.deepStrictEqual(labels(none.children ?? []), ["No dependencies"]);

    const clean = { dependencies: [], findings: [], present: true };
    const graph: PackageGraph = {
      direct: ["@org/a", "@org/unlocked"],
      findings: ["verify.lock"],
      packages: [
        {
          ...clean,
          key: "@org/a",
          version: "e1.r2",
          dependencies: ["@org/b", "@org/gone"],
        },
        {
          ...clean,
          key: "@org/b",
          version: "e3.r0",
          dependencies: ["@org/a"],
          findings: ["verify.digest"],
        },
        {
          ...clean,
          key: "@org/gone",
          version: "e1.r0",
          findings: ["verify.missing"],
          present: false,
        },
      ],
    };
    const dependencies = present(
      projectChildren(owner, source, { ok: graph })[0],
      "the Dependencies group",
    );
    const [global, a, unlocked] = dependencies.children ?? [];
    assert.ok(global && a && unlocked, "the three top-level rows");
    assert.strictEqual(global.description, "verify.lock");
    assert.strictEqual(a.description, "e1.r2 · direct");
    assert.strictEqual(a.icon, "package");
    assert.strictEqual(unlocked.description, "not locked · direct");
    assert.deepStrictEqual(
      [unlocked.icon, unlocked.color],
      ["package", "symbolIcon.packageForeground"],
      "unlocked is a state, not a warning (#497)",
    );
    assert.strictEqual(
      a.color,
      "symbolIcon.packageForeground",
      "a dependency's icon carries a theme colour",
    );
    const [b, gone] = a.children ?? [];
    assert.ok(b && gone, "both transitive rows");
    assert.strictEqual(b.description, "e3.r0 · transitive · verify.digest");
    assert.strictEqual(b.icon, "warning");
    assert.strictEqual(
      b.tooltip,
      "Locked at e3.r0\nTransitive dependency\nverify.digest",
      "a dependency's hover says what it is (#497)",
    );
    assert.strictEqual(a.tooltip, "Locked at e1.r2\nDirect dependency");
    assert.deepStrictEqual(b.children, [], "a cycle back to @org/a stops");
    assert.strictEqual(
      gone.description,
      "e1.r0 · transitive · verify.missing · not installed",
    );
    assert.strictEqual(a.parent, dependencies);

    const local =
      present(
        projectChildren(owner, source, {
          ok: {
            direct: ["@org/a"],
            findings: [],
            packages: [
              { ...clean, key: "@org/a", version: "e1.r2", override: "../a" },
            ],
          },
        })[0],
        "the Dependencies group",
      ).children ?? [];
    const localA = present(local[0], "the local @org/a row");
    assert.strictEqual(localA.description, "e1.r2 · direct · local: ../a");
    assert.strictEqual(localA.icon, "package");
    assert.strictEqual(
      localA.tooltip,
      "Locked at e1.r2\nDirect dependency\nLocal checkout: ../a",
    );

    const [lockState, bare] =
      present(
        projectChildren(owner, source, { ok: NO_LOCK(["@org/a"]) })[0],
        "the Dependencies group",
      ).children ?? [];
    assert.ok(lockState && bare, "the lock-state row and the bare dependency");
    assert.strictEqual(lockState.label, "No lock file");
    assert.strictEqual(
      lockState.icon,
      "info",
      "a missing lock file is a normal state, not a warning (#597)",
    );
    assert.strictEqual(bare.description, "not locked · direct");
    const bareNone =
      present(
        projectChildren(owner, source, { ok: NO_LOCK([]) })[0],
        "the Dependencies group",
      ).children ?? [];
    assert.deepStrictEqual(
      labels(bareNone),
      ["No dependencies"],
      "nothing to lock, so no lock row (#597)",
    );
    assert.strictEqual(present(bareNone[0], "the none row").icon, "info");

    // With no lock, each direct dependency shows what its manifest entry asks for, and so does its hover (#597).
    const manifest = (deps: string) =>
      `[project]\nname = "demo"\n\n[dependencies]\n${deps}\n[package]\nname = "@org/demo"\n`;
    const asked = project({
      "osprey.toml": manifest(
        '"@org/a" = { epoch = 1, min_release = 10 }\n"@org/any" = { epoch = 2, min_release = 0, capabilities = ["io/process"] }\n@org/bare = "e3"\n',
      ),
    });
    const ownerAt: ProjectNode = { id: "q", label: "q", projectRoot: asked };
    const rows = (packages: PackageGraph) =>
      present(
        projectChildren(ownerAt, source, { ok: packages })[0],
        "the Dependencies group",
      ).children ?? [];
    const [, ten, any, bareText] = rows(
      NO_LOCK(["@org/a", "@org/any", "@org/bare"]),
    );
    assert.ok(ten && any && bareText, "three constrained rows");
    assert.strictEqual(
      ten.description,
      "epoch 1, release 10 or later · direct · not locked",
    );
    assert.strictEqual(
      ten.tooltip,
      "Not locked\nDirect dependency\nRequires epoch 1, release 10 or later",
    );
    assert.strictEqual(
      any.description,
      "epoch 2, any release · direct · not locked",
    );
    assert.strictEqual(bareText.description, "e3 · direct · not locked");
    const [lockedTen] = rows({
      direct: ["@org/a"],
      findings: [],
      packages: [{ ...clean, key: "@org/a", version: "e1.r12" }],
    });
    assert.strictEqual(
      present(lockedTen, "the locked row").description,
      "e1.r12 · direct",
      "the lock's version, not the constraint",
    );
    assert.strictEqual(
      lockedTen?.tooltip,
      "Locked at e1.r12\nDirect dependency\nRequires epoch 1, release 10 or later",
      "the hover still compares it with what was asked",
    );
    fs.writeFileSync(
      path.join(asked, "osprey.toml"),
      manifest('"@org/a" = { epoch = 1, min_release = 11 }\n'),
    );
    assert.strictEqual(
      rows(NO_LOCK(["@org/a"]))[1]?.description,
      "epoch 1, release 11 or later · direct · not locked",
      "an edited constraint shows on the next read",
    );
    assert.strictEqual(
      rows(NO_LOCK(["@org/unlisted"]))[1]?.description,
      "not locked · direct",
      "a dependency the manifest does not list keeps the bare row",
    );
    fs.rmSync(asked, { recursive: true, force: true });
    const failed =
      present(
        projectChildren(owner, source, { error: "lock.corrupt" })[0],
        "the Dependencies group",
      ).children ?? [];
    assert.deepStrictEqual(labels(failed), ["Dependencies unavailable"]);
    assert.strictEqual(
      present(failed[0], "the failed row").description,
      "lock.corrupt",
    );
  });

  test("a graph or dependency report that is not complete is refused", async () => {
    for (const text of [
      "",
      "not json",
      "{}",
      '{"sources":[]}',
      '{"sources":[1],"declarations":[]}',
      '{"sources":[],"declarations":[{"kind":"module"}]}',
    ]) {
      assert.strictEqual(parseSourceGraph(text), undefined, text);
    }
    assert.deepStrictEqual(
      parseSourceGraph('{"sources":["a"],"declarations":[]}'),
      { sources: ["a"], declarations: [] },
    );

    for (const text of [
      "",
      "{}",
      '{"direct":[],"findings":[]}',
      '{"direct":[1],"findings":[],"packages":[]}',
      '{"direct":[],"findings":[],"packages":[{"key":"k"}]}',
      '{"direct":[],"findings":[],"packages":[null]}',
      `{"direct":[],"findings":[],"packages":[${LOCKED.replace('"present":true', '"present":"yes"')}]}`,
      `{"direct":[],"findings":[],"packages":[${LOCKED.replace('"findings":[]', '"findings":[7]')}]}`,
      `{"direct":[],"findings":[],"packages":[${LOCKED.replace("}", ',"override":1}')}]}`,
    ]) {
      assert.strictEqual(parsePackageGraph(text), undefined, text);
    }
    const overridden = JSON.parse(
      LOCKED.replace("}", ',"override":"../left"}'),
    );
    assert.deepStrictEqual(
      parsePackageGraph(
        `{"direct":["@org/left"],"findings":[],"packages":[${JSON.stringify(overridden)}]}`,
      )?.packages,
      [overridden],
    );
    const report =
      '{"direct":[],"findings":["tree.no-lock"],"packages":[],"project":"p"}';
    const answering = (status: number, lines: string[]) =>
      clientPackageGraph({ run: async () => ({ status, lines }) as never })(
        "/p",
      );
    assert.deepStrictEqual(await answering(0, [report]), {
      ok: { direct: [], findings: ["tree.no-lock"], packages: [] },
    });
    assert.deepStrictEqual(await answering(1, ["manifest.bad at 1:1"]), {
      error:
        "The package client could not read this project (manifest.bad at 1:1).",
    });
    assert.deepStrictEqual(await answering(0, ["not json"]), {
      error: "The package client could not read this project (not json).",
    });
    assert.deepStrictEqual(await answering(2, []), {
      error: "The package client could not read this project (status 2).",
    });
    const thrown = await clientPackageGraph({
      run: async () => {
        throw new Error("spawn failed");
      },
    })("/p");
    assert.deepStrictEqual(thrown, { error: "spawn failed" });
    const rejected = await clientPackageGraph({
      run: () => Promise.reject("frontend vanished"),
    })("/p");
    assert.deepStrictEqual(
      rejected,
      { error: "frontend vanished" },
      "a non-Error rejection is still reported",
    );
  });

  // #500: workspace discovery honours .gitignore and .git/info/exclude without spawning git.
  test("workspaceProjects and plainSources exclude gitignored folders, nested rules and info/exclude", async () => {
    const manifest = (name: string) =>
      `[project]\nname = "${name}"\nsource_roots = ["src"]\n`;
    const repo = project({
      ".git/info/exclude": "local_only/\n",
      ".gitignore": [
        "# split leftovers and build caches",
        "/src/osprey/examples/gpui/",
        "!src/osprey/examples/gpui/flock/",
        "leftover/   ",
        "coverage/",
        "!src/coverage/",
        "examples/*/build/",
        "*.bak/",
        "?scratch/",
        "**/generated/",
        "a/**/deep/",
        "tail/**",
        "mid**wild/",
        "wide/x**y/",
        "set[0-9]/",
        "neg[!a-z]/",
        "bad[class/",
        "back[z-a]wards/",
        `${"*a".repeat(12)}*b/`,
        "escaped\\ space/",
        "\\#kept/",
        "",
      ].join("\r\n"),
      "src/osprey/examples/gpui/flock/osprey.toml": manifest("flock"),
      "other/src/osprey/examples/gpui/ok/osprey.toml":
        manifest("anchored-safe"),
      "nested/leftover/stale/osprey.toml": manifest("stale"),
      "src/coverage/app/osprey.toml": manifest("coverage-app"),
      "examples/demo/build/app/osprey.toml": manifest("build-app"),
      "old.bak/app/osprey.toml": manifest("bak-app"),
      "xscratch/app/osprey.toml": manifest("scratch-app"),
      "deep/generated/app/osprey.toml": manifest("gen-app"),
      "a/x/y/deep/app/osprey.toml": manifest("mid-glob-app"),
      "tail/sub/osprey.toml": manifest("tail-app"),
      "mid123wild/app/osprey.toml": manifest("double-star-app"),
      "wide/x/1/y/osprey.toml": manifest("stars-stay-in-one-name"),
      "wide/x1y/app/osprey.toml": manifest("stars-in-one-name"),
      "set7/app/osprey.toml": manifest("charclass-app"),
      "neg9/app/osprey.toml": manifest("negclass-app"),
      "bad[class/app/osprey.toml": manifest("unclosed-class-app"),
      [`${"a".repeat(40)}/app/osprey.toml`]: manifest("many-stars-app"),
      "escaped space/app/osprey.toml": manifest("escaped-space-app"),
      "#kept/app/osprey.toml": manifest("hash-app"),
      "local_only/app/osprey.toml": manifest("excluded-app"),
      "sub/.gitignore": "ignored_here/\n*.skip.osp\n!keep.skip.osp\n",
      "sub/ignored_here/app/osprey.toml": manifest("nested-ignored"),
      "sub/kept/osprey.toml": manifest("kept"),
      "sub/kept/src/main.osp": "print(1)\n",
      "sub/kept/src/bad.skip.osp": "print(2)\n",
      "sub/kept/src/keep.skip.osp": "print(3)\n",
      "sub/ignored_here/src/hidden.osp": "print(4)\n",
    });
    const allManifests = [
      "src/osprey/examples/gpui/flock/osprey.toml",
      "other/src/osprey/examples/gpui/ok/osprey.toml",
      "nested/leftover/stale/osprey.toml",
      "src/coverage/app/osprey.toml",
      "examples/demo/build/app/osprey.toml",
      "old.bak/app/osprey.toml",
      "xscratch/app/osprey.toml",
      "deep/generated/app/osprey.toml",
      "a/x/y/deep/app/osprey.toml",
      "tail/sub/osprey.toml",
      "mid123wild/app/osprey.toml",
      "wide/x/1/y/osprey.toml",
      "wide/x1y/app/osprey.toml",
      "set7/app/osprey.toml",
      "neg9/app/osprey.toml",
      "bad[class/app/osprey.toml",
      `${"a".repeat(40)}/app/osprey.toml`,
      "escaped space/app/osprey.toml",
      "#kept/app/osprey.toml",
      "local_only/app/osprey.toml",
      "sub/ignored_here/app/osprey.toml",
      "sub/kept/osprey.toml",
    ].map((rel) => vscode.Uri.file(path.join(repo, rel)));

    const rootFolder = {
      uri: vscode.Uri.file(repo),
      name: "repo",
      index: 0,
    } satisfies vscode.WorkspaceFolder;
    const restoreRoot = stubWorkspaceFolder(rootFolder);
    const findStub = sinon.stub(vscode.workspace, "findFiles");
    try {
      findStub.resolves(allManifests);
      const found = await workspaceProjects();
      assert.deepStrictEqual(
        found.map((dir) => path.relative(repo, dir).split(path.sep).join("/")),
        [
          `${"a".repeat(40)}/app`,
          "other/src/osprey/examples/gpui/ok",
          "src/coverage/app",
          "sub/kept",
          "wide/x/1/y",
        ],
        "a pattern of many stars answers at once, a backwards range drops no other rule, and anchored, unanchored, glob, nested .gitignore, escaped # and .git/info/exclude rules all apply; negated child cannot resurrect ignored parent",
      );

      // Untrusted plainSources also skips gitignored sources, and a `.ts`, `.dart` or `.clj` file that no marker claims.
      for (const [name, text] of Object.entries({
        "ours.ts": "// osprey: flavor=typescript\n",
        "theirs.ts": "export const x = 1;\n",
        "theirs.dart": "void main() {}\n",
        "ours.clj": ";; osprey: flavor=clojure\n",
        "theirs.clj": "(println 1)\n",
      })) {
        fs.mkdirSync(path.join(repo, "sub/kept/src"), { recursive: true });
        fs.writeFileSync(path.join(repo, "sub/kept/src", name), text);
      }
      findStub.resolves(
        [
          "sub/kept/src/main.osp",
          "sub/kept/src/bad.skip.osp",
          "sub/kept/src/keep.skip.osp",
          ...[
            "ours.ts",
            "theirs.ts",
            "theirs.dart",
            "ours.clj",
            "theirs.clj",
          ].map((name) => `sub/kept/src/${name}`),
          "sub/ignored_here/src/hidden.osp",
        ].map((rel) => vscode.Uri.file(path.join(repo, rel))),
      );
      const sources = await plainSources(path.join(repo, "sub"));
      assert.deepStrictEqual(
        sources.map((file) =>
          path.relative(repo, file).split(path.sep).join("/"),
        ),
        [
          "sub/kept/src/main.osp",
          "sub/kept/src/keep.skip.osp",
          "sub/kept/src/ours.ts",
          "sub/kept/src/ours.clj",
        ],
      );
    } finally {
      findStub.restore();
      restoreRoot();
    }

    // Opening a subfolder inside a repo still honours the enclosing repo's .gitignore,
    // while explicitly opening an ignored directory never hides projects inside it.
    const subFolder = {
      uri: vscode.Uri.file(path.join(repo, "src")),
      name: "src",
      index: 0,
    } satisfies vscode.WorkspaceFolder;
    const restoreSub = stubWorkspaceFolder(subFolder);
    const findSub = sinon.stub(vscode.workspace, "findFiles");
    try {
      findSub.resolves([
        vscode.Uri.file(
          path.join(repo, "src/osprey/examples/gpui/flock/osprey.toml"),
        ),
        vscode.Uri.file(path.join(repo, "src/coverage/app/osprey.toml")),
      ]);
      const foundSub = await workspaceProjects();
      assert.deepStrictEqual(
        foundSub.map((dir) =>
          path.relative(repo, dir).split(path.sep).join("/"),
        ),
        ["src/coverage/app"],
        "enclosing repo .gitignore applies when a subfolder is opened as workspace root",
      );
    } finally {
      findSub.restore();
      restoreSub();
    }

    const ignoredRoot = {
      uri: vscode.Uri.file(path.join(repo, "src/osprey/examples/gpui")),
      name: "gpui",
      index: 0,
    } satisfies vscode.WorkspaceFolder;
    const restoreIgnored = stubWorkspaceFolder(ignoredRoot);
    const findIgnored = sinon.stub(vscode.workspace, "findFiles");
    try {
      findIgnored.resolves([
        vscode.Uri.file(
          path.join(repo, "src/osprey/examples/gpui/flock/osprey.toml"),
        ),
      ]);
      const foundOpened = await workspaceProjects();
      assert.deepStrictEqual(
        foundOpened.map((dir) =>
          path.relative(repo, dir).split(path.sep).join("/"),
        ),
        ["src/osprey/examples/gpui/flock"],
        "explicitly opening an ignored directory keeps projects directly inside it visible",
      );
    } finally {
      findIgnored.restore();
      restoreIgnored();
      fs.rmSync(repo, { recursive: true, force: true });
    }

    // A `.git` file (`gitdir: ...`) leads to its own excludes in a submodule ("tree") and to the
    // main repository's in a linked worktree ("linked").
    const worktree = project({
      "gitdir/info/exclude": "wt_hidden/\n",
      "tree/.git": "gitdir: ../gitdir\n",
      "tree/wt_hidden/app/osprey.toml": manifest("wt-hidden"),
      "tree/wt_kept/osprey.toml": manifest("wt-kept"),
      "main/info/exclude": "wt_hidden/\n",
      "main/worktrees/linked/commondir": "../..\n",
      "linked/.git": "gitdir: ../main/worktrees/linked\n",
      "linked/wt_hidden/app/osprey.toml": manifest("linked-hidden"),
      "linked/wt_kept/osprey.toml": manifest("linked-kept"),
    });
    for (const checkout of ["tree", "linked"]) {
      const wtRoot = path.join(worktree, checkout);
      const restoreWt = stubWorkspaceFolder({
        uri: vscode.Uri.file(wtRoot),
        name: checkout,
        index: 0,
      });
      const findWt = sinon.stub(vscode.workspace, "findFiles");
      try {
        findWt.resolves([
          vscode.Uri.file(path.join(wtRoot, "wt_hidden/app/osprey.toml")),
          vscode.Uri.file(path.join(wtRoot, "wt_kept/osprey.toml")),
        ]);
        const foundWt = await workspaceProjects();
        assert.deepStrictEqual(
          foundWt.map((dir) =>
            path.relative(wtRoot, dir).split(path.sep).join("/"),
          ),
          ["wt_kept"],
          `a \`.git\` gitdir pointer resolves info/exclude (${checkout})`,
        );
      } finally {
        findWt.restore();
        restoreWt();
      }
    }
    fs.rmSync(worktree, { recursive: true, force: true });
  });
});
