import * as assert from "assert";
import { createHash } from "crypto";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as vscode from "vscode";
import { readAsks, requests } from "../../client/src/osprey-ui/asks";
import { createLocalExecutor } from "../../client/src/osprey-ui/local-capabilities";
import { startNativeRuntime } from "../../client/src/osprey-ui/wasi-runner";
import { EVENT } from "../../client/src/osprey-ui/webview/events";
import { waitFor } from "./editor";

interface BundledHost {
  readonly key: string;
  readonly command: string;
  readonly title: string;
  readonly artifact: string;
  readonly assets: string;
  readonly capabilities: readonly string[];
  readonly opens?: {
    readonly argument: string;
    readonly files?: readonly { readonly pattern: string }[];
  };
}

async function installedOsprey() {
  const extension = vscode.extensions.getExtension("nimblesite.osprey");
  assert.ok(extension, "Osprey must be installed from the VSIX");
  await extension.activate();
  return extension;
}

function checkedWasm(file: string, expected: string | undefined) {
  const wasm = fs.readFileSync(file);
  assert.strictEqual(createHash("sha256").update(wasm).digest("hex"), expected);
  assert.ok(
    WebAssembly.validate(wasm),
    "the installed application must be valid WASM",
  );
  return new WebAssembly.Module(wasm);
}

async function deliverReads(
  runtime: ReturnType<typeof startNativeRuntime>,
  opened: Awaited<ReturnType<typeof runtime.open>>,
  folder: string,
  host: BundledHost,
  store: string,
  sample: string,
) {
  const execute = createLocalExecutor({
    assetRoot: path.join(folder, host.assets),
    storeRoot: store,
    granted: host.capabilities,
    documents: [sample],
  });
  const asked = requests(readAsks(opened.runs.asks, opened.runs.text)).filter(
    (ask) => ask.kind === "read-texts",
  );
  let combined = new TextDecoder().decode(opened.runs.text);
  for (const ask of asked) {
    const done = await execute(ask, new Map());
    for (const write of done.slices ?? []) runtime.hold(write.key, write.text);
    const next = await runtime.event({
      kind: EVENT.completed,
      ordinal: 0,
      words: ask.ticket,
      detail: done.detail,
      x: 0,
      y: 0,
      down: true,
      shift: false,
    });
    assert.strictEqual(
      next.status,
      0,
      `${host.key} completion for ${ask.ticket} failed`,
    );
    combined += new TextDecoder().decode(next.runs.text);
  }
  assert.ok(
    combined.includes(path.basename(sample)),
    `${host.key} frame did not show opened file ${path.basename(sample)}`,
  );
}

async function verifyLiveFrame(
  module: WebAssembly.Module,
  folder: string,
  host: BundledHost,
  sample?: string,
) {
  const store = fs.mkdtempSync(path.join(os.tmpdir(), "osprey-app-live-"));
  const runtime = startNativeRuntime(module);
  try {
    const args = sample && host.opens ? [host.opens.argument, sample] : [];
    const opened = await runtime.open({
      platform: "vscode",
      now: 1_700_000_000,
      offset: 0,
      home: store,
      dark: true,
      arguments: args,
    });
    assert.strictEqual(
      opened.status,
      0,
      `${host.key} first frame returned nonzero status ${opened.status}`,
    );
    assert.ok(
      opened.runs.views.byteLength > 0 && opened.runs.text.byteLength > 0,
      `${host.key} drew an empty first frame`,
    );
    if (sample)
      await deliverReads(runtime, opened, folder, host, store, sample);
  } finally {
    runtime.dispose();
    fs.rmSync(store, { recursive: true, force: true });
  }
}

async function exercisePanel(
  command: string,
  title: string,
  resource?: vscode.Uri,
) {
  const panels = (): vscode.Tab[] =>
    vscode.window.tabGroups.all
      .flatMap((group) => group.tabs)
      .filter(
        (tab) =>
          tab.input instanceof vscode.TabInputWebview && tab.label === title,
      );
  assert.strictEqual(panels().length, 0, "no panel before the command runs");
  await vscode.commands.executeCommand(command, resource);
  await waitFor(
    () => panels().length,
    (count) => count === 1,
    `${command} opens its panel`,
  );
  await vscode.commands.executeCommand(command, resource);
  assert.strictEqual(panels().length, 1, `${command} reuses its one panel`);
  await vscode.window.tabGroups.close(panels());
  await waitFor(
    () => panels().length,
    (count) => count === 0,
    "the panel closes",
  );
}

