// The frontend wire contract ([PACKAGE-API], osprey-packages src/manager/README.md): one
// command line on stdin because the Osprey CLI has no argv builtin; the
// answer is one canonical `{"lines":[…],"status":N}` JSON line followed by
// the process's final `status: N` line. The editor requires the JSON's
// semantic status and IGNORES the process return code.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as sinon from "sinon";
import { workspace } from "vscode";
import {
  missingPackageClientMessage,
  resolvePackageClient,
  type ExecutableLookupHost,
} from "../../client/src/executable-lookup";
import {
  clientPackageGraph,
  ModuleExplorerProvider,
} from "../../client/src/module-explorer";
import { defaultFrontend } from "../../client/src/package-commands";
import {
  parseFrontendReport,
  runFrontendCommand,
} from "../../client/src/package-frontend";
import { hostBridge } from "../../client/src/package-workspace";

const DOCK_PATH = "/usr/bin:/bin:/usr/sbin:/sbin";
const DEMO_GRAPH = {
  direct: ["@demo/core"],
  packages: [{ key: "@demo/core", version: "1.2.3", dependencies: [], findings: [], present: true }],
  findings: [],
};

function lookupHost(
  platform: NodeJS.Platform,
  present: readonly string[],
  extras: Partial<ExecutableLookupHost> = {},
): ExecutableLookupHost {
  return { platform, arch: "arm64", env: { PATH: DOCK_PATH }, existsSync: (file) => present.includes(file), ...extras };
}

function fakeClientScript(root: string): string {
  const script = path.join(root, "fake-pkg.cjs");
  const payload = JSON.stringify({ status: 0, lines: [JSON.stringify(DEMO_GRAPH)] });
  fs.writeFileSync(script, `process.stdin.resume(); console.log(${JSON.stringify(payload)});`);
  const exe = path.join(root, process.platform === "win32" ? "osprey-pkg.exe" : "osprey-pkg");
  fs.writeFileSync(exe, `#!/bin/sh\nexec "${process.execPath}" "${script}"\n`);
  fs.chmodSync(exe, 0o755);
  return exe;
}

function explorerWith(
  root: string,
  packageGraph: ConstructorParameters<typeof ModuleExplorerProvider>[0]["packageGraph"],
) {
  return new ModuleExplorerProvider({
    projectRoots: () => [root],
    sourceGraph: async () => ({ ok: { sources: [], declarations: [] } }),
    packageGraph,
    plainSources: async () => [],
    hasUnsavedEdits: () => false,
    trusted: () => true,
  });
}

suite("package frontend wire contract", () => {
  test("the JSON line is the report; the trailing process status line is not it", () => {
    const stdout = '{"lines":["added @demo/one e1.r2"],"status":0}\nstatus: 0\n';
    assert.deepStrictEqual(parseFrontendReport(stdout), { status: 0, lines: ["added @demo/one e1.r2"] });
    const failed = '{"lines":["add.exists @demo/one"],"status":1}\nstatus: 0\n';
    assert.strictEqual(parseFrontendReport(failed)?.status, 1);
  });

  test("non-JSON and wrong-shape stdout is not a report", () => {
    for (const stdout of ["", "status: 0", "not json", "[]", '{"lines":[]}', '{"status":0}', '{"lines":"x","status":0}', '{"lines":[1],"status":0}', '{"lines":[],"status":"0"}', "{ not json", '{"lines":["cut']) {
      assert.strictEqual(parseFrontendReport(stdout), undefined, stdout);
    }
    assert.deepStrictEqual(parseFrontendReport('{"lines":["added @a/b"],"status":0}\n{"lines":["cut\nstatus: 0\n'),
      { lines: ["added @a/b"], status: 0 }, "a truncated JSON line after the report is skipped, not fatal");
  });

  test("failure lines carry the CLI's stable reason codes through", () => {
    const report = parseFrontendReport('{"lines":["remove.missing @a/b"],"status":1}\nstatus: 0\n');
    assert.deepStrictEqual(report?.lines, ["remove.missing @a/b"]);
  });
});

