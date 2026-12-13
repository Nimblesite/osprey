// Runs in the two-project fixture workspace (.vscode-test.js): which project a package command
// manages, and which registry setting it accepts.
import * as assert from "assert";
import * as fs from "fs";
import * as http from "http";
import * as os from "os";
import * as path from "path";
import * as sinon from "sinon";
import { commands, ConfigurationTarget, ExtensionContext, Uri, WebviewPanel, window, workspace } from "vscode";
import { folderFor, hostBridge } from "../../client/src/package-workspace";
import { OFFICIAL_REGISTRY, registryFor, resolveRegistry } from "../../client/src/local-registry";
import { activateWithServer, lspClient, waitFor } from "./profiler-kit";
import { withRegistrySetting } from "./real-registry-kit";
import { present, resolveBuiltOsprey } from "./osprey-test-env";
import { inWorkspace } from "../../client/src/client-config";

const roots = ["one", "two"].map((name, index) => ({ name, index, uri: Uri.file(`/work/${name}`) }));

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
      assert.deepStrictEqual(opened.errors, ["Osprey Packages: Invalid osprey.packages.registry at workspaceValue: Package registry must be an HTTPS origin (HTTP is allowed only on loopback)."], origin);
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
      assert.deepStrictEqual(resolveRegistry(first.uri), { origin: OFFICIAL_REGISTRY, level: "default" });
      assert.deepStrictEqual(resolveRegistry(second.uri), { origin: OFFICIAL_REGISTRY, level: "default" });

      await rootCfg().update("packages.registry", "https://global.example", ConfigurationTarget.Global);
      assert.deepStrictEqual(resolveRegistry(first.uri), { origin: "https://global.example", level: "globalValue" });
      assert.deepStrictEqual(resolveRegistry(second.uri), { origin: "https://global.example", level: "globalValue" });

      await rootCfg().update("packages.registry", "https://workspace.example", ConfigurationTarget.Workspace);
      assert.deepStrictEqual(resolveRegistry(first.uri), { origin: "https://workspace.example", level: "workspaceValue" });
      assert.deepStrictEqual(resolveRegistry(second.uri), { origin: "https://workspace.example", level: "workspaceValue" });

      await firstCfg().update("packages.registry", "https://folder.example", ConfigurationTarget.WorkspaceFolder);
      assert.deepStrictEqual(resolveRegistry(first.uri), { origin: "https://folder.example", level: "workspaceFolderValue" });
      assert.deepStrictEqual(resolveRegistry(second.uri), { origin: "https://workspace.example", level: "workspaceValue" });

      // Invalid values at each level must be refused with the level name and never fall back.
      await firstCfg().update("packages.registry", "http://bad.example", ConfigurationTarget.WorkspaceFolder);
      assert.throws(() => resolveRegistry(first.uri), /Invalid osprey\.packages\.registry at workspaceFolderValue:/);
      assert.deepStrictEqual(resolveRegistry(second.uri), { origin: "https://workspace.example", level: "workspaceValue" });

      await firstCfg().update("packages.registry", undefined, ConfigurationTarget.WorkspaceFolder);
      await rootCfg().update("packages.registry", "http://bad.example", ConfigurationTarget.Workspace);
      assert.throws(() => resolveRegistry(first.uri), /Invalid osprey\.packages\.registry at workspaceValue:/);

      await rootCfg().update("packages.registry", undefined, ConfigurationTarget.Workspace);
      await rootCfg().update("packages.registry", "http://bad.example", ConfigurationTarget.Global);
      assert.throws(() => resolveRegistry(first.uri), /Invalid osprey\.packages\.registry at globalValue:/);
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
  test("a relative compiler path names the workspace's own build, and every other shape passes through", async () => {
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
    assert.strictEqual(inWorkspace(`build-570/${exe}`), local, "a relative path resolves in the first folder");
    assert.strictEqual(inWorkspace(`./build-570/${exe}`), local, "so does one that leads with ./");
    assert.strictEqual(inWorkspace(built), built, "an absolute path is left alone");
    assert.strictEqual(inWorkspace("osprey"), "osprey", "a bare command stays for PATH lookup");
    assert.strictEqual(inWorkspace(""), "", "no setting stays no setting");
    const config = workspace.getConfiguration("osprey");
    const before = config.inspect<string>("server.compilerPath")?.globalValue || built;
    try {
      await config.update("server.compilerPath", `build-570/${exe}`, ConfigurationTarget.Global);
      await waitFor(spawned, (file) => file === local, 30_000, "the server restarted on the workspace build");
      assert.ok(client.isRunning(), "and it serves");
    } finally {
      await config.update("server.compilerPath", before, ConfigurationTarget.Global);
      await waitFor(spawned, (file) => file === before, 30_000, "the server back on the original compiler");
      fs.rmSync(path.dirname(local), { recursive: true, force: true });
    }
  });
});
