import * as assert from "node:assert/strict";
import { createHash } from "node:crypto";
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { spawnSync } from "node:child_process";
import { createAssetResolver } from "../../client/src/osprey-ui/local-files";

suite("native approved local assets", () => {
  let temporary: string;
  let root: string;
  setup(() => {
    temporary = fs.mkdtempSync(path.join(os.tmpdir(), "osprey-assets-"));
    root = path.join(temporary, "lessons");
    fs.mkdirSync(path.join(root, "media"), { recursive: true });
    fs.writeFileSync(path.join(root, "media", "proof.vtt"), "WEBVTT\n");
    fs.writeFileSync(path.join(temporary, "private.txt"), "private");
    fs.mkdirSync(path.join(root, "..drafts"), { recursive: true });
    fs.writeFileSync(path.join(root, "..notes.txt"), "notes");
    fs.writeFileSync(path.join(root, "..drafts", "file.vtt"), "WEBVTT\n");
    fs.symlinkSync(
      path.join(temporary, "private.txt"),
      path.join(root, "escape.vtt"),
    );
  });
  teardown(() => fs.rmSync(temporary, { recursive: true, force: true }));

  test("only existing files below the approved real root reach the URI mapper", () => {
    const mapped: string[] = [];
    const resolve = createAssetResolver(root, (file) => {
      mapped.push(file);
      return `approved:${file}`;
    });
    const expected = fs.realpathSync(path.join(root, "media", "proof.vtt"));
    assert.equal(resolve("media/proof.vtt"), `approved:${expected}`);
    assert.deepEqual(mapped, [expected]);
    assert.throws(() => resolve("media"), /file/i);
    assert.throws(() => resolve("missing.vtt"), /ENOENT/);
  });

  test("ordinary names beginning with two dots are inside the approved root", () => {
    const mapped: string[] = [];
    const resolve = createAssetResolver(root, (file) => {
      mapped.push(file);
      return `approved:${file}`;
    });
    const notes = fs.realpathSync(path.join(root, "..notes.txt"));
    const draft = fs.realpathSync(path.join(root, "..drafts", "file.vtt"));
    assert.equal(resolve("..notes.txt"), `approved:${notes}`);
    assert.equal(resolve("..drafts/file.vtt"), `approved:${draft}`);
    assert.deepEqual(mapped, [notes, draft]);
  });

  test("absolute paths traversal URL syntax and escaping symlinks are refused", () => {
    const resolve = createAssetResolver(root, () => {
      assert.fail("unapproved file reached mapper");
    });
    for (const source of [
      "",
      "/private.txt",
      "../private.txt",
      "media/../../private.txt",
      "media/./proof.vtt",
      "media//proof.vtt",
      "C:\\private.txt",
      "https://a.test/a",
      "media/proof.vtt?x=1",
      "media/proof.vtt#x",
      "media/proof.vtt\0",
      "escape.vtt",
    ]) {
      assert.throws(() => resolve(source), /asset|outside/i, source);
    }
  });
});

