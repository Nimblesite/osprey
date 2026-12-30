import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { pollUntilResult } from "@nimblesite/lsp-profiler-ui/out/src/testing/webview-contract-helpers";
import type { Browser, Frame } from "playwright-core";
import * as sinon from "sinon";
import {
  commands,
  ConfigurationTarget,
  Uri,
  WebviewPanel,
  window,
  workspace,
  WorkspaceEdit,
  Range,
  Position,
  extensions,
} from "vscode";
import { hostBridge } from "../../client/src/package-workspace";
import {
  EXTENSION_ID,
  activateWithServer,
  connectEditorBrowser,
  editorWebviewFrame,
  press,
  waitFor,
} from "./profiler-kit";
import {
  RealRegistry,
  demoFiles,
  tamperingHop,
  withRegistrySetting,
  type DemoPackage,
} from "./real-registry-kit";
import { Ask, type Completion } from "../../client/src/osprey-ui/asks";
import { createRequestExecutor } from "../../client/src/osprey-ui/capabilities";
import { present } from "./osprey-test-env";

function renderedHtml(messages: sinon.SinonSpy): string {
  return (
    messages
      .getCalls()
      .map((call) => call.args[0] as { type?: string; html?: string })
      .filter((message) => message.type === "render")
      .at(-1)?.html ?? ""
  );
}

async function observeWorkspace(
  command: string | (() => Promise<void>),
  folder: Uri,
  panels: sinon.SinonSpy,
): Promise<WebviewPanel> {
  if (typeof command === "string")
    await commands.executeCommand(command, folder);
  else await command();
  const panel = await waitFor(
    () => panels.lastCall?.returnValue as WebviewPanel | undefined,
    Boolean,
    15000,
    "sidebar command creates a panel",
  );
  assert.ok(panel, "activated command creates a real webview panel");
  const messages = sinon.spy(panel.webview, "postMessage");
  await waitFor(
    () => renderedHtml(messages),
    (html) =>
      html.includes("No packages yet") &&
      html.includes("This project has no lockfile, so nothing is installed.") &&
      !html.includes("Installed ("),
    15000,
    "actual WASM reports missing lock without inventing installed counts",
  );
  assert.ok(
    renderedHtml(messages).includes(folder.path.split("/").pop() ?? ""),
    "render identifies selected project",
  );
  return panel;
}

const GREETING: readonly DemoPackage[] = [{ key: "@demo/greeting" }];

/** A real `osprey-registry` serving `packages`, published by the real client, for `run`. */
async function withCatalog(
  run: (registry: RealRegistry) => Promise<void>,
  packages: readonly DemoPackage[] = GREETING,
  origin?: (
    registry: RealRegistry,
  ) => Promise<{ origin: string; close(): Promise<void> }>,
): Promise<void> {
  const registry = await RealRegistry.start(packages);
  const hop = origin === undefined ? undefined : await origin(registry);
  try {
    await withRegistrySetting(hop?.origin ?? registry.origin, () =>
      run(registry),
    );
  } finally {
    await hop?.close();
    await registry.dispose();
  }
}

/** How many package rows the list shows; a picker's own options are not rows. */
const rowCount = (frame: Frame): Promise<number> =>
  frame.locator('[role="option"]').count();

/** How many catalog reads the real server answered. */
const catalogReads = (registry: RealRegistry): number =>
  registry.log().split("path=/v1/packages ").length - 1;

// Exercises [EDITOR-PACKAGE-ACTION] through the actual VS Code toolbar.
async function openPackagesFromSidebar(
  folder: { name: string; uri: Uri },
  panels: sinon.SinonSpy,
): Promise<WebviewPanel> {
  const browser = await connectEditorBrowser();
  try {
    // A pane's title actions are display:none unless the pane is hovered or focused, and its toolbar
    // re-renders while the views load: click the focused Modules pane's own button once its projects show.
    await commands.executeCommand("osprey.moduleExplorer.focus");
    const selected = { label: folder.name, uri: folder.uri };
    sinon.stub(window, "showQuickPick").resolves(selected);
    const page = browser
      .contexts()
      .flatMap((context) => context.pages())
      .find((page) => page.url().includes("workbench"));
    assert.ok(page, "real VS Code workbench page");
    const modules = page
      .locator(".pane")
      .filter({ has: page.locator(".pane-header", { hasText: "Modules" }) });
    await modules
      .getByRole("treeitem", { name: new RegExp(`^${folder.name}(?:,| |$)`) })
      .waitFor();
    const header = modules.locator(".pane-header");
    await header.hover();
    const button = header.getByRole("button", {
      name: "Manage Packages",
      exact: true,
    });
    await button.waitFor({ state: "visible" });
    assert.strictEqual(
      await button.count(),
      1,
      "the Modules pane carries exactly one Manage Packages action",
    );
    return await observeWorkspace(
      async () => {
        await button.click();
      },
      folder.uri,
      panels,
    );
  } finally {
    await browser.close();
  }
}

