// Implements [EDITOR-VSIX-WORKBENCH] [WORKBENCH-VSIX-LAUNCH] regressions:
// bundled native app discovery, strict host manifest validation, capability
// scoping, resource URI scheme checks, and system file dialogs.
import * as assert from "node:assert/strict";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import * as sinon from "sinon";
import { Uri, window, type ExtensionContext } from "vscode";
import { shipwrightPlatform } from "../../client/src/client-config";
import {
  bundledApplications,
  readHostManifest,
  registerNativeApplications,
} from "../../client/src/native-apps";
import { Ask } from "../../client/src/osprey-ui/asks";
import * as panel from "../../client/src/osprey-ui/panel";

const CHOOSE_FILE = 13;
const SAVE_FILE = 15;

function validManifest(
  overrides: Record<string, unknown> = {},
): Record<string, unknown> {
  return {
    key: "workbench",
    command: "osprey.test.nativeApp",
    view: "osprey.test.view",
    title: "Workbench",
    loading: "Loading",
    artifact: "app.wasm",
    assets: "assets",
    capabilities: ["read-texts", "choose-file", "save-file"],
    ...overrides,
  };
}

function writeApp(
  root: string,
  name: string,
  manifest: Record<string, unknown>,
): string {
  const folder = path.join(root, "bin", shipwrightPlatform(), "apps", name);
  fs.mkdirSync(path.join(folder, "assets"), { recursive: true });
  fs.writeFileSync(
    path.join(folder, "vscode-host.json"),
    JSON.stringify(manifest),
  );
  return folder;
}

function fakeContext(extensionPath: string, storage: string): ExtensionContext {
  return {
    extensionPath,
    extensionUri: Uri.file(extensionPath),
    globalStorageUri: Uri.file(storage),
    subscriptions: [],
  } as unknown as ExtensionContext;
}

function chooseAsk(filter: string): Ask {
  return new Ask(CHOOSE_FILE, "doc", [
    { field: 1, number: 0, text: filter },
    { field: 2, number: 64, text: "" },
    { field: 3, number: 0, text: "doc" },
  ]);
}

function saveAsk(name: string): Ask {
  return new Ask(SAVE_FILE, "exp", [
    { field: 1, number: 0, text: name },
    { field: 2, number: 0, text: "exp" },
  ]);
}

function captureRegistered(
  root: string,
): Map<string, panel.NativePanelOptions> {
  const registered = new Map<string, panel.NativePanelOptions>();
  sinon.stub(panel, "registerNativePanel").callsFake((_ctx, opts) => {
    registered.set(opts.command, opts);
    return { dispose: () => undefined };
  });
  registerNativeApplications(fakeContext(root, path.join(root, "storage")));
  return registered;
}

