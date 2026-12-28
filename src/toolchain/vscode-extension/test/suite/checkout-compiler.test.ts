// The compiler an extension built in a checkout serves the editor with
// [EDITOR-VERSIONING-CHECKOUT]: the newest of the bundled one and the
// checkout's own build, seen through what each reports on a package file.
import * as assert from "node:assert/strict";
import { spawn } from "node:child_process";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { pathToFileURL } from "node:url";
import * as vscode from "vscode";
import {
  createProtocolConnection,
  DiagnosticSeverity,
  type PublishDiagnosticsParams,
  StreamMessageReader,
  StreamMessageWriter,
} from "vscode-languageclient/node";
import { newerCheckoutCompiler, resolveServerCommand, shipwrightPlatform } from "../../client/src/client-config";
import { present, resolveBuiltOsprey, testDeadline } from "./osprey-test-env";

const EXE = process.platform === "win32" ? ".exe" : "";
const [OLD, NEW] = [new Date("2026-01-01"), new Date("2026-02-01")];
const SOURCE = "namespace kit;\n/// Numbers.\nmodule Numbers {\n    /// The answer.\n    export fn answer() = 42\n}\n";

function write(file: string, text = ""): string {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, text);
  return file;
}

function extension(root: string, version: string): vscode.ExtensionContext {
  return {
    asAbsolutePath: (rel: string) => path.join(root, rel),
    extension: { packageJSON: { version } },
  } as unknown as vscode.ExtensionContext;
}

/** What `<compiler> lsp` publishes for `file`, spoken to as the editor does. */
async function published(compiler: string, file: string): Promise<PublishDiagnosticsParams> {
  const server = spawn(compiler, ["lsp"], { stdio: ["pipe", "pipe", "ignore"] });
  const link = createProtocolConnection(new StreamMessageReader(server.stdout), new StreamMessageWriter(server.stdin));
  const uri = pathToFileURL(file).href;
  try {
    const answer = new Promise<PublishDiagnosticsParams>((resolve) => {
      link.onNotification("textDocument/publishDiagnostics", (params: PublishDiagnosticsParams) => {
        if (params.uri === uri) resolve(params);
      });
    });
    link.listen();
    await link.sendRequest("initialize", { processId: process.pid, rootUri: null, capabilities: {} });
    await link.sendNotification("initialized", {});
    const text = fs.readFileSync(file, "utf8");
    await link.sendNotification("textDocument/didOpen", { textDocument: { uri, languageId: "osprey", version: 1, text } });
    return await answer;
  } finally {
    link.dispose();
    server.kill();
  }
}

suite("Checkout compiler [EDITOR-VERSIONING-CHECKOUT]", () => {
  let home = "";
  let checkout = "";
  let bundled = "";
  let built = "";

  setup(() => {
    home = fs.realpathSync(fs.mkdtempSync(path.join(os.tmpdir(), "osp-checkout-")));
    checkout = path.join(home, "checkout");
    bundled = write(path.join(home, "bin", shipwrightPlatform(), `osprey${EXE}`));
    built = write(path.join(checkout, "target", "release", `osprey${EXE}`));
    write(path.join(checkout, "src/toolchain/crates/osprey-cli/Cargo.toml"));
    fs.utimesSync(bundled, OLD, OLD);
    fs.utimesSync(built, NEW, NEW);
  });
  teardown(() => fs.rmSync(home, { recursive: true, force: true }));

  const chosen = (version: string, folders: string[]) =>
    newerCheckoutCompiler(extension(home, version), bundled, folders);

  test("a newer build of an open checkout wins, for a development extension only", () => {
    assert.equal(chosen("0.0.0-dev", [checkout]), built);
    assert.equal(chosen("0.0.0-dev", [home, checkout]), built, "the checkout is any open folder");
    assert.equal(chosen("0.51.2", [checkout]), undefined, "a release keeps its matched compiler");
    assert.equal(chosen("0.0.0-dev", []), undefined, "no folder is open");
    fs.utimesSync(bundled, NEW, NEW);
    assert.equal(chosen("0.0.0-dev", [checkout]), undefined, "the same age keeps the bundled one");
    fs.utimesSync(built, OLD, OLD);
    assert.equal(chosen("0.0.0-dev", [checkout]), undefined, "an older build never wins");
    fs.rmSync(built);
    assert.equal(chosen("0.0.0-dev", [checkout]), undefined, "nothing is built");
  });

  test("another project's target/release/osprey is never run", () => {
    fs.rmSync(path.join(checkout, "src"), { recursive: true });
    assert.equal(chosen("0.0.0-dev", [checkout]), undefined);
  });

  test("the server it picks reports a package's missing example as an error", async function () {
    this.timeout(testDeadline(30_000));
    fs.rmSync(built);
    fs.symlinkSync(present(resolveBuiltOsprey(), "built compiler"), built);
    write(path.join(checkout, "kit/osprey.toml"), '[package]\nname = "@fixture/kit"\nversion = "1.0.0"\n\n[project]\nname = "kit"\nsource_roots = ["src"]\n\n[lints]\nunexampled-export = "deny"\n');
    const file = write(path.join(checkout, "kit/src/twice.osp"), SOURCE);
    // `resolveServerCommand` reads the open folders and settings, so stand the checkout in for them.
    const settings = vscode.workspace.getConfiguration("osprey");
    const before = settings.inspect<string>("server.compilerPath")?.globalValue;
    const folders = Object.getOwnPropertyDescriptor(vscode.workspace, "workspaceFolders");
    assert.equal(before ?? "", "", "no setting names a compiler here");
    const open = [{ uri: vscode.Uri.file(checkout), name: "checkout", index: 0 }];
    Object.defineProperty(vscode.workspace, "workspaceFolders", { value: open, configurable: true });
    let server = "";
    try {
      server = resolveServerCommand(extension(home, "0.0.0-dev"));
    } finally {
      if (folders) Object.defineProperty(vscode.workspace, "workspaceFolders", folders);
    }
    assert.equal(server, vscode.Uri.file(built).fsPath);
    const { diagnostics } = await published(server, file);
    const missing = diagnostics.filter((one) => String(one.message).includes("has no example"));
    assert.equal(missing.length, 1, JSON.stringify(diagnostics));
    assert.equal(present(missing[0], "diagnostic").severity, DiagnosticSeverity.Error);
    assert.equal(present(missing[0], "diagnostic").range.start.line, 4);
  });
});