async function verifyPanelLifecycle(
  registry: RealRegistry,
  panels: sinon.SinonSpy,
): Promise<void> {
  const folders = workspace.workspaceFolders ?? [];
  assert.strictEqual(
    folders.length,
    2,
    "runner supplies two isolated real projects",
  );
  const one = present(folders[0], "the first project");
  const two = present(folders[1], "the second project");
  const first = await openPackagesFromSidebar(one, panels);
  await commands.executeCommand("osprey.packages.add", one.uri);
  assert.strictEqual(
    panels.callCount,
    1,
    "Add reuses the package manager opened from the sidebar",
  );
  await waitFor(
    () => catalogReads(registry),
    (count) => count > 0,
    15000,
    "real WASM capability fetches the real registry's catalog",
  );
  await commands.executeCommand("osprey.packages.remove", one.uri);
  assert.strictEqual(panels.callCount, 1, "same project reuses its live panel");
  let disposed = false;
  first.onDidDispose(() => {
    disposed = true;
  });
  const second = await observeWorkspace(
    "osprey.packages.open",
    two.uri,
    panels,
  );
  assert.ok(disposed, "switching project disposes the old session's panel");
  assert.strictEqual(panels.callCount, 2);
  second.dispose();
}

suite("package workspace real host lifecycle", () => {
  teardown(() => sinon.restore());
  // The flow waits up to 15 s for the real WASM catalog fetch alone, so the test's budget must cover it.
  test("sidebar Manage Packages button opens real WASM, reuses its panel and switches projects", async function () {
    this.timeout(30_000);
    await activateWithServer();
    const panels = sinon.spy(window, "createWebviewPanel");
    try {
      await withCatalog((registry) => verifyPanelLifecycle(registry, panels));
    } finally {
      for (const call of panels.getCalls())
        (call.returnValue as WebviewPanel).dispose();
    }
  });
});

async function withPackageBrowser(
  run: (frame: Frame, folder: Uri, registry: RealRegistry) => Promise<void>,
  packages: readonly DemoPackage[] = GREETING,
  origin?: (
    registry: RealRegistry,
  ) => Promise<{ origin: string; close(): Promise<void> }>,
): Promise<void> {
  await activateWithServer();
  const folder = workspace.workspaceFolders?.[0];
  assert.ok(folder);
  const panels = sinon.spy(window, "createWebviewPanel");
  const restoreProject = projectSnapshot(folder.uri);
  let browser: Browser | undefined;
  try {
    await withCatalog(
      async (registry) => {
        browser = await connectEditorBrowser();
        await observeWorkspace("osprey.packages.open", folder.uri, panels);
        await runBrowserFlow(
          await editorWebviewFrame(
            browser,
            '[role="tab"][data-value="browse"]',
          ),
          folder.uri,
          (frame, uri) => run(frame, uri, registry),
        );
      },
      packages,
      origin,
    );
  } finally {
    await closeBrowserPanels(browser, panels);
    restoreProject();
  }
}

function projectSnapshot(folder: Uri): () => void {
  assert.ok(
    path
      .basename(path.dirname(folder.fsPath))
      .startsWith("osp-package-workspace-"),
    "only restore runner-owned fixtures",
  );
  const manifest = path.join(folder.fsPath, "osprey.toml");
  const original = fs.readFileSync(manifest, "utf8");
  assert.ok(
    !fs.existsSync(path.join(folder.fsPath, "osprey.lock")),
    "each flow starts without a lock",
  );
  return () => {
    fs.writeFileSync(manifest, original);
    for (const name of ["osprey.lock", ".osprey"])
      fs.rmSync(path.join(folder.fsPath, name), {
        recursive: true,
        force: true,
      });
  };
}

async function closeBrowserPanels(
  browser: Browser | undefined,
  panels: sinon.SinonSpy,
): Promise<void> {
  await browser?.close();
  for (const call of panels.getCalls())
    (call.returnValue as WebviewPanel).dispose();
}

