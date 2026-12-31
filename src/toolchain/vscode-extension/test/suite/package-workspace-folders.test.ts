// Runs in the two-project fixture workspace (.vscode-test.js): which project a package command
// manages, and which registry setting it accepts.
import * as assert from "assert";
import * as fs from "fs";
import * as http from "http";
import * as os from "os";
import * as path from "path";
import * as sinon from "sinon";
import { commands, ConfigurationTarget, Disposable, ExtensionContext, Uri, WebviewPanel, window, workspace } from "vscode";
import { registerModuleExplorer } from "../../client/src/module-explorer";
import { defaultFrontend } from "../../client/src/package-commands";
import { folderFor, hostBridge } from "../../client/src/package-workspace";
import { OFFICIAL_REGISTRY, registryFor, resolveRegistry } from "../../client/src/local-registry";
import { activateWithServer, lspClient, waitFor } from "./profiler-kit";
import { withRegistrySetting } from "./real-registry-kit";
import { present, resolveBuiltOsprey } from "./osprey-test-env";
import { inWorkspace, resolveServerCommand } from "../../client/src/client-config";

const roots = ["one", "two"].map((name, index) => ({ name, index, uri: Uri.file(`/work/${name}`) }));

function assertRegistries(
  firstUri: Uri,
  secondUri: Uri,
  firstExpected: { origin: string; level: string },
  secondExpected: { origin: string; level: string },
): void {
  assert.deepStrictEqual(resolveRegistry(firstUri), firstExpected);
  assert.deepStrictEqual(resolveRegistry(secondUri), secondExpected);
}

