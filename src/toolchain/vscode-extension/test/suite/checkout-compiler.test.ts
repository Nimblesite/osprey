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
  TransportKind,
} from "vscode-languageclient/node";
import { newerCheckoutCompiler, resolveServerCommand, serverExecutable, shipwrightPlatform } from "../../client/src/client-config";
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
  test("the server starts over stdio, and on macOS hands freed memory back (#1030)", () => {
    const baseEnv = { PATH: "/opt/homebrew/bin:/usr/bin", HOME: "/Users/osprey" };
    for (const platform of ["darwin", "linux", "win32"] as const) {
      const server = serverExecutable("/opt/osprey", platform, baseEnv);
      assert.equal(server.command, "/opt/osprey", platform);
      assert.deepEqual(server.args, ["lsp"], platform);
      assert.equal(server.transport, TransportKind.stdio, platform);
      const expected =
        platform === "darwin"
          ? { env: { ...baseEnv, MallocSpaceEfficient: "1" } }
          : undefined;
      assert.deepEqual(server.options, expected, platform);
    }
    const live = serverExecutable("/opt/osprey", "darwin");
    assert.equal(live.options?.env?.MallocSpaceEfficient, "1");
    assert.equal(live.options?.env?.PATH, process.env.PATH);
  });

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

  /** Run `body` in a window with `folders` open, trusted or not, and `compilerPath` set. */
  function inWindow<T>(folders: string[], trusted: boolean, compilerPath: string, body: () => T): T {
    const open = folders.map((folder, index) => ({ uri: vscode.Uri.file(folder), name: `f${index}`, index }));
    const settings = { get: (key: string) => (key === "server.compilerPath" ? compilerPath : undefined) };
    const stand = { workspaceFolders: open, isTrusted: trusted, getConfiguration: () => settings };
    const before = Object.keys(stand).map((key) => [key, Object.getOwnPropertyDescriptor(vscode.workspace, key)] as const);
    try {
      for (const [key, value] of Object.entries(stand)) {
        Object.defineProperty(vscode.workspace, key, { value, configurable: true });
      }
      return body();
    } finally {
      for (const [key, was] of before) {
        if (was) Object.defineProperty(vscode.workspace, key, was);
      }
    }
  }

  /** The server the editor starts, and what it warns of. */
  function served(folders: string[], trusted = true, compilerPath = "", version = "0.0.0-dev"): [string, string[]] {
    const warnings: string[] = [];
    const context = extension(home, version);
    const server = inWindow(folders, trusted, compilerPath, () =>
      resolveServerCommand(context, (message) => warnings.push(message)),
    );
    return [path.normalize(server).toLowerCase(), warnings];
  }
  const is = (file: string): string => path.normalize(file).toLowerCase();

  test("only a trusted window runs the checkout's build", () => {
    assert.deepEqual(served([checkout]), [is(built), []]);
    assert.deepEqual(served([checkout], false), [is(bundled), []], "an untrusted folder's program is never run");
    assert.deepEqual(served([checkout], true, "", "0.51.2"), [is(bundled), []], "a release keeps its own");
    assert.deepEqual(served([]), [is(bundled), []]);
  });

  test("a path in the setting wins over the bundled compiler and the checkout's", () => {
    const named = write(path.join(home, "named folder/žlutý", `osprey${EXE}`));
    assert.deepEqual(served([checkout], true, named), [is(named), []]);
    fs.utimesSync(named, new Date("2020-01-01"), new Date("2020-01-01"));
    assert.deepEqual(served([checkout], true, named), [is(named), []], "however old it is");
    const pinned = write(path.join(checkout, "tools", `osp${EXE}`));
    assert.deepEqual(served([checkout], true, `tools/osp${EXE}`), [is(pinned), []], "relative to the first folder");
    assert.deepEqual(served([checkout], true, "osprey-nightly"), ["osprey-nightly", []], "a bare name is left to PATH");
    const missing = path.join(home, "gone", `osprey${EXE}`);
    const [server, warnings] = served([checkout], true, missing);
    assert.equal(server, is(built), "a path to nothing falls back to what the editor would have used");
    assert.equal(warnings.length, 1);
    const [warning = ""] = warnings;
    assert.ok(warning.includes(`"${missing}" does not exist`), warning);
  });

  test("the newest build of several open checkouts is used", () => {
    const second = path.join(home, "second checkout");
    const newest = write(path.join(second, "target", "release", `osprey${EXE}`));
    write(path.join(second, "src/toolchain/crates/osprey-cli/Cargo.toml"));
    fs.utimesSync(newest, new Date("2026-03-01"), new Date("2026-03-01"));
    for (const open of [[checkout, second], [second, checkout]]) {
      assert.deepEqual(served(open), [is(newest), []], open.join());
    }
    fs.utimesSync(newest, OLD, OLD);
    assert.deepEqual(served([second, checkout]), [is(built), []], "an old build in the first does not hide it");
    fs.utimesSync(built, OLD, OLD);
    assert.deepEqual(served([second, checkout]), [is(bundled), []], "neither is newer than the bundled one");
  });

  test("with no bundled compiler, the checkout's build and then PATH", () => {
    fs.rmSync(bundled);
    fs.utimesSync(built, OLD, OLD);
    assert.deepEqual(served([checkout]), [is(built), []], "any build beats none");
    assert.deepEqual(served([checkout], false), ["osprey", []]);
    assert.deepEqual(served([checkout], true, "", "0.51.2"), ["osprey", []]);
    fs.rmSync(built);
    assert.deepEqual(served([checkout]), ["osprey", []]);
  });

  test("the server it picks reports a package's missing example as an error", async function () {
    this.timeout(testDeadline(30_000));
    fs.rmSync(built);
    fs.symlinkSync(present(resolveBuiltOsprey(), "built compiler"), built);
    write(path.join(checkout, "kit/osprey.toml"), '[package]\nname = "@fixture/kit"\nversion = "1.0.0"\n\n[project]\nname = "kit"\nsource_roots = ["src"]\n\n[lints]\nunexampled-export = "deny"\n');
    const file = write(path.join(checkout, "kit/src/twice.osp"), SOURCE);
    const server = inWindow([checkout], true, "", () => resolveServerCommand(extension(home, "0.0.0-dev")));
    assert.equal(server, vscode.Uri.file(built).fsPath);
    const { diagnostics } = await published(server, file);
    const missing = diagnostics.filter((one) => String(one.message).includes("has no example"));
    assert.equal(missing.length, 1, JSON.stringify(diagnostics));
    assert.equal(present(missing[0], "diagnostic").severity, DiagnosticSeverity.Error);
    assert.equal(present(missing[0], "diagnostic").range.start.line, 4);
  });
});