async function runBrowserFlow(
  frame: Frame,
  folder: Uri,
  run: (frame: Frame, folder: Uri) => Promise<void>,
): Promise<void> {
  try {
    await run(frame, folder);
  } catch (error) {
    const details = await frame
      .locator("body")
      .innerText()
      .catch((problem) => `Unavailable: ${String(problem)}`);
    console.error("Package UI at failure:", details);
    // A real package operation keeps writing the project after the panel closes, so the fixture is
    // restored only once it ends; otherwise its lock outlives the restore and fails every later flow.
    await frame
      .getByText("Package work in progress", { exact: true })
      .waitFor({ state: "detached" })
      .catch(() => undefined);
    throw error;
  }
}

async function searchCatalog(frame: Frame): Promise<void> {
  const browse = frame.getByRole("tab", { name: "Browse registry" });
  await browse.click();
  await pollUntilResult(
    () => browse.getAttribute("aria-selected"),
    (selected) => selected === "true",
  );
  const search = frame.getByPlaceholder("Search @organization/package");
  await search.fill("not-a-real-package");
  await frame.getByText("No registry packages", { exact: true }).waitFor();
  assert.strictEqual(await rowCount(frame), 0, "search removes unrelated rows");
  await search.fill("greeting");
  await frame.getByRole("option").filter({ hasText: "@demo/greeting" }).click();
  await frame
    .locator(".osp-context-body")
    .getByText("Audit unverified", { exact: true })
    .waitFor();
  assert.strictEqual(
    await frame
      .getByRole("combobox", { name: "Version", exact: true })
      .inputValue(),
    "1",
    "the newest epoch is chosen",
  );
}

async function cancelUnverifiedAdd(frame: Frame, folder: Uri): Promise<void> {
  const manifest = path.join(folder.fsPath, "osprey.toml");
  const before = fs.readFileSync(manifest, "utf8");
  await frame.locator(".osp-context-body").click({ button: "right" });
  await frame
    .getByRole("menu")
    .getByRole("button", { name: "Add to project", exact: true })
    .click();
  await frame
    .getByRole("alert")
    .filter({ hasText: "Audit status unverified" })
    .waitFor();
  await press(frame, "Cancel");
  await frame.getByRole("alert").waitFor({ state: "detached", timeout: 4000 });
  assert.strictEqual(
    await frame.getByRole("alert").count(),
    0,
    "Cancel closes the confirmation",
  );
  assert.strictEqual(
    fs.readFileSync(manifest, "utf8"),
    before,
    "Cancel preserves the real manifest",
  );
  assert.strictEqual(
    fs.existsSync(path.join(folder.fsPath, "osprey.lock")),
    false,
    "Cancel creates no lock",
  );
}

suite("package workspace browser interaction", () => {
  teardown(() => sinon.restore());
  test("browse, search and cancel Add through the real Osprey webview", async () => {
    await withPackageBrowser(async (frame, folder) => {
      const heading = frame.getByRole("heading", {
        name: "Osprey Packages",
        exact: true,
      });
      await heading.waitFor();
      assert.match(
        await heading.evaluate(
          (element) => getComputedStyle(element).fontFamily,
        ),
        /Georgia/,
      );
      const mark = frame.locator(".osp-screen-header img.osp-brand");
      assert.match(
        (await mark.getAttribute("src")) ?? "",
        /registry-mark\.svg$/,
      );
      await mark.evaluate((image: HTMLImageElement) => image.decode());
      await searchCatalog(frame);
      await cancelUnverifiedAdd(frame, folder);
      await frame
        .locator("body")
        .screenshot({
          path: path.resolve(
            __dirname,
            "../../../../../../target/registry-ownership-check/workspace-package-details.png",
          ),
        });
    });
  });
});

async function installFromBrowser(frame: Frame): Promise<void> {
  await frame.getByRole("tab", { name: "Browse registry" }).click();
  await frame.getByRole("option").filter({ hasText: "@demo/greeting" }).click();
  await press(frame, "Add to project");
  await press(frame, "Confirm add @demo/greeting");
  await press(frame, "Installed (2)", "tab");
  await frame.getByRole("option").filter({ hasText: "@demo/greeting" }).click();
  await frame.getByText("Dependencies", { exact: true }).waitFor();
}