suite("package workspace project safety", () => {
  teardown(() => sinon.restore());

  test("the capability host reads live trust after the panel opens", () => {
    let trusted = true;
    sinon.stub(workspace, "isTrusted").get(() => trusted);
    const host = hostBridge({ extensionPath: "/extension" } as ExtensionContext);
    assert.strictEqual(host.trusted, true);
    trusted = false;
    assert.strictEqual(host.trusted, false);
  });

  test("hostBridge finds osprey-pkg in Homebrew under Dock PATH and names searched places when absent (#1027)", () => {
    const brew = "/opt/homebrew/bin/osprey-pkg";
    const dock = { platform: "darwin" as const, arch: "arm64", env: { PATH: "/usr/bin:/bin:/usr/sbin:/sbin" } };
    assert.strictEqual(hostBridge({ extensionPath: "/ext" } as ExtensionContext, { ...dock, existsSync: (file) => file === brew }).bundledExecutable, brew);
    const missing = hostBridge({ extensionPath: "/ext" } as ExtensionContext, { ...dock, existsSync: () => false });
    assert.strictEqual(missing.bundledExecutable, "");
    assert.match(missing.missingExecutableMessage ?? "", /\/opt\/homebrew\/bin\/osprey-pkg/);
    const manifest = JSON.parse(fs.readFileSync(path.resolve(__dirname, "..", "..", "..", "package.json"), "utf8"));
    const description: string = manifest.contributes.configuration.properties["osprey.packages.frontendPath"].description;
    for (const word of ["PATH", "Homebrew", "Scoop"]) assert.ok(description.includes(word), description);
  });

  test("multi-root command palette selection requires an explicit project", async () => {
    sinon.stub(workspace, "workspaceFolders").get(() => roots);
    const second = present(roots[1], "the second project");
    const item = { label: "two", uri: second.uri };
    const picker = sinon.stub(window, "showQuickPick").resolves(item);
    const selected = await folderFor();
    assert.strictEqual(picker.callCount, 1);
    assert.strictEqual(selected?.toString(), second.uri.toString());
  });

  test("cancelling multi-root selection never falls back to the first project", async () => {
    sinon.stub(workspace, "workspaceFolders").get(() => roots);
    sinon.stub(window, "showQuickPick").resolves(undefined);
    assert.strictEqual(await folderFor(), undefined);
  });

  test("an Explorer resource selects its own project without a picker", async () => {
    sinon.stub(workspace, "workspaceFolders").get(() => roots);
    const second = present(roots[1], "the second project");
    sinon.stub(workspace, "getWorkspaceFolder").returns(second);
    const picker = sinon.stub(window, "showQuickPick");
    assert.strictEqual((await folderFor(Uri.file("/work/two/osprey.toml")))?.toString(), second.uri.toString());
    assert.strictEqual(picker.callCount, 0);
  });

  test("a project nested in a workspace folder is managed itself, never the folder above it", async () => {
    const top = fs.mkdtempSync(path.join(os.tmpdir(), "osprey-nested-"));
    const project = path.join(top, "examples", "hunt");
    fs.mkdirSync(path.join(project, "src"), { recursive: true });
    fs.writeFileSync(path.join(project, "osprey.toml"), "[project]\nname = \"hunt\"\n");
    fs.writeFileSync(path.join(project, "src", "main.ospml"), "");
    fs.mkdirSync(path.join(top, "docs"));
    const folder = { name: "repo", index: 0, uri: Uri.file(top) };
    sinon.stub(workspace, "workspaceFolders").get(() => [folder, roots[1]]);
    sinon.stub(workspace, "getWorkspaceFolder").returns(folder);
    const picker = sinon.stub(window, "showQuickPick");
    try {
      const managed = async (at: string) => (await folderFor(Uri.file(at)))?.fsPath;
      assert.strictEqual(await managed(project), project, "the Module Explorer passes the project root");
      assert.strictEqual(await managed(path.join(project, "src", "main.ospml")), project, "a source file finds its project");
      assert.strictEqual(await managed(path.join(project, "osprey.toml")), project, "the manifest finds its project");
      assert.strictEqual(await managed(path.join(top, "docs")), top, "outside any project, the workspace folder");
      assert.strictEqual(picker.callCount, 0);
    } finally {
      fs.rmSync(top, { recursive: true, force: true });
    }
  });

  test("single-folder workspace without root manifest asks which nested project to manage (#479)", async () => {
    const top = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "osprey-multi-nested-")));
    const studio = path.join(top, "src", "studio");
    const osc = path.join(top, "src", "osc");
    fs.mkdirSync(studio, { recursive: true });
    fs.mkdirSync(osc, { recursive: true });
    const studioManifest = path.join(studio, "osprey.toml");
    const oscManifest = path.join(osc, "osprey.toml");
    fs.writeFileSync(studioManifest, '[project]\nname = "studio"\n');
    fs.writeFileSync(oscManifest, '[project]\nname = "osc"\n');
    const folder = { name: "perception", index: 0, uri: Uri.file(top) };
    sinon.stub(workspace, "workspaceFolders").get(() => [folder]);
    sinon.stub(workspace, "findFiles").resolves([Uri.file(oscManifest), Uri.file(studioManifest)]);
    const picker = sinon.stub(window, "showQuickPick").resolves({ label: "src/studio", uri: Uri.file(studio) } as never);
    try {
      const chosen = await folderFor();
      assert.strictEqual(picker.callCount, 1, "prompts instead of opening the manifest-less root");
      assert.strictEqual(chosen?.fsPath, studio);
      picker.resolves(undefined);
      assert.strictEqual(await folderFor(), undefined, "cancelling never falls back to a nested project");
    } finally {
      fs.rmSync(top, { recursive: true, force: true });
    }
  });
});

// Every editor surface reads `osprey.packages.registry` through one validator, so a setting the
// package commands refuse is refused by the package manager too, and a cleared setting means the default.
const REFUSED_REGISTRIES = ["http://packages.example", "https://user:secret@example.com", "https://example.com/path",
  "https://example.com/?token=x", "https://example.com/#top", "ftp://127.0.0.1", "http://192.168.1.10:8787"];

/** A loopback registry that only answers its health check, on every loopback address. */
async function withHealthyLoopback(run: (port: number) => Promise<void>): Promise<void> {
  const server = http.createServer((request, response) => { response.statusCode = request.url === "/v1/health" ? 200 : 404; response.end(); });
  await new Promise<void>((resolve) => server.listen(0, "::", resolve));
  try { await run((server.address() as { port: number }).port); }
  finally { server.closeAllConnections(); await new Promise<void>((resolve) => server.close(() => resolve())); }
}