suite("package subprocess failures", () => {
  test("a crashed frontend cannot report successful mutation", async () => {
    const spawn = { execFile: ((_exe: unknown, _args: unknown, _options: unknown, callback: Function) => {
      callback(new Error("terminated by signal"), '{"lines":["added"],"status":0}', "");
      return { stdin: { end() {} } };
    }) as any };
    await assert.rejects(runFrontendCommand("frontend", "--json add @a/b", "/tmp", spawn), /signal/);
  });

  test("a frontend that answers without a report rejects with what it printed", async () => {
    const answering = (stdout: string, stderr: string) => ({ execFile: ((_exe: unknown, _args: unknown, _options: unknown, callback: Function) => {
      callback(null, stdout, stderr);
      return { stdin: { end() {} } };
    }) as any });
    await assert.rejects(runFrontendCommand("frontend", "--json add @a/b", "/tmp", answering("usage: osprey-pkg\n", "")),
      /did not answer with a JSON report: usage: osprey-pkg$/, "stdout explains a silent stderr");
    await assert.rejects(runFrontendCommand("frontend", "--json add @a/b", "/tmp", answering("partial", "lock busy\n")),
      /did not answer with a JSON report: lock busy$/, "stderr explains the failure first");
    const report = await runFrontendCommand("frontend", "--json add @a/b", "/tmp", answering('{"lines":["added @a/b"],"status":0}\n', ""));
    assert.deepStrictEqual(report, { lines: ["added @a/b"], status: 0 });
  });
});