async function inspectDependencyGraph(frame: Frame): Promise<void> {
  const dependency = frame
    .locator("section")
    .filter({ has: frame.getByText("Dependencies", { exact: true }) });
  await dependency.getByText("@demo/maths", { exact: true }).waitFor();
  await frame.getByRole("option").filter({ hasText: "@demo/maths" }).click();
  const dependents = frame
    .locator("section")
    .filter({ has: frame.getByText("Required by", { exact: true }) });
  await dependents.getByText("@demo/greeting", { exact: true }).waitFor();
  assert.strictEqual(
    await frame
      .getByRole("button", { name: "Remove dependency", exact: true })
      .isEnabled(),
    false,
    "a transitive package cannot be removed as a direct dependency",
  );
  await frame.getByRole("option").filter({ hasText: "@demo/greeting" }).click();
  await dependency.getByText("@demo/maths", { exact: true }).waitFor();
  await frame
    .locator("body")
    .screenshot({
      path: path.resolve(
        __dirname,
        "../../../../../../target/registry-ownership-check/workspace-installed-browser.png",
      ),
    });
}

async function tamperInstalledSource(
  frame: Frame,
  folder: Uri,
  key: string,
  digest: string,
): Promise<void> {
  const source = path.join(
    folder.fsPath,
    ".osprey/packages",
    key,
    digest.slice(7),
    "src/main.osp",
  );
  fs.writeFileSync(source, "fn value() = 0\n");
  await press(frame, "Refresh");
  await frame.getByText("verify.digest", { exact: true }).first().waitFor();
  assert.strictEqual(
    await frame
      .getByRole("button", { name: "Add to project", exact: true })
      .isEnabled(),
    false,
    "a package with integrity findings cannot be added",
  );
}

async function removeFromBrowser(frame: Frame, folder: Uri): Promise<void> {
  await frame.locator(".osp-context-body").click({ button: "right" });
  await frame
    .getByRole("menu")
    .getByRole("button", { name: "Remove dependency", exact: true })
    .click();
  await press(frame, "Confirm remove @demo/greeting");
  await frame
    .getByRole("tab", { name: "Installed (0)", exact: true })
    .waitFor();
  assert.ok(
    !fs
      .readFileSync(path.join(folder.fsPath, "osprey.toml"), "utf8")
      .includes("@demo/greeting"),
  );
}

