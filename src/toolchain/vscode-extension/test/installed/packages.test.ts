import * as assert from "assert";
import { createHash } from "crypto";
import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";
import { waitFor } from "./editor";

async function installedOsprey() {
  const extension = vscode.extensions.getExtension("nimblesite.osprey");
  assert.ok(extension, "Osprey must be installed from the VSIX");
  await extension.activate();
  return extension;
}

function checkedWasm(file: string, expected: string | undefined) {
  const wasm = fs.readFileSync(file);
  assert.strictEqual(createHash("sha256").update(wasm).digest("hex"), expected);
  assert.ok(WebAssembly.validate(wasm), "the installed application must be valid WASM");
  return new WebAssembly.Module(wasm);
}

suite("installed VSIX packages", () => {
  test("ships the exact package client and WASM workspace and activates package commands", async () => {
    const extension = await installedOsprey();
    const platform = `${process.platform === "win32" ? "win32" : process.platform === "darwin" ? "darwin" : "linux"}-${process.arch === "arm64" ? "arm64" : "x64"}`;
    const executable = process.platform === "win32" ? "osprey-pkg.exe" : "osprey-pkg";
    const client = path.join(extension.extensionPath, "bin", platform, executable);
    assert.strictEqual(createHash("sha256").update(fs.readFileSync(client)).digest("hex"), process.env.OSPREY_VSIX_PACKAGE_CLIENT_SHA256);
    checkedWasm(path.join(path.dirname(client), "package-workspace.wasm"), process.env.OSPREY_VSIX_PACKAGE_WORKSPACE_SHA256);
    const commands = await vscode.commands.getCommands(true);
    for (const command of ["osprey.packages.open", "osprey.packages.add", "osprey.packages.remove", "osprey.packages.startLocalRegistry", "osprey.packages.stopLocalRegistry"]) assert.ok(commands.includes(command));
  });

  test("the installed Module Explorer contributes its view and refreshes", async () => {
    const extension = await installedOsprey();
    const views = extension.packageJSON.contributes.views.ospreyDebug.map((view: { id: string }) => view.id);
    assert.ok(views.includes("osprey.moduleExplorer"));
    const commands = await vscode.commands.getCommands(true);
    for (const command of ["osprey.modules.refresh", "osprey.modules.open", "osprey.modules.managePackages"])
      assert.ok(commands.includes(command), command);
    await vscode.commands.executeCommand("osprey.modules.refresh");
    await vscode.commands.executeCommand("osprey.moduleExplorer.focus");
  });

  test("every bundled Osprey Native application is whole, declared and opens one reused panel [EDITOR-VSIX-WORKBENCH]", async function () {
    this.timeout(120_000);
    const extension = await installedOsprey();
    const apps = path.join(extension.extensionPath, "bin", `${process.platform}-${process.arch}`, "apps");
    const folders = fs.readdirSync(apps).map((name) => path.join(apps, name));
    assert.ok(folders.length > 0, "the installed VSIX carries the applications Osprey Native deployed");
    const declared = extension.packageJSON.contributes.commands.map((item: { command: string }) => item.command);
    for (const folder of folders) {
      const host = JSON.parse(fs.readFileSync(path.join(folder, "vscode-host.json"), "utf8"));
      const release = JSON.parse(fs.readFileSync(path.join(folder, "bundle.json"), "utf8"));
      for (const [name, digest] of Object.entries(release.files)) {
        assert.strictEqual(createHash("sha256").update(fs.readFileSync(path.join(folder, name))).digest("hex"), digest, name);
      }
      checkedWasm(path.join(folder, host.artifact), release.files[host.artifact]);
      assert.ok(declared.includes(host.command), `${host.command} is declared in package.json`);
      assert.ok((await vscode.commands.getCommands(true)).includes(host.command), `${host.command} is registered`);
      const panels = (): vscode.Tab[] => vscode.window.tabGroups.all.flatMap((group) => group.tabs)
        .filter((tab) => tab.input instanceof vscode.TabInputWebview && tab.label === host.title);
      assert.strictEqual(panels().length, 0, "no panel before the command runs");
      await vscode.commands.executeCommand(host.command);
      await waitFor(() => panels().length, (count) => count === 1, `${host.command} opens its panel`);
      await vscode.commands.executeCommand(host.command);
      assert.strictEqual(panels().length, 1, `${host.command} reuses its one panel`);
      await vscode.window.tabGroups.close(panels());
      await waitFor(() => panels().length, (count) => count === 0, "the panel closes");
    }
  });
});
