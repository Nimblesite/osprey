import * as assert from "assert";
import { createHash } from "crypto";
import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";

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

  test("ships no proof workbench: Osprey Native owns it [REPO-SPLIT-NATIVE-APPS]", async () => {
    const extension = await installedOsprey();
    const platform = path.join(extension.extensionPath, "bin", `${process.platform}-${process.arch}`);
    assert.ok(fs.existsSync(platform), "the installed VSIX carries its platform bundle");
    for (const name of ["workbench.wasm", "workbench"]) assert.ok(!fs.existsSync(path.join(platform, name)), name);
    assert.ok(!(await vscode.commands.getCommands(true)).includes("osprey.workbench.open"));
  });
});