/** `prompts` holds the registry prompts only; any `osprey.*` change also announces a restart. */
interface Opened { readonly panel?: WebviewPanel; readonly errors: string[]; readonly prompts: string[] }

/** Opens the package manager for `folder` (or the only project) with `osprey.packages.registry` set to `origin`. */
async function openWithRegistry(origin: string, folder?: Uri): Promise<Opened> {
  const panels = sinon.spy(window, "createWebviewPanel");
  const errors = sinon.stub(window, "showErrorMessage").resolves(undefined);
  const prompts = sinon.stub(window, "showInformationMessage").resolves(undefined);
  try {
    await withRegistrySetting(origin, async () => { await commands.executeCommand("osprey.packages.open", folder); });
    const panel = panels.lastCall?.returnValue as WebviewPanel | undefined;
    return { panel, errors: errors.getCalls().map((call) => String(call.args[0])), prompts: prompts.getCalls().map((call) => String(call.args[0])).filter((prompt) => prompt.includes("registry")) };
  } finally {
    panels.restore(); errors.restore(); prompts.restore();
  }
}

function assertOpened(opened: Opened, origin: string): void {
  assert.deepStrictEqual([opened.errors, opened.prompts], [[], []], `${origin} is a usable registry`);
  assert.ok(opened.panel, `${origin} opens the package manager`);
  assert.strictEqual(opened.panel.title, "Osprey Packages");
  opened.panel.dispose();
}