suite("installed VSIX packages", () => {
  test("ships the exact package client and WASM workspace and activates package commands", async () => {
    const extension = await installedOsprey();
    const platform = `${process.platform === "win32" ? "win32" : process.platform === "darwin" ? "darwin" : "linux"}-${process.arch === "arm64" ? "arm64" : "x64"}`;
    const executable =
      process.platform === "win32" ? "osprey-pkg.exe" : "osprey-pkg";
    const client = path.join(
      extension.extensionPath,
      "bin",
      platform,
      executable,
    );
    assert.strictEqual(
      createHash("sha256").update(fs.readFileSync(client)).digest("hex"),
      process.env.OSPREY_VSIX_PACKAGE_CLIENT_SHA256,
    );
    checkedWasm(
      path.join(path.dirname(client), "package-workspace.wasm"),
      process.env.OSPREY_VSIX_PACKAGE_WORKSPACE_SHA256,
    );
    const commands = await vscode.commands.getCommands(true);
    for (const command of [
      "osprey.packages.open",
      "osprey.packages.add",
      "osprey.packages.remove",
      "osprey.packages.startLocalRegistry",
      "osprey.packages.stopLocalRegistry",
    ])
      assert.ok(commands.includes(command));
  });

  test("the installed Module Explorer contributes its view and refreshes", async () => {
    const extension = await installedOsprey();
    const views = extension.packageJSON.contributes.views.ospreyDebug.map(
      (view: { id: string }) => view.id,
    );
    assert.ok(views.includes("osprey.moduleExplorer"));
    const commands = await vscode.commands.getCommands(true);
    for (const command of [
      "osprey.modules.refresh",
      "osprey.modules.open",
      "osprey.modules.managePackages",
    ])
      assert.ok(commands.includes(command), command);
    await vscode.commands.executeCommand("osprey.modules.refresh");
    await vscode.commands.executeCommand("osprey.moduleExplorer.focus");
  });

  test("every bundled Osprey Native application is whole, declared and opens one reused panel [EDITOR-VSIX-WORKBENCH]", async function () {
    this.timeout(120_000);
    const extension = await installedOsprey();
    const apps = path.join(
      extension.extensionPath,
      "bin",
      `${process.platform}-${process.arch}`,
      "apps",
    );
    const folders = fs.readdirSync(apps).map((name) => path.join(apps, name));
    assert.ok(
      folders.length > 0,
      "the installed VSIX carries the applications Osprey Native deployed",
    );
    const declared = extension.packageJSON.contributes.commands.map(
      (item: { command: string }) => item.command,
    );
    for (const folder of folders) {
      const host = JSON.parse(
        fs.readFileSync(path.join(folder, "vscode-host.json"), "utf8"),
      ) as BundledHost;
      const release = JSON.parse(
        fs.readFileSync(path.join(folder, "bundle.json"), "utf8"),
      ) as { files: Record<string, string> };
      for (const [name, digest] of Object.entries(release.files)) {
        assert.strictEqual(
          createHash("sha256")
            .update(fs.readFileSync(path.join(folder, name)))
            .digest("hex"),
          digest,
          name,
        );
      }
      const module = checkedWasm(
        path.join(folder, host.artifact),
        release.files[host.artifact],
      );
      assert.ok(
        declared.includes(host.command),
        `${host.command} is declared in package.json`,
      );
      assert.ok(
        (await vscode.commands.getCommands(true)).includes(host.command),
        `${host.command} is registered`,
      );
      await verifyLiveFrame(module, folder, host);
      await exercisePanel(host.command, host.title);
      const pattern = host.opens?.files?.[0]?.pattern;
      if (pattern) {
        const scratch = fs.mkdtempSync(path.join(os.tmpdir(), "osprey-open-"));
        const sample = path.join(scratch, `AndSwap${pattern.slice(1)}`);
        fs.writeFileSync(
          sample,
          "theorem and_swap (p q : Prop) : p ∧ q → q ∧ p := fun h => ⟨h.2, h.1⟩\n",
        );
        try {
          await verifyLiveFrame(module, folder, host, sample);
          await exercisePanel(
            host.command,
            host.title,
            vscode.Uri.file(sample),
          );
        } finally {
          fs.rmSync(scratch, { recursive: true, force: true });
        }
      }
    }
  });
});