suite("package client lookup [EDITOR-PACKAGE-CLIENT-FOUND]", () => {
  teardown(() => sinon.restore());

  test("finds Homebrew, Linuxbrew and Scoop installs under minimal GUI PATH", () => {
    for (const [platform, found] of [
      ["darwin", "/opt/homebrew/bin/osprey-pkg"], ["darwin", "/usr/local/bin/osprey-pkg"],
      ["linux", "/home/linuxbrew/.linuxbrew/bin/osprey-pkg"], ["linux", "/usr/local/bin/osprey-pkg"],
    ] as const) assert.strictEqual(resolvePackageClient({}, lookupHost(platform, [found])).executable, found);
    assert.strictEqual(resolvePackageClient({}, lookupHost("freebsd", [])).executable, undefined);
  });

  test("Windows resolves Scoop shims and unwraps .shim targets without PATH", () => {
    const [shim, shimFile, real] = [
      "C:\\Users\\dev\\scoop\\shims\\osprey-pkg.exe",
      "C:\\Users\\dev\\scoop\\shims\\osprey-pkg.shim",
      "C:\\Users\\dev\\scoop\\apps\\osprey-pkg\\current\\osprey-pkg.exe",
    ];
    const win = lookupHost("win32", [shim, shimFile, real], {
      env: { PATH: "C:\\Windows\\System32", USERPROFILE: "C:\\Users\\dev" },
      readFile: () => `path = "${real}"\n`,
    });
    assert.strictEqual(resolvePackageClient({}, win).executable, real);
    const customScoop = resolvePackageClient({}, lookupHost("win32", [], { env: { PATH: "", SCOOP: "D:\\scoop", SCOOP_GLOBAL: "E:\\global" } }));
    assert.deepStrictEqual(customScoop.searched, ["PATH", "D:\\scoop\\shims\\osprey-pkg.exe", "E:\\global\\shims\\osprey-pkg.exe"]);
  });

  test("precedence is setting > bundled > PATH > installer folders, and missing settings never fall back", () => {
    const setting = "/custom/osprey-pkg";
    const bundled = "/ext/bin/darwin-arm64/osprey-pkg";
    const onPath = "/tools/osprey-pkg";
    const brew = "/opt/homebrew/bin/osprey-pkg";
    const host = (present: string[]) => lookupHost("darwin", present, { env: { PATH: "/empty::/tools" } });
    assert.strictEqual(resolvePackageClient({ configured: setting, extensionPath: "/ext" }, host([setting, bundled, onPath, brew])).executable, setting);
    assert.strictEqual(resolvePackageClient({ extensionPath: "/ext" }, host([bundled, onPath, brew])).executable, bundled);
    assert.strictEqual(resolvePackageClient({ extensionPath: "/ext" }, host([onPath, brew])).executable, onPath);
    assert.strictEqual(resolvePackageClient({ extensionPath: "/ext" }, host([brew])).executable, brew);
    assert.strictEqual(resolvePackageClient({ configured: "custom-pkg" }, host(["/tools/custom-pkg"])).executable, "/tools/custom-pkg");
    const missing = resolvePackageClient({ configured: "/gone/osprey-pkg", extensionPath: "/ext" }, host([bundled, onPath, brew]));
    assert.deepStrictEqual(missing, { executable: undefined, searched: ["/gone/osprey-pkg"] });
  });

  test("missing client error names every searched place in Modules view and Manage Packages", async () => {
    sinon.stub(workspace, "getConfiguration").returns({ get: () => "" } as any);
    const lookup = lookupHost("darwin", []);
    await assert.rejects(defaultFrontend("/ext", lookup).run("--json tree --graph --project .", os.tmpdir()), (error: Error) => {
      for (const expected of ["/ext/bin/darwin-arm64/osprey-pkg", "PATH", "/opt/homebrew/bin/osprey-pkg", "/usr/local/bin/osprey-pkg", "brew install nimblesite/tap/osprey-pkg", "osprey.packages.frontendPath"]) {
        assert.ok(error.message.includes(expected), `${expected} in ${error.message}`);
      }
      return true;
    });
    const host = hostBridge({ extensionPath: "/ext" }, lookup);
    assert.strictEqual(host.bundledExecutable, "");
    assert.ok(host.missingExecutableMessage?.includes("/opt/homebrew/bin/osprey-pkg"), host.missingExecutableMessage);
    assert.ok(missingPackageClientMessage("osprey-pkg").includes("brew install nimblesite/tap/osprey-pkg"));
  });

  test("under Dock PATH with osprey-pkg only in Homebrew folder, Dependencies lists the packages", async () => {
    sinon.stub(workspace, "getConfiguration").returns({ get: () => "" } as any);
    const root = fs.mkdtempSync(path.join(os.tmpdir(), "osprey-1027-brew-"));
    const brewBin = path.join(root, "opt-homebrew-bin");
    const project = path.join(root, "app");
    fs.mkdirSync(brewBin, { recursive: true });
    fs.mkdirSync(project, { recursive: true });
    fs.writeFileSync(path.join(project, "osprey.toml"), '[project]\nname = "app"\n');
    try {
      const fakeExe = fakeClientScript(brewBin);
      const lookup = { platform: process.platform, env: { PATH: DOCK_PATH }, installerDirs: [brewBin] };
      assert.strictEqual(hostBridge({ extensionPath: path.join(root, "no-bundle") }, lookup).bundledExecutable, fakeExe);
      const tree = explorerWith(project, clientPackageGraph(defaultFrontend(path.join(root, "no-bundle"), lookup)));
      const [projectNode] = await tree.getChildren();
      const [depsGroup] = await tree.getChildren(projectNode);
      assert.deepStrictEqual((await tree.getChildren(depsGroup)).map((node) => node.label), ["@demo/core"]);
    } finally { fs.rmSync(root, { recursive: true, force: true }); }
  });

  test("re-expanding Dependencies after a package client failure retries instead of keeping the error", async () => {
    let calls = 0;
    let available = false;
    const tree = explorerWith("/work/retry-deps", async () => {
      calls += 1;
      return available ? { ok: DEMO_GRAPH } : { error: "client missing" };
    });
    const [project] = await tree.getChildren();
    const [depsGroup] = await tree.getChildren(project);
    assert.strictEqual((await tree.getChildren(depsGroup))[0]?.label, "Dependencies unavailable");
    assert.strictEqual(calls, 1);
    available = true;
    assert.deepStrictEqual((await tree.getChildren(depsGroup)).map((node) => node.label), ["@demo/core"]);
    assert.strictEqual(calls, 2);
    assert.deepStrictEqual((await tree.getChildren(depsGroup)).map((node) => node.label), ["@demo/core"]);
    assert.strictEqual(calls, 2, "a succeeding answer stays cached");
  });

  test("re-expanding a project whose package query failed reloads once the client appears", async () => {
    let calls = 0;
    let available = false;
    const tree = explorerWith("/work/retry-project", async () => {
      calls += 1;
      return available ? { ok: DEMO_GRAPH } : { error: "client missing" };
    });
    const [project] = await tree.getChildren();
    const [failedGroup] = await tree.getChildren(project);
    assert.strictEqual((await tree.getChildren(failedGroup))[0]?.label, "Dependencies unavailable");
    available = true;
    const [recoveredGroup] = await tree.getChildren(project);
    assert.deepStrictEqual((await tree.getChildren(recoveredGroup)).map((node) => node.label), ["@demo/core"]);
    assert.strictEqual(calls, 2);
  });
});