suite("package registry setting", () => {
  suiteSetup(activateWithServer);
  teardown(() => sinon.restore());

  test("the package manager refuses every registry the package commands refuse, and opens every one they accept", async () => {
    const folder = workspace.workspaceFolders?.[0]?.uri;
    assert.ok(folder, "runner supplies a real project");
    for (const origin of REFUSED_REGISTRIES) {
      const opened = await openWithRegistry(origin, folder);
      assert.strictEqual(opened.panel, undefined, `${origin} opens no package manager`);
      assert.deepStrictEqual(opened.errors, ["Osprey Packages: The osprey.packages.registry address in the workspace settings is not usable: Package registry must be an HTTPS origin (HTTP is allowed only on loopback)."], origin);
    }
    await withHealthyLoopback(async (port) => {
      for (const origin of [`http://127.0.0.1:${port}`, `http://localhost:${port}`, `http://[::1]:${port}`, "https://localhost:1"]) {
        assertOpened(await openWithRegistry(origin, folder), origin);
      }
    });
    assertOpened(await openWithRegistry("", folder), "a cleared setting (the official registry)");
  });

  test("the default registry is the official hosted one, never a local server", async () => {
    // One origin for the setting, the resolver and the words that describe them, so they cannot drift.
    const official = OFFICIAL_REGISTRY;
    assert.strictEqual(official, "https://packages-api.ospreylang.dev");
    const extensionRoot = path.resolve(__dirname, "..", "..", "..");
    for (const page of ["README.md", "../website/src/docs/package-manager.md"]) {
      assert.ok(fs.readFileSync(path.join(extensionRoot, page), "utf8").includes(official), `${page} names the official registry`);
    }
    const setting = workspace.getConfiguration("osprey").inspect<string>("packages.registry");
    assert.strictEqual(setting?.defaultValue, official, "an untouched setting points at the official registry");
    await withRegistrySetting("", async () => {
      assert.strictEqual(registryFor(workspace.workspaceFolders?.[0]?.uri), official, "a cleared setting points at the official registry");
    });
  });

  test("a single-project window opens its only project without asking", async () => {
    const folder = workspace.workspaceFolders?.[0];
    assert.ok(folder);
    sinon.stub(workspace, "workspaceFolders").get(() => [folder]);
    const picker = sinon.stub(window, "showQuickPick");
    assert.strictEqual((await folderFor())?.toString(), folder.uri.toString(), "one project needs no picker");
    await withHealthyLoopback(async (port) => assertOpened(await openWithRegistry(`http://127.0.0.1:${port}`), "the only project"));
    assert.strictEqual(picker.callCount, 0, "neither the resolver nor the command asks");
  });

  test("a window with no project opens nothing and says why", async () => {
    sinon.stub(workspace, "workspaceFolders").get(() => undefined);
    const picker = sinon.stub(window, "showQuickPick");
    assert.strictEqual(await folderFor(), undefined, "no project resolves");
    assert.deepStrictEqual(hostBridge({ extensionPath: "/extension" } as ExtensionContext).workspaceFolders, [], "the capability host sees no folders");
    const opened = await openWithRegistry("https://localhost:1");
    assert.deepStrictEqual([opened.panel, opened.prompts], [undefined, []], "nothing opens or is offered");
    assert.deepStrictEqual(opened.errors, ["Open a workspace folder before managing Osprey packages."]);
    assert.strictEqual(picker.callCount, 0, "there is nothing to choose from");
  });

  test("registry override levels follow folder > workspace > global > default and refuse invalid values at each level without fallback", async () => {
    const folders = workspace.workspaceFolders;
    assert.ok(folders && folders.length >= 2, "two-project fixture has at least two workspace folders");
    const [first, second] = folders;
    const rootCfg = (): ReturnType<typeof workspace.getConfiguration> => workspace.getConfiguration("osprey");
    const firstCfg = (): ReturnType<typeof workspace.getConfiguration> => workspace.getConfiguration("osprey", first.uri);
    const prev = firstCfg().inspect<string>("packages.registry");
    try {
      await firstCfg().update("packages.registry", undefined, ConfigurationTarget.WorkspaceFolder);
      await rootCfg().update("packages.registry", undefined, ConfigurationTarget.Workspace);
      await rootCfg().update("packages.registry", undefined, ConfigurationTarget.Global);
      assertRegistries(first.uri, second.uri, { origin: OFFICIAL_REGISTRY, level: "default" }, { origin: OFFICIAL_REGISTRY, level: "default" });

      await rootCfg().update("packages.registry", "https://global.example", ConfigurationTarget.Global);
      assertRegistries(first.uri, second.uri, { origin: "https://global.example", level: "globalValue" }, { origin: "https://global.example", level: "globalValue" });

      await rootCfg().update("packages.registry", "https://workspace.example", ConfigurationTarget.Workspace);
      assertRegistries(first.uri, second.uri, { origin: "https://workspace.example", level: "workspaceValue" }, { origin: "https://workspace.example", level: "workspaceValue" });

      await firstCfg().update("packages.registry", "https://folder.example", ConfigurationTarget.WorkspaceFolder);
      assertRegistries(first.uri, second.uri, { origin: "https://folder.example", level: "workspaceFolderValue" }, { origin: "https://workspace.example", level: "workspaceValue" });

      // Invalid values at each level must be refused with the level name and never fall back.
      await firstCfg().update("packages.registry", "http://bad.example", ConfigurationTarget.WorkspaceFolder);
      assert.throws(() => resolveRegistry(first.uri), /The osprey\.packages\.registry address in this folder's settings is not usable:/);
      assert.deepStrictEqual(resolveRegistry(second.uri), { origin: "https://workspace.example", level: "workspaceValue" });

      await firstCfg().update("packages.registry", undefined, ConfigurationTarget.WorkspaceFolder);
      await rootCfg().update("packages.registry", "http://bad.example", ConfigurationTarget.Workspace);
      assert.throws(() => resolveRegistry(first.uri), /The osprey\.packages\.registry address in the workspace settings is not usable:/);

      await rootCfg().update("packages.registry", undefined, ConfigurationTarget.Workspace);
      await rootCfg().update("packages.registry", "http://bad.example", ConfigurationTarget.Global);
      assert.throws(() => resolveRegistry(first.uri), /The osprey\.packages\.registry address in your user settings is not usable:/);
    } finally {
      await firstCfg().update("packages.registry", prev?.workspaceFolderValue, ConfigurationTarget.WorkspaceFolder);
      await rootCfg().update("packages.registry", prev?.workspaceValue, ConfigurationTarget.Workspace);
      await rootCfg().update("packages.registry", prev?.globalValue, ConfigurationTarget.Global);
    }
  });
});

// #570: a repository pins the compiler it builds with a RELATIVE path in its
// checked-in settings; the language server must run that build, not the
// bundled release that predates the branch's language changes. [EDITOR-VERSIONING]
suite("workspace-relative compiler path", () => {
  const unbundled = { asAbsolutePath: (rel: string) => path.join("/no-bundle-570", rel) } as ExtensionContext;

  /** Resolve the server command under `compiler`/`server` settings, collecting warnings. */
  async function resolveUnder(compiler: string, server: string): Promise<{ command: string; warnings: string[] }> {
    const config = workspace.getConfiguration("osprey");
    await config.update("server.compilerPath", compiler, ConfigurationTarget.Global);
    await config.update("server.path", server, ConfigurationTarget.Global);
    const warnings: string[] = [];
    return { command: resolveServerCommand(unbundled, (m) => warnings.push(m)), warnings };
  }

  test("every shape of compiler setting resolves to the right binary, and the server runs the workspace build", async () => {
    await activateWithServer();
    const client = lspClient();
    const spawned = (): string | undefined =>
      client.isRunning() ? (client as unknown as { _serverProcess?: { spawnfile?: string } })._serverProcess?.spawnfile : undefined;
    const built = resolveBuiltOsprey();
    assert.ok(built, "build the Osprey compiler before this suite");
    const root = workspace.workspaceFolders?.[0]?.uri.fsPath;
    assert.ok(root, "the fixture workspace has a first folder");
    const exe = path.basename(built);
    const local = path.join(root, "build-570", exe);
    fs.mkdirSync(path.dirname(local), { recursive: true });
    fs.copyFileSync(built, local);
    fs.chmodSync(local, 0o755);
    const shapes: ReadonlyArray<[string, string, string]> = [
      [`build-570/${exe}`, local, "a relative path resolves in the first folder"],
      [`./build-570/${exe}`, local, "so does one that leads with ./"],
      [`nested/../build-570/${exe}`, local, "and one that walks back up"],
      [`../outside-570/${exe}`, path.join(path.dirname(root), "outside-570", exe), "a path above the folder is still anchored at it"],
      [built, built, "an absolute path is left alone"],
      ["osprey", "osprey", "a bare command stays for PATH lookup"],
      ["osprey.exe", "osprey.exe", "so does a bare Windows command"],
      ["", "", "no setting stays no setting"],
    ];
    for (const [value, expected, why] of shapes) assert.strictEqual(inWorkspace(value), expected, `${why}: ${value}`);
    const config = workspace.getConfiguration("osprey");
    const before = config.inspect<string>("server.compilerPath")?.globalValue || built;
    const beforeServer = config.inspect<string>("server.path")?.globalValue ?? "";
    try {
      let got = await resolveUnder(`build-570/${exe}`, "");
      assert.deepStrictEqual(got, { command: local, warnings: [] }, "compilerPath: the workspace build, silently");
      got = await resolveUnder("", `./build-570/${exe}`);
      assert.deepStrictEqual(got, { command: local, warnings: [] }, "the legacy server.path resolves the same way");
      got = await resolveUnder(built, `build-570/${exe}`);
      assert.strictEqual(got.command, built, "compilerPath wins over server.path");
      got = await resolveUnder("missing-570/osprey", "");
      assert.strictEqual(got.command, "osprey", "a missing workspace build falls back, never fails to spawn");
      assert.strictEqual(got.warnings.length, 1, "with exactly one warning");
      assert.ok(got.warnings[0].includes(path.join(root, "missing-570", "osprey")), `naming the resolved path: ${got.warnings[0]}`);
      assert.ok(got.warnings[0].includes("Correct the path in Settings, or clear it") && !got.warnings[0].includes("make "), `and how to fix it, without a command only this repository has: ${got.warnings[0]}`);
      await resolveUnder(`build-570/${exe}`, "");
      await waitFor(spawned, (file) => file === local, 30_000, "the server restarted on the workspace build");
      const document = await workspace.openTextDocument({ language: "osprey", content: "fn answer() = 42\nprint(answer())\n" });
      const symbols = await client.sendRequest<unknown[]>("textDocument/documentSymbol", { textDocument: { uri: document.uri.toString() } });
      assert.ok(Array.isArray(symbols) && symbols.length > 0, "the workspace build answers real requests");
    } finally {
      await resolveUnder(before, beforeServer);
      await waitFor(spawned, (file) => file === before, 30_000, "the server back on the original compiler");
      fs.rmSync(path.dirname(local), { recursive: true, force: true });
    }
  });
});

function writeFakePkgClient(root: string): string {
  const graph = JSON.stringify({
    direct: ["@demo/reloaded"],
    packages: [{ key: "@demo/reloaded", version: "0.1.0", dependencies: [], findings: [], present: true }],
    findings: [],
  });
  const script = path.join(root, "fake-pkg.cjs");
  fs.writeFileSync(script, `process.stdin.resume(); console.log(JSON.stringify({ status: 0, lines: [${JSON.stringify(graph)}] }));`);
  const exe = path.join(root, "osprey-pkg");
  fs.writeFileSync(exe, `#!/bin/sh\nexec "${process.execPath}" "${script}"\n`, { mode: 0o755 });
  return exe;
}

function stubExplorerForReload(root: string, subscriptions: { dispose(): unknown }[]) {
  const noop = new Disposable(() => undefined);
  const state = { get: sinon.stub().returns(undefined), update: sinon.stub().resolves(undefined) };
  const ctx = { subscriptions, workspaceState: state } as unknown as ExtensionContext;
  sinon.stub(commands, "registerCommand").returns(noop);
  const view = Object.assign(new Disposable(() => undefined), {
    visible: false,
    description: undefined,
    reveal: sinon.stub().resolves(undefined),
  });
  sinon.stub(window, "createTreeView").returns(view as never);
  return registerModuleExplorer(ctx, () => resolveBuiltOsprey() ?? "osprey", defaultFrontend(path.join(root, "no-bundle")));
}

async function firstProjectDependencies(provider: ReturnType<typeof registerModuleExplorer>): Promise<string[]> {
  const [project] = await provider.getChildren();
  assert.ok(project, "fixture workspace provides a project");
  const depsGroup = (await provider.getChildren(project)).find((node) => node.label === "Dependencies");
  assert.ok(depsGroup, "project lists a Dependencies group");
  return (await provider.getChildren(depsGroup)).map((node) => node.label);
}

function withFrontendSetting(
  value: string,
  run: (config: ReturnType<typeof workspace.getConfiguration>) => Promise<void>,
): Promise<void> {
  const config = workspace.getConfiguration("osprey");
  const prev = config.inspect<string>("packages.frontendPath")?.globalValue;
  return Promise.resolve(config.update("packages.frontendPath", value, ConfigurationTarget.Global))
    .then(() => run(config))
    .finally(() => config.update("packages.frontendPath", prev, ConfigurationTarget.Global));
}

async function assertReloadsOnSettingChange(root: string, subscriptions: { dispose(): unknown }[]): Promise<void> {
  const exe = writeFakePkgClient(root);
  await withFrontendSetting(path.join(root, "missing-pkg"), async (config) => {
    const provider = stubExplorerForReload(root, subscriptions);
    let refreshed = 0;
    subscriptions.push(provider.onDidChangeTreeData(() => { refreshed += 1; }));
    assert.deepStrictEqual(await firstProjectDependencies(provider), ["Dependencies unavailable"]);
    await config.update("packages.frontendPath", exe, ConfigurationTarget.Global);
    await waitFor(() => refreshed, (count) => count > 0, 10_000, "Module Explorer refreshed on frontendPath change");
    assert.deepStrictEqual(await firstProjectDependencies(provider), ["@demo/reloaded"]);
  });
}

suite("package client configuration reload (#1027)", () => {
  test("changing osprey.packages.frontendPath reloads Dependencies without a manual refresh", async () => {
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "osprey-1027-cfg-"));
    const subscriptions: { dispose(): unknown }[] = [];
    try {
      await assertReloadsOnSettingChange(root, subscriptions);
    } finally {
      sinon.restore();
      subscriptions.forEach((item) => item.dispose());
      fs.rmSync(root, { recursive: true, force: true });
    }
  });
});