suite("bundled native applications", () => {
  let root: string;
  setup(() => {
    root = fs.mkdtempSync(path.join(os.tmpdir(), "osprey-native-apps-"));
  });
  teardown(() => {
    sinon.restore();
    fs.rmSync(root, { recursive: true, force: true });
  });

  test("bundledApplications ignores missing directories and folders without manifests", () => {
    assert.deepStrictEqual(bundledApplications(root), []);
    const valid = writeApp(root, "workbench", validManifest());
    fs.mkdirSync(
      path.join(root, "bin", shipwrightPlatform(), "apps", "stray"),
      { recursive: true },
    );
    assert.deepStrictEqual(bundledApplications(root), [valid]);
  });

  test("readHostManifest accepts minimal and full manifests and rejects invalid fields", () => {
    const min = readHostManifest(writeApp(root, "minimal", validManifest()));
    assert.strictEqual(min.stylesheet, undefined);
    assert.strictEqual(min.opens, undefined);
    const full = readHostManifest(
      writeApp(
        root,
        "full",
        validManifest({
          stylesheet: "app.css",
          symbols: "symbols.json",
          icon: "icon.svg",
          opens: { argument: "--open" },
        }),
      ),
    );
    assert.strictEqual(full.stylesheet, "app.css");
    assert.strictEqual(full.symbols, "symbols.json");
    assert.strictEqual(full.icon, "icon.svg");
    assert.deepStrictEqual(full.opens, { argument: "--open" });
  });

  test("readHostManifest refuses traversal names, empty text, and bad capabilities", () => {
    const cases: Record<string, unknown>[] = [
      { key: "../escape" },
      { key: 7 },
      { command: "" },
      { title: 42 },
      { stylesheet: "a/b.css" },
      { capabilities: "read-texts" },
      { capabilities: [1] },
      { opens: { argument: "" } },
    ];
    cases.forEach((bad, index) => {
      const folder = writeApp(root, `bad-${index}`, validManifest(bad));
      assert.throws(() => readHostManifest(folder), /Host manifest field/);
    });
  });

  test("registerNativeApplications scopes launch arguments, optional metadata, and URI schemes", async () => {
    writeApp(root, "minimal", validManifest({ command: "osprey.test.min" }));
    writeApp(
      root,
      "full",
      validManifest({
        key: "full",
        command: "osprey.test.full",
        stylesheet: "app.css",
        symbols: "symbols.json",
        icon: "icon.svg",
        opens: { argument: "--file" },
      }),
    );
    const registered = captureRegistered(root);
    const minApp = await registered
      .get("osprey.test.min")!
      .prepare(Uri.file(path.join(root, "ignored.lean")));
    assert.ok(minApp);
    assert.strictEqual(minApp.key, JSON.stringify(["workbench"]));
    assert.strictEqual(minApp.stylesheet, undefined);
    const fullOpts = registered.get("osprey.test.full")!;
    const noDoc = await fullOpts.prepare(undefined);
    assert.ok(noDoc);
    assert.strictEqual(noDoc.key, JSON.stringify(["full"]));
    assert.deepStrictEqual(
      [noDoc.stylesheet, noDoc.symbols, noDoc.icon],
      ["app.css", "symbols.json", "icon.svg"],
    );
    const file = path.join(root, "proof.lean");
    const withDoc = await fullOpts.prepare(Uri.file(file));
    assert.ok(withDoc);
    assert.strictEqual(withDoc.key, JSON.stringify(["full", "--file", file]));
    await assert.rejects(
      fullOpts.prepare(Uri.parse("untitled:scratch.lean")),
      /Unsupported document scheme: untitled/,
    );
  });

  test("registered application dialogs enforce file scheme and bridge open and save asks", async () => {
    writeApp(
      root,
      "editor",
      validManifest({
        command: "osprey.test.editor",
        opens: { argument: "--file" },
      }),
    );
    const app = await captureRegistered(root)
      .get("osprey.test.editor")!
      .prepare(undefined);
    assert.ok(app);
    const input = path.join(root, "in.lean"),
      output = path.join(root, "out.lean");
    fs.writeFileSync(input, "theorem t : True := trivial");
    const openStub = sinon.stub(window, "showOpenDialog");
    openStub.onFirstCall().resolves([Uri.file(input)]);
    openStub.onSecondCall().resolves(undefined);
    openStub.onThirdCall().resolves([Uri.parse("untitled:bad")]);
    assert.strictEqual(
      (await app.execute(chooseAsk("lean"), new Map())).detail,
      input,
    );
    assert.strictEqual(
      (await app.execute(chooseAsk("lean"), new Map())).detail,
      "",
    );
    await assert.rejects(
      app.execute(chooseAsk("lean"), new Map()),
      /Unsupported document scheme: untitled/,
    );
    const saveStub = sinon.stub(window, "showSaveDialog");
    saveStub.onFirstCall().resolves(Uri.file(output));
    saveStub.onSecondCall().resolves(undefined);
    assert.strictEqual(
      (await app.execute(saveAsk("out.lean"), new Map([["exp", "ok"]]))).detail,
      output,
    );
    assert.strictEqual(fs.readFileSync(output, "utf8"), "ok");
    assert.strictEqual(
      (await app.execute(saveAsk("out.lean"), new Map([["exp", "ok"]]))).detail,
      "",
    );
  });
});