// Picks the older epoch of a package with two in the Version picker, adds it, and removes it again.
async function addOlderEpoch(frame: Frame, folder: Uri): Promise<void> {
  const manifest = path.join(folder.fsPath, "osprey.toml");
  await press(frame, "Browse registry", "tab");
  await frame.getByRole("option").filter({ hasText: "@demo/lineage" }).click();
  const version = frame.getByRole("combobox", { name: "Version", exact: true });
  const epochs = ["Epoch 1 · newest e1.r1", "Epoch 2 · newest e2.r1"];
  // The detail re-renders as the catalog settles, so the options are read until they stop changing.
  assert.deepStrictEqual(
    await pollUntilResult(
      () => version.locator("option").allTextContents(),
      (shown) => shown.join("|") === epochs.join("|"),
    ),
    epochs,
  );
  assert.strictEqual(
    await version.inputValue(),
    "2",
    "the newest epoch is chosen first",
  );
  await version.selectOption("1");
  await pollUntilResult(
    () => version.inputValue(),
    (value) => value === "1",
  );
  await press(frame, "Add to project");
  await frame.getByRole("alert").filter({ hasText: "epoch 1" }).waitFor();
  await press(frame, "Confirm add @demo/lineage");
  await press(frame, "Installed (1)", "tab");
  assert.match(
    fs.readFileSync(manifest, "utf8"),
    /"@demo\/lineage" = \{ epoch = 1, min_release = 1/,
    "the manifest holds the chosen epoch",
  );
  await frame.getByRole("option").filter({ hasText: "@demo/lineage" }).click();
  await frame
    .locator(".osp-context-body")
    .getByText("e1.r1", { exact: true })
    .first()
    .waitFor();
  await removeLineage(frame, manifest);
}

async function removeLineage(frame: Frame, manifest: string): Promise<void> {
  await press(frame, "Remove dependency");
  await press(frame, "Confirm remove @demo/lineage");
  await frame
    .getByRole("tab", { name: "Installed (0)", exact: true })
    .waitFor();
  assert.ok(
    !fs.readFileSync(manifest, "utf8").includes("@demo/lineage"),
    "Remove takes the chosen epoch out again",
  );
}

suite("package workspace browser installation", () => {
  teardown(() => sinon.restore());
  // Real installs download, verify and unpack two releases through osprey-pkg; a hosted runner takes several seconds.
  test("real Add verifies two packages and Remove resolves their dependency graph", async function () {
    this.timeout(60_000);
    const packages: DemoPackage[] = [
      { key: "@demo/maths" },
      { key: "@demo/greeting", dependency: "@demo/maths" },
      { key: "@demo/lineage" },
      { key: "@demo/lineage", breaking: true },
    ];
    await withPackageBrowser(async (frame, folder, registry) => {
      assert.ok(
        folder.fsPath.includes(" "),
        "real package operations run from a workspace path containing spaces",
      );
      await installFromBrowser(frame);
      for (const pkg of packages.filter((one) => one.key !== "@demo/lineage")) {
        const stored = path.join(
          folder.fsPath,
          ".osprey/packages",
          pkg.key,
          (await registry.digest(pkg.key)).slice(7),
        );
        for (const file of demoFiles(pkg))
          assert.strictEqual(
            fs.readFileSync(path.join(stored, file.path), "utf8"),
            file.text,
            `${pkg.key} ${file.path}`,
          );
      }
      assert.ok(
        registry.log().includes("/source"),
        "the install downloaded release sources from the real registry",
      );
      await inspectDependencyGraph(frame);
      await tamperInstalledSource(
        frame,
        folder,
        "@demo/greeting",
        await registry.digest("@demo/greeting"),
      );
      await removeFromBrowser(frame, folder);
      await addOlderEpoch(frame, folder);
    }, packages);
  });
});

async function verifyRegistryRecovery(
  frame: Frame,
  registry: RealRegistry,
): Promise<void> {
  await searchCatalog(frame);
  await registry.stop();
  await press(frame, "Refresh");
  await frame.getByText("Package data unavailable", { exact: true }).waitFor();
  assert.strictEqual(await rowCount(frame), 0, "failure hides package rows");
  assert.strictEqual(
    await frame
      .getByRole("button", { name: "Add to project", exact: true })
      .count(),
    0,
  );
  await registry.republish([{ key: "@demo/greeting-recovered" }]);
  await press(frame, "Refresh");
  await frame
    .getByRole("option")
    .filter({ hasText: "@demo/greeting-recovered" })
    .waitFor();
  assert.strictEqual(
    await frame.getByText("Package data unavailable", { exact: true }).count(),
    0,
  );
}

async function withDirtyManifest(
  folder: Uri,
  run: () => Promise<void>,
): Promise<void> {
  const document = await workspace.openTextDocument(
    Uri.joinPath(folder, "osprey.toml"),
  );
  const original = document.getText();
  const edit = new WorkspaceEdit();
  edit.insert(
    document.uri,
    document.positionAt(original.length),
    "\n# unsaved editor edit\n",
  );
  assert.ok(await workspace.applyEdit(edit));
  assert.ok(document.isDirty, "the real editor buffer is dirty");
  try {
    await run();
  } finally {
    const restore = new WorkspaceEdit();
    restore.replace(
      document.uri,
      new Range(
        new Position(0, 0),
        document.positionAt(document.getText().length),
      ),
      original,
    );
    assert.ok(await workspace.applyEdit(restore));
    assert.ok(await document.save());
  }
}

async function verifyDirtyAdd(frame: Frame, folder: Uri): Promise<void> {
  await searchCatalog(frame);
  const manifest = fs.readFileSync(
    path.join(folder.fsPath, "osprey.toml"),
    "utf8",
  );
  await withDirtyManifest(folder, async () => {
    await press(frame, "Add to project");
    await press(frame, "Confirm add @demo/greeting");
    await frame
      .getByText(
        "Save or revert unsaved osprey.toml and osprey.lock changes before running package commands",
        { exact: true },
      )
      .waitFor();
    assert.strictEqual(
      fs.readFileSync(path.join(folder.fsPath, "osprey.toml"), "utf8"),
      manifest,
    );
    assert.strictEqual(
      fs.existsSync(path.join(folder.fsPath, "osprey.lock")),
      false,
    );
    assert.strictEqual(
      fs.existsSync(path.join(folder.fsPath, ".osprey")),
      false,
    );
  });
}

async function verifyOrgScopedRows(frame: Frame): Promise<void> {
  await frame.getByRole("tab", { name: "Browse registry" }).click();
  for (const key of ["@my-org/helpers", "@other-org/helpers"]) {
    const row = frame.getByRole("option").filter({ hasText: key });
    await row.waitFor();
    assert.strictEqual(
      await row.getByText("Audit unverified", { exact: true }).count(),
      1,
      `${key} carries its own security warning`,
    );
    await row.click();
    await frame
      .locator(".osp-context-body")
      .getByText(key, { exact: true })
      .waitFor();
  }
  assert.strictEqual(await rowCount(frame), 2, "orgs may reuse leaf names");
}

async function verifyUnscopedRefusal(
  frame: Frame,
  invalidate: () => void,
): Promise<void> {
  await searchCatalog(frame);
  invalidate();
  await press(frame, "Refresh");
  await frame
    .getByText("HelperFunctions is not a canonical package key", {
      exact: true,
    })
    .waitFor();
  assert.strictEqual(
    await rowCount(frame),
    0,
    "unscoped identities are never install choices",
  );
  assert.strictEqual(
    await frame
      .getByRole("button", { name: "Add to project", exact: true })
      .count(),
    0,
  );
}

suite("package workspace browser safety", () => {
  teardown(() => sinon.restore());
  test("typing while a tab render is pending preserves the actual search event", async () => {
    await withPackageBrowser(async (frame) => {
      await frame.evaluate(() => {
        const tab = document.querySelector<HTMLButtonElement>(
          '[role="tab"][data-value="browse"]',
        );
        const search = document.querySelector<HTMLInputElement>(
          'input[placeholder="Search @organization/package"]',
        );
        if (!tab || !search)
          throw new Error("real package controls are absent");
        tab.click();
        search.focus();
        search.value = "not-a-real-package";
        search.dispatchEvent(new Event("input", { bubbles: true }));
      });
      await frame.getByText("No registry packages", { exact: true }).waitFor();
      assert.strictEqual(await rowCount(frame), 0);
    });
  });
  test("duplicate leaf names remain distinct and warned under different orgs", async () => {
    await withPackageBrowser(verifyOrgScopedRows, [
      { key: "@my-org/helpers" },
      { key: "@other-org/helpers" },
    ]);
  });
  test("an unscoped catalog identity hides package choices with a visible reason", async () => {
    // The real registry refuses an unscoped release when it loads (see the next case), so only a
    // hostile hop between it and the editor can tell one: the hop rewrites the real listing.
    let hostile = false;
    await withPackageBrowser(
      (frame) =>
        verifyUnscopedRefusal(frame, () => {
          hostile = true;
        }),
      GREETING,
      (registry) =>
        tamperingHop(registry, () =>
          hostile
            ? (body) => body.replace('"@demo/greeting"', '"HelperFunctions"')
            : undefined,
        ),
    );
  });
  test("an unscoped catalog identity hides package choices with a visible reason (extra: the real registry refuses an unscoped tree and never offers it)", async () => {
    await withPackageBrowser(async (frame, _folder, registry) => {
      const unscoped = path.join(registry.root, "HelperFunctions", "1.1");
      fs.cpSync(
        path.join(registry.root, "@demo", "greeting", "1.1"),
        unscoped,
        { recursive: true },
      );
      await registry.stop();
      await registry.serve();
      assert.ok(
        registry.log().includes("refused HelperFunctions/1.1"),
        registry.log(),
      );
      await press(frame, "Refresh");
      await frame.getByRole("tab", { name: "Browse registry" }).click();
      await frame
        .getByRole("option")
        .filter({ hasText: "@demo/greeting" })
        .waitFor();
      assert.strictEqual(
        await frame
          .getByRole("option")
          .filter({ hasText: "HelperFunctions" })
          .count(),
        0,
      );
      assert.strictEqual(await rowCount(frame), 1);
    });
  });
  test("a real catalog error hides rows and a successful refresh recovers", async () => {
    await withPackageBrowser((frame, _folder, registry) =>
      verifyRegistryRecovery(frame, registry),
    );
  });
  test("a real unsaved manifest blocks confirmed Add without disk mutations", async () => {
    await withPackageBrowser(verifyDirtyAdd);
  });
});

interface SdkScenario {
  readonly frame: Frame;
  readonly folder: Uri;
  readonly document: Uri;
  readonly execute: (ask: Ask) => Promise<Completion>;
}

function hostCall(
  ticket: string,
  operation: string,
  pairs: readonly (readonly [string, string])[],
  options: {
    readonly namespace?: string;
    readonly timeout?: number;
    readonly limit?: number;
  } = {},
): Ask {
  const fields: { field: number; number: number; text: string }[] = [
    { field: 1, number: 0, text: options.namespace ?? "vscode" },
    { field: 2, number: 0, text: operation },
    ...pairs.flatMap(([name, value]) => [
      { field: 3, number: 0, text: name },
      { field: 3, number: 0, text: value },
    ]),
    { field: 4, number: options.timeout ?? 10000, text: "" },
    { field: 5, number: options.limit ?? 1024, text: "" },
    { field: 6, number: 0, text: "" },
  ];
  return new Ask(11, ticket, fields);
}

function documentAsk(ticket: string, uri: string, line = 1, column = 1): Ask {
  return hostCall(ticket, "document.open", [
    ["uri", uri],
    ["line", String(line)],
    ["column", String(column)],
  ]);
}

function answer(completion: Completion): Record<string, unknown> {
  const value: unknown = JSON.parse(completion.detail);
  assert.ok(typeof value === "object" && value !== null);
  return value as Record<string, unknown>;
}

async function sdkScenario(
  frame: Frame,
  folder: Uri,
  document: Uri,
): Promise<SdkScenario> {
  fs.writeFileSync(document.fsPath, "alpha\nsecond\nomega\n");
  const extension = extensions.getExtension(EXTENSION_ID);
  assert.ok(extension, "real activated extension exists");
  return {
    frame,
    folder,
    document,
    execute: createRequestExecutor(hostBridge(extension)),
  };
}

async function withSdkScenario(
  run: (scenario: SdkScenario) => Promise<void>,
): Promise<void> {
  let document: Uri | undefined;
  try {
    await withPackageBrowser(async (frame, folder) => {
      document = Uri.joinPath(folder, "sdk-inspection.txt");
      await run(await sdkScenario(frame, folder, document));
    });
  } finally {
    await commands.executeCommand("workbench.action.closeAllEditors");
    if (document) fs.rmSync(document.fsPath, { force: true });
  }
}

async function withScopedRegistries(run: () => Promise<void>): Promise<void> {
  const scopes = (workspace.workspaceFolders ?? []).map((folder) =>
    workspace.getConfiguration("osprey.packages", folder.uri),
  );
  const previous = scopes.map(
    (scope) => scope.inspect<string>("registry")?.workspaceFolderValue,
  );
  try {
    for (const [index, scope] of scopes.entries())
      await scope.update(
        "registry",
        `https://sdk-${index}.example`,
        ConfigurationTarget.WorkspaceFolder,
      );
    await run();
  } finally {
    for (const [index, scope] of scopes.entries())
      await scope.update(
        "registry",
        previous[index],
        ConfigurationTarget.WorkspaceFolder,
      );
  }
}

async function verifySdkDocument(scenario: SdkScenario): Promise<void> {
  const { document, execute } = scenario;
  assert.deepStrictEqual(
    answer(await execute(documentAsk("sdk/open", document.toString(), 2, 3))),
    { opened: true, uri: document.toString() },
  );
  assert.strictEqual(
    window.activeTextEditor?.document.uri.toString(),
    document.toString(),
  );
  assert.strictEqual(window.activeTextEditor?.selection.active.line, 1);
  assert.strictEqual(window.activeTextEditor?.selection.active.character, 2);
  const snapshot = answer(
    await execute(hostCall("sdk/snapshot", "workspace.snapshot", [])),
  );
  assert.strictEqual(snapshot.activeDocument, document.toString());
  assert.strictEqual(snapshot.trusted, workspace.isTrusted);
}

async function verifySdkConfiguration(scenario: SdkScenario): Promise<void> {
  const folders = workspace.workspaceFolders ?? [];
  for (const [index, { ticket, registry }] of [
    { ticket: "sdk/config-one", registry: "https://sdk-0.example" },
    { ticket: "sdk/config-two", registry: "https://sdk-1.example" },
  ].entries()) {
    const folder = present(folders[index], "the project the ticket names");
    const result = answer(
      await scenario.execute(
        hostCall(ticket, "configuration.read", [
          ["section", "osprey.packages"],
          ["workspace", folder.uri.toString()],
        ]),
      ),
    );
    assert.strictEqual(result.section, "osprey.packages");
    assert.strictEqual(
      (result.values as Record<string, unknown>).registry,
      registry,
      "configuration resolves against the request's real resource",
    );
  }
}

async function verifySdkReveal(scenario: SdkScenario): Promise<void> {
  const browser = scenario.frame.page().context().browser();
  assert.ok(browser);
  const revealing = scenario.execute(
    hostCall("sdk/reveal", "webview.reveal", [["view", "osprey.packages"]]),
  );
  const page = scenario.frame.page();
  const picker = page.getByPlaceholder(
    "Package changes apply only to this project",
  );
  try {
    await picker.fill("first");
    await page.getByRole("option").filter({ hasText: "first" }).first().click();
    assert.deepStrictEqual(answer(await revealing), { revealed: true });
    await waitFor(
      () => scenario.frame.isDetached(),
      Boolean,
      1000,
      "the editor detaches the discarded application frame",
    );
    assert.ok(
      scenario.frame.isDetached(),
      "changed registry must discard the previous application session",
    );
    const current = await editorWebviewFrame(
      browser,
      'button:has-text("Refresh")',
    );
    await current
      .getByRole("button", { name: "Refresh", exact: true })
      .waitFor();
  } finally {
    if (await picker.isVisible()) await picker.press("Escape");
  }
}

async function verifySdkRefusals(scenario: SdkScenario): Promise<void> {
  const peer = workspace.workspaceFolders?.[1];
  assert.ok(peer, "the fixture workspace has a second folder");
  const refusals: readonly (readonly [Ask, RegExp])[] = [
    [
      hostCall("sdk/bad-view", "webview.reveal", [["view", "osprey.unknown"]]),
      /Unknown Osprey view: osprey.unknown/,
    ],
    [
      documentAsk(
        "sdk/missing",
        Uri.joinPath(scenario.folder, "missing-sdk-document.txt").toString(),
      ),
      /missing-sdk-document.txt/,
    ],
    [
      hostCall("sdk/no-doc-args", "document.open", []),
      /document.open is missing its arguments/,
    ],
    [
      documentAsk("sdk/remote-doc", "vscode-remote://ssh-test/work/file"),
      /document.open requires a file resource/,
    ],
    [
      hostCall("sdk/no-config-args", "configuration.read", []),
      /configuration.read is missing its arguments/,
    ],
    [
      hostCall("sdk/no-reveal-args", "webview.reveal", []),
      /webview.reveal is missing its arguments/,
    ],
    [
      hostCall("sdk/bad-namespace", "workspace.snapshot", [], {
        namespace: "other",
      }),
      /Unknown host namespace: other/,
    ],
    [
      hostCall("sdk/unknown-operation", "impossible.operation", []),
      /Unsupported VS Code capability: impossible.operation/,
    ],
    [
      hostCall("sdk/no-arguments", "process.input", []),
      /process.input is missing its arguments/,
    ],
  ];
  for (const [request, message] of refusals)
    await assert.rejects(() => scenario.execute(request), message);
  assert.strictEqual(
    fs.existsSync(
      Uri.joinPath(scenario.folder, "missing-sdk-document.txt").fsPath,
    ),
    false,
  );
}

suite("package workspace row host E2E", () => {
  teardown(() => sinon.restore());
  test("real compiled SDK requests open documents, scope configuration and reveal the view", async () => {
    await withSdkScenario((scenario) =>
      withScopedRegistries(async () => {
        await verifySdkDocument(scenario);
        await verifySdkConfiguration(scenario);
        await verifySdkReveal(scenario);
      }),
    );
  });
  test("real compiled SDK requests open documents, scope configuration and reveal the view (extra: a snapshot names the workspace folders and their trust)", async () => {
    await withSdkScenario(async (scenario) => {
      const snapshot = answer(
        await scenario.execute(
          hostCall("sdk/folders", "workspace.snapshot", []),
        ),
      );
      const folders = workspace.workspaceFolders ?? [];
      assert.deepStrictEqual(
        (snapshot.folders as { uri: string }[])
          .map((folder) => folder.uri)
          .sort(),
        folders.map((folder) => folder.uri.toString()).sort(),
      );
      assert.strictEqual(snapshot.trusted, workspace.isTrusted);
    });
  });
  test("real compiled SDK requests refuse invalid host operations without side effects", async () => {
    await withSdkScenario(verifySdkRefusals);
  });
  test("real compiled SDK requests refuse invalid host operations without side effects (extra: a refused reveal leaves the current panel attached)", async () => {
    await withSdkScenario(async (scenario) => {
      await assert.rejects(
        () =>
          scenario.execute(
            hostCall("sdk/bad-view", "webview.reveal", [
              ["view", "osprey.unknown"],
            ]),
          ),
        /Unknown Osprey view: osprey.unknown/,
      );
      assert.ok(
        !scenario.frame.isDetached(),
        "a refused reveal must not discard the live session's frame",
      );
    });
  });
});