suite("extension bundle completeness", () => {
  let root: string;
  let bundle: string;
  const extension = path.resolve(__dirname, "../../..");
  const verify = (...args: string[]) =>
    spawnSync(
      process.execPath,
      [path.join(root, "scripts/verify-package-client.mjs"), ...args],
      { encoding: "utf8", env: { ...process.env, ELECTRON_RUN_AS_NODE: "1" } },
    );
  const registryCheck = (problem: string): void => {
    const result = verify("--packages"),
      required = process.platform !== "win32";
    assert.strictEqual(result.status, required ? 1 : 0, result.stderr);
    if (required) assert.ok(result.stderr.includes(problem), result.stderr);
  };
  setup(() => {
    root = fs.mkdtempSync(path.join(os.tmpdir(), "osprey-bundle-"));
    bundle = path.join(root, "bin", `${process.platform}-${process.arch}`);
    fs.mkdirSync(bundle, { recursive: true });
    fs.mkdirSync(path.join(root, "scripts"), { recursive: true });
    fs.cpSync(
      path.join(extension, "scripts/verify-package-client.mjs"),
      path.join(root, "scripts/verify-package-client.mjs"),
    );
    fs.cpSync(
      path.join(extension, "out/client/src/osprey-ui"),
      path.join(root, "out/client/src/osprey-ui"),
      { recursive: true },
    );
    fs.writeFileSync(
      path.join(
        bundle,
        process.platform === "win32" ? "osprey-pkg.exe" : "osprey-pkg",
      ),
      "fixture",
    );
    fs.writeFileSync(
      path.join(
        bundle,
        process.platform === "win32"
          ? "osprey-registry.exe"
          : "osprey-registry",
      ),
      "fixture",
    );
    fs.copyFileSync(
      path.join(
        extension,
        "bin",
        `${process.platform}-${process.arch}`,
        "package-workspace.wasm",
      ),
      path.join(bundle, "package-workspace.wasm"),
    );
  });
  const linked = ["client", "test", "node_modules"];
  // Unlink the junctions first: VS Code's Node (24.x) recursive rm on Windows
  // descends through a junction and deleted the extension's own sources.
  teardown(() => {
    for (const name of linked)
      if (
        fs
          .lstatSync(path.join(root, name), { throwIfNoEntry: false })
          ?.isSymbolicLink()
      )
        fs.unlinkSync(path.join(root, name));
    fs.rmSync(root, { recursive: true, force: true });
  });

  test("prepublish compiles WASI modules before verifying a clean output directory", function () {
    this.timeout(60_000);
    const { scripts } = JSON.parse(
      fs.readFileSync(path.join(extension, "package.json"), "utf8"),
    );
    for (const name of linked)
      fs.symlinkSync(
        path.join(extension, name),
        path.join(root, name),
        "junction",
      );
    fs.copyFileSync(
      path.join(extension, "tsconfig.json"),
      path.join(root, "tsconfig.json"),
    );
    fs.copyFileSync(
      path.join(extension, "tsconfig.webview.json"),
      path.join(root, "tsconfig.webview.json"),
    );
    fs.writeFileSync(
      path.join(root, "package.json"),
      JSON.stringify({
        scripts: {
          "vscode:prepublish": scripts["vscode:prepublish"],
          "sync-icon": "node --eval 0",
          compile: scripts.compile,
        },
      }),
    );
    fs.rmSync(path.join(root, "out"), { recursive: true });
    assert.ok(
      !fs.existsSync(path.join(root, "out")),
      "regression must start without compiled output",
    );
    const result = spawnSync(
      process.platform === "win32" ? "npm.cmd" : "npm",
      ["run", "vscode:prepublish"],
      {
        cwd: root,
        encoding: "utf8",
        shell: process.platform === "win32",
        env: { ...process.env, ELECTRON_RUN_AS_NODE: "1" },
      },
    );
    assert.equal(result.status, 0, result.stdout + result.stderr);
    for (const name of ["wasi", "wasi-runner", "wasi-worker"])
      assert.ok(
        fs.statSync(path.join(root, "out/client/src/osprey-ui", `${name}.js`))
          .size > 0,
      );
  });

  test("the shipped bundle needs no package manager or workbench; its CI test fixtures need all of the package manager", () => {
    // [REPO-SPLIT] The package manager is Nimblesite/osprey-packages' to ship, the workbench Nimblesite/osprey-native's.
    const exe = process.platform === "win32" ? ".exe" : "";
    const parts = [
      `osprey-pkg${exe}`,
      `osprey-registry${exe}`,
      "package-workspace.wasm",
    ].map((name) => path.join(bundle, name));
    const saved = parts.map((file) => fs.readFileSync(file));
    assert.equal(
      verify("--packages").status,
      0,
      "the staged fixtures are complete",
    );
    for (const file of parts) fs.rmSync(file);
    assert.equal(
      verify().status,
      0,
      "a bundle without the package manager or workbench ships",
    );
    const missing = verify("--packages");
    assert.notEqual(
      missing.status,
      0,
      "the CI test fixtures require the package client",
    );
    assert.ok(
      missing.stderr.includes("Missing package client"),
      missing.stderr,
    );
    parts.forEach((file, index) => fs.writeFileSync(file, saved[index]));
    assert.equal(
      verify("--packages").status,
      0,
      "restaging the fixtures restores them",
    );
  });

  test("packaging requires the local-registry server and refuses bundled packages", () => {
    const server = path.join(
      bundle,
      process.platform === "win32" ? "osprey-registry.exe" : "osprey-registry",
    );
    assert.equal(
      verify("--packages").status,
      0,
      "a server without packages is a complete bundle",
    );
    fs.rmSync(server);
    registryCheck("Missing bundled local registry server");
    fs.writeFileSync(server, "fixture");
    const packages = path.join(bundle, "registry", "@osprey");
    fs.mkdirSync(packages, { recursive: true });
    registryCheck("The VSIX bundles no packages");
    fs.rmSync(path.join(bundle, "registry"), { recursive: true });
    assert.equal(
      verify("--packages").status,
      0,
      "removing the packages restores the bundle",
    );
  });

  test("a bundled application must be the exact release it lists, built for this ABI, declared and complete", () => {
    // [EDITOR-VSIX-WORKBENCH] The fixture stands in for a deployed Osprey Native release: any native module, one asset, its manifests.
    const app = path.join(bundle, "apps", "sample"),
      command = "osprey.sample.open";
    const abi = "ab".repeat(32);
    fs.mkdirSync(path.join(root, "client/src/osprey-ui/generated"), {
      recursive: true,
    });
    fs.writeFileSync(
      path.join(root, "client/src/osprey-ui/generated/native-abi.ts"),
      `export const SHARED_FINGERPRINT = "${abi}";\n`,
    );
    const declare = (commands: string[], when?: string) =>
      fs.writeFileSync(
        path.join(root, "package.json"),
        JSON.stringify({
          contributes: {
            commands: commands.map((name) => ({ command: name })),
            ...(when
              ? {
                  menus: {
                    "explorer/context": [{ command: commands[0], when }],
                  },
                }
              : {}),
          },
        }),
      );
    const host = {
      key: "sample",
      command,
      artifact: "sample.wasm",
      assets: "sample",
      stylesheet: "sample.css",
    };
    const lay = (
      release: Record<string, unknown> = {},
      manifest: Record<string, unknown> = host,
    ): void => {
      fs.rmSync(app, { recursive: true, force: true });
      fs.mkdirSync(path.join(app, "sample"), { recursive: true });
      fs.copyFileSync(
        path.join(bundle, "package-workspace.wasm"),
        path.join(app, "sample.wasm"),
      );
      fs.writeFileSync(path.join(app, "sample", "sample.css"), "body{}");
      fs.writeFileSync(
        path.join(app, "vscode-host.json"),
        JSON.stringify(manifest),
      );
      const files = Object.fromEntries(
        ["sample.wasm", "sample/sample.css", "vscode-host.json"].map((name) => [
          name,
          createHash("sha256")
            .update(fs.readFileSync(path.join(app, name)))
            .digest("hex"),
        ]),
      );
      fs.writeFileSync(
        path.join(app, "bundle.json"),
        JSON.stringify({ abi, files, ...release }),
      );
    };
    const refused = (problem: string, ...args: string[]): void => {
      const result = verify(...args);
      assert.notEqual(result.status, 0, `packaging accepted: ${problem}`);
      assert.ok(result.stderr.includes(problem), result.stderr);
    };
    declare([command]);
    assert.equal(
      verify().status,
      0,
      "a bundle with no application ships when none is required",
    );
    refused(
      "Missing bundled application for osprey.sample.open",
      "--apps",
      command,
    );
    lay();
    for (const args of [
      [],
      ["--apps", command],
      ["--packages", "--apps", command],
    ])
      assert.equal(
        verify(...args).status,
        0,
        `a complete bundle ships with ${args.join(" ")}`,
      );
    refused(
      "Missing bundled application for osprey.other.open",
      "--apps",
      command,
      "osprey.other.open",
    );
    declare([]);
    refused(
      "Bundled application command osprey.sample.open is not declared in package.json",
    );
    declare([command]);
    lay(
      {},
      {
        ...host,
        opens: {
          argument: "--open",
          files: [{ pattern: "*.lean", priority: "option" }],
        },
      },
    );
    refused("explorer/context does not offer osprey.sample.open for *.lean");
    declare([command], "resourceFilename =~ /\\.(lean)$/");
    assert.equal(
      verify("--apps", command).status,
      0,
      "matching explorer/context passes",
    );
    declare([command]);
    lay({ abi: "cd".repeat(32) });
    refused(`was built for native ABI ${"cd".repeat(32)}`);
    lay({ files: undefined });
    refused("bundle.json lists no files");
    for (const [name, content, problem] of [
      [
        "sample/sample.css",
        "body{color:red}",
        "is not the one its release lists",
      ],
      ["sample/extra.css", "x", "is not the one its release lists"],
      ["sample/sample.css", "", "Empty bundled application file"],
      [
        "sample/sample.css",
        "version https://git-lfs.github.com/spec/v1\noid sha256:0\n",
        "Git LFS pointer",
      ],
      ["sample.wasm", "not wasm", "is not the one its release lists"],
    ] as const) {
      lay();
      fs.writeFileSync(path.join(app, name), content);
      refused(problem);
    }
    for (const [name, problem] of [
      [
        "sample/sample.css",
        "Missing bundled application file sample/sample.css",
      ],
      ["sample.wasm", "Missing bundled application file sample.wasm"],
      ["vscode-host.json", "Missing or malformed vscode-host.json"],
      ["bundle.json", "Missing or malformed bundle.json"],
    ]) {
      lay();
      fs.rmSync(path.join(app, name));
      refused(problem);
    }
    for (const [manifest, problem] of [
      [{ artifact: "absent.wasm" }, "Missing bundled application artifact"],
      [{ artifact: "vscode-host.json" }, "Invalid bundled application WASM"],
      [
        { stylesheet: "absent.css" },
        "Missing bundled application asset absent.css",
      ],
    ] as const) {
      lay({}, { ...host, ...manifest });
      refused(problem);
    }
    lay();
    assert.equal(
      verify("--apps", command).status,
      0,
      "relaying the release restores the bundle",
    );
  });

  test("packaging rejects a missing WASI worker runtime module", () => {
    assert.equal(verify().status, 0, "complete bundle must pass");
    for (const name of ["wasi", "wasi-runner", "wasi-worker"]) {
      const file = path.join(root, "out/client/src/osprey-ui", `${name}.js`),
        original = fs.readFileSync(file);
      try {
        fs.rmSync(file);
        const result = verify();
        assert.notEqual(result.status, 0, `packaging accepted missing ${name}`);
        assert.ok(result.stderr.includes(`${name}.js`), result.stderr);
        fs.writeFileSync(file, "");
        const empty = verify();
        assert.notEqual(empty.status, 0, `packaging accepted empty ${name}`);
        assert.ok(empty.stderr.includes(`${name}.js`), empty.stderr);
      } finally {
        fs.writeFileSync(file, original);
      }
    }
  });

  test("packaging rejects a package workspace that is missing, not WASM or has no WASI application entry", () => {
    const workspace = path.join(bundle, "package-workspace.wasm");
    for (const [content, problem] of [
      [undefined, "Missing bundled package workspace"],
      [Buffer.from("not wasm"), "Invalid package workspace WASM"],
      [Buffer.from([0, 97, 115, 109, 1, 0, 0, 0]), "native boundary export"],
    ] as const) {
      if (content === undefined) fs.rmSync(workspace);
      else fs.writeFileSync(workspace, content);
      const result = verify("--packages");
      assert.notEqual(result.status, 0, `packaging accepted: ${problem}`);
      assert.ok(result.stderr.includes(problem), result.stderr);
    }
  });
});
