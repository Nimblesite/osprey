// Local package registry controller ([PACKAGE-LOCAL-REGISTRY]): starting,
// stopping and the "start it?" prompt are driven through injected fakes, and
// the health probe runs against a real loopback HTTP server.

import * as assert from "assert";
import { execFileSync } from "child_process";
import * as fs from "fs";
import * as http from "http";
import * as os from "os";
import * as path from "path";
import {
  commands,
  ConfigurationTarget,
  extensions,
  StatusBarItem,
  workspace,
} from "vscode";
import { shipwrightPlatform } from "../../client/src/client-config";
import { freePort, withRegistrySetting } from "./real-registry-kit";
import { present } from "./osprey-test-env";
import {
  failureOf,
  healthCheck,
  LocalRegistry,
  LocalRegistryDeps,
  localRegistryScope,
  loopbackOrigin,
  OFFERED_CONTEXT,
  OFFICIAL_REGISTRY,
  RegistryState,
  serverConfig,
  ServerProcess,
  showRegistryStatus,
  spawnServer,
  registryFor,
  START_ACTION,
  START_COMMAND,
  STOP_COMMAND,
} from "../../client/src/local-registry";

interface FakeServer extends ServerProcess {
  emit(text: string): void;
  exit(code: number | null): void;
  killed: boolean;
}

function fakeServer(): FakeServer {
  const output: ((text: string) => void)[] = [];
  const exits: ((code: number | null) => void)[] = [];
  const server: FakeServer = {
    killed: false,
    onOutput: (listener) => {
      output.push(listener);
    },
    onExit: (listener) => {
      exits.push(listener);
    },
    kill: () => {
      server.killed = true;
    },
    emit: (text) => output.forEach((listener) => listener(text)),
    exit: (code) => exits.forEach((listener) => listener(code)),
  };
  return server;
}

interface Recorded {
  deps: LocalRegistryDeps;
  configs: string[];
  starts: { executable: string; cwd: string }[];
  errors: string[];
  infos: string[];
  asked: string[];
  states: RegistryState[];
  logs: string[];
  server: FakeServer;
}

/** Fake deps: `health` answers each probe in turn and then repeats its last answer. */
function recorded(
  options: {
    registry?: string;
    health?: boolean[];
    missing?: string[];
    answer?: string;
    onStart?: (server: FakeServer) => void;
  } = {},
): Recorded {
  const health = [...(options.health ?? [false])];
  const server = fakeServer();
  const record: Recorded = {
    configs: [],
    starts: [],
    errors: [],
    infos: [],
    asked: [],
    states: [],
    logs: [],
    server,
  } as unknown as Recorded;
  record.deps = {
    registry: () => options.registry ?? "http://127.0.0.1:8787",
    layout: () => ({
      executable: "/ext/bin/osprey-registry",
      root: "/ext/bin/registry",
    }),
    exists: (file) => !(options.missing ?? []).includes(file),
    writeConfig: (text) => {
      record.configs.push(text);
      return "/storage/local-registry";
    },
    start: (executable, cwd) => {
      record.starts.push({ executable, cwd });
      options.onStart?.(server);
      return server;
    },
    healthy: async () =>
      (health.length > 1 ? health.shift() : health[0]) ?? false,
    log: (line) => {
      record.logs.push(line);
    },
    ask: async (message) => {
      record.asked.push(message);
      return options.answer;
    },
    error: (message) => {
      record.errors.push(message);
    },
    info: (message) => {
      record.infos.push(message);
    },
    pause: () => new Promise((resolve) => setImmediate(resolve)),
    changed: (state) => {
      record.states.push(state);
    },
  };
  return record;
}

suite("local package registry", () => {
  test("only loopback HTTP origins have a local server, with their address and port", () => {
    assert.deepStrictEqual(loopbackOrigin("http://127.0.0.1:8787"), {
      origin: "http://127.0.0.1:8787",
      address: "127.0.0.1",
      port: 8787,
    });
    assert.deepStrictEqual(loopbackOrigin("http://localhost:9000/"), {
      origin: "http://localhost:9000",
      address: "127.0.0.1",
      port: 9000,
    });
    assert.deepStrictEqual(loopbackOrigin("http://[::1]"), {
      origin: "http://[::1]",
      address: "::1",
      port: 80,
    });
    for (const remote of [
      "https://packages.example",
      "http://packages.example:8787",
      "https://127.0.0.1:8787",
      "not a url",
    ]) {
      assert.strictEqual(loopbackOrigin(remote), undefined, remote);
    }
  });

  test("the server configuration names the root, address and port it is told", () => {
    assert.deepStrictEqual(
      JSON.parse(serverConfig("/ext/bin/registry", "127.0.0.1", 8787)),
      { root: "/ext/bin/registry", address: "127.0.0.1", port: 8787 },
    );
  });

  test("a failed start reports the server's own error lines", () => {
    assert.strictEqual(
      failureOf(
        "serving @osprey/re\nerror: cannot listen on 127.0.0.1:8787 (-1)\nstatus: 1\n",
      ),
      "error: cannot listen on 127.0.0.1:8787 (-1)",
    );
    assert.strictEqual(
      failureOf("status: 1\n"),
      "the server exited before it answered",
    );
  });

  test("start writes the configuration, runs the bundled server and waits for health", async () => {
    const r = recorded({ health: [false, false, false, true] });
    assert.strictEqual(
      await new LocalRegistry(r.deps, 10_000, 1).start(),
      true,
    );
    assert.deepStrictEqual(
      JSON.parse(present(r.configs[0], "the written server configuration")),
      { root: "/ext/bin/registry", address: "127.0.0.1", port: 8787 },
    );
    assert.deepStrictEqual(r.starts, [
      {
        executable: "/ext/bin/osprey-registry",
        cwd: "/storage/local-registry",
      },
    ]);
    assert.deepStrictEqual(r.states, ["starting", "running"]);
    assert.deepStrictEqual(r.infos, [
      "Local package registry running at http://127.0.0.1:8787.",
    ]);
  });

  test("start does nothing but report when a registry already answers", async () => {
    const r = recorded({ health: [true] });
    const registry = new LocalRegistry(r.deps);
    assert.strictEqual(await registry.start(), true);
    assert.strictEqual(r.starts.length, 0);
    assert.strictEqual(registry.current, "external");
  });

  test("concurrent starts share one server", async () => {
    const r = recorded({ health: [false, false, true] });
    const registry = new LocalRegistry(r.deps, 10_000, 1);
    assert.deepStrictEqual(
      await Promise.all([registry.start(), registry.start()]),
      [true, true],
    );
    assert.strictEqual(r.starts.length, 1);
  });

  test("a missing server or snapshot is named and nothing is started", async () => {
    for (const missing of ["/ext/bin/osprey-registry", "/ext/bin/registry"]) {
      const r = recorded({ missing: [missing] });
      assert.strictEqual(await new LocalRegistry(r.deps).start(), false);
      assert.strictEqual(r.starts.length, 0);
      const error = present(r.errors[0], "the reported error");
      assert.ok(error.includes(missing), error);
    }
  });

  test("starting a local server on a remote registry informs, never blames (#527)", async () => {
    for (const registry of [OFFICIAL_REGISTRY, "https://packages.example"]) {
      const r = recorded({ registry });
      const local = new LocalRegistry(r.deps);
      assert.strictEqual(await local.start(), false);
      assert.deepStrictEqual(r.errors, [], "the user did nothing wrong");
      assert.deepStrictEqual(r.infos, [
        `Osprey packages come from ${registry}, so no local registry is needed. To use a local one, set osprey.packages.registry to http://127.0.0.1:8787.`,
      ]);
      assert.deepStrictEqual(
        [r.starts, r.states, r.asked, r.configs],
        [[], [], [], []],
        "nothing starts, changes or asks",
      );
      assert.strictEqual(local.current, "stopped");
    }
  });

  // [EDITOR-PACKAGE-REGISTRY-DEFAULT] The status item against the real setting (#527).
  test("the status item and start actions exist only while a loopback registry is configured", async () => {
    const status = (
      state: RegistryState,
    ): {
      visible: boolean;
      offered: boolean;
      text: string;
      command: unknown;
    } => {
      const seen = { visible: false, offered: false };
      const item = {
        show: () => {
          seen.visible = true;
        },
        hide: () => {
          seen.visible = false;
        },
      } as StatusBarItem;
      showRegistryStatus(item, state, (offered) => {
        seen.offered = offered;
      });
      return { ...seen, text: item.text, command: item.command };
    };
    const everyState: RegistryState[] = [
      "stopped",
      "starting",
      "running",
      "external",
    ];
    for (const remote of [
      "",
      OFFICIAL_REGISTRY,
      "https://packages.example",
      "ftp://not-a-registry",
    ]) {
      await withRegistrySetting(
        remote,
        async () => {
          assert.strictEqual(localRegistryScope(), undefined, remote);
          assert.deepStrictEqual(
            everyState.map((state) => status(state).offered),
            [false, false, false, false],
            `${remote}: no start action`,
          );
          assert.deepStrictEqual(
            everyState.map((state) => status(state).visible),
            [false, true, true, false],
            `${remote}: only a server this window started stays, so it can be stopped`,
          );
          assert.deepStrictEqual(
            ["starting", "running"].map(
              (state) => status(state as RegistryState).command,
            ),
            [STOP_COMMAND, STOP_COMMAND],
          );
        },
        ConfigurationTarget.Global,
      );
    }
    for (const origin of [
      "http://127.0.0.1:8787",
      "http://localhost:9911",
      "http://[::1]:8788",
    ]) {
      await withRegistrySetting(
        origin,
        async () => {
          assert.deepStrictEqual(
            localRegistryScope(),
            { resource: undefined },
            origin,
          );
          for (const state of everyState) {
            assert.deepStrictEqual(
              [status(state).visible, status(state).offered],
              [true, true],
              `${origin}: ${state}`,
            );
          }
          assert.deepStrictEqual(
            [status("stopped").text, status("stopped").command],
            ["$(package) Registry: off", START_COMMAND],
          );
          assert.deepStrictEqual(
            [status("running").text, status("running").command],
            ["$(package) Registry: on", STOP_COMMAND],
          );
        },
        ConfigurationTarget.Global,
      );
    }
  });

  test("a registry setting with no local origin leaves no unhandled rejection behind", async () => {
    const unhandled: string[] = [];
    const record = (reason: unknown): void => {
      unhandled.push(String(reason));
    };
    process.on("unhandledRejection", record);
    try {
      for (const registry of [
        "ftp://not-a-registry",
        "http://packages.example",
        "not a url",
        OFFICIAL_REGISTRY,
        "",
      ]) {
        await withRegistrySetting(
          registry,
          async () => {
            assert.strictEqual(localRegistryScope(), undefined, registry);
            await new Promise((resolve) => setTimeout(resolve, 50)); // The setting's listeners run before this.
            assert.deepStrictEqual(unhandled, [], registry);
          },
          ConfigurationTarget.Global,
        );
      }
    } finally {
      process.off("unhandledRejection", record);
    }
  });

  test("the osprey.toml start action is hidden until a local registry is offered", () => {
    const manifest = extensions.getExtension("nimblesite.osprey")
      ?.packageJSON as {
      contributes: {
        menus: Record<string, { command: string; when?: string }[]>;
      };
    };
    const actions = Object.values(manifest.contributes.menus)
      .flat()
      .filter((entry) => entry.command === START_COMMAND);
    assert.ok(actions.length > 0, "the action is contributed");
    for (const action of actions)
      assert.ok(action.when?.includes(`&& ${OFFERED_CONTEXT}`), action.when);
  });

  test("a server that exits before answering is reported with its error", async () => {
    // A child process reports output and exit on a later tick, after its listeners attach.
    const r = recorded({
      health: [false],
      onStart: (server) =>
        setImmediate(() => {
          server.emit("error: cannot listen on 127.0.0.1:8787 (-1)\n");
          server.exit(1);
        }),
    });
    const registry = new LocalRegistry(r.deps, 10_000, 1);
    assert.strictEqual(await registry.start(), false);
    assert.deepStrictEqual(r.errors, [
      "The local package registry did not start: error: cannot listen on 127.0.0.1:8787 (-1).",
    ]);
    assert.strictEqual(registry.current, "stopped");
    assert.ok(
      r.logs.includes("error: cannot listen on 127.0.0.1:8787 (-1)"),
      r.logs.join("|"),
    );
  });

  test("a server that never answers is killed after the timeout", async () => {
    const r = recorded({ health: [false] });
    assert.strictEqual(await new LocalRegistry(r.deps, 5, 1).start(), false);
    assert.strictEqual(r.server.killed, true);
    const error = present(r.errors[0], "the reported error");
    assert.ok(
      error.includes("did not answer http://127.0.0.1:8787/v1/health"),
      error,
    );
  });

  test("stop kills only the server this window started", async () => {
    const r = recorded({ health: [false, true] });
    const registry = new LocalRegistry(r.deps, 10_000, 1);
    assert.strictEqual(registry.stop(), false);
    await registry.start();
    assert.strictEqual(registry.stop(), true);
    assert.strictEqual(r.server.killed, true);
    assert.strictEqual(registry.current, "stopped");
    assert.strictEqual(registry.stop(), false);
  });

  test("the package manager asks to start a silent local registry and starts it on yes", async () => {
    const r = recorded({ health: [false, false, true], answer: START_ACTION });
    assert.strictEqual(
      await new LocalRegistry(r.deps, 10_000, 1).ensureRunning(),
      true,
    );
    assert.deepStrictEqual(r.asked, [
      "The Osprey package registry at http://127.0.0.1:8787 is not running. Start the local registry?",
    ]);
    assert.strictEqual(r.starts.length, 1);
  });

  test("declining the prompt opens nothing and starts nothing", async () => {
    const r = recorded({ health: [false] });
    assert.strictEqual(await new LocalRegistry(r.deps).ensureRunning(), false);
    assert.strictEqual(r.asked.length, 1);
    assert.strictEqual(r.starts.length, 0);
  });

  test("the start prompt appears only for a loopback origin the user configured, never for the default", async () => {
    // [EDITOR-PACKAGE-REGISTRY-DEFAULT] The resolver is the real one, reading the real setting.
    const probed: string[] = [];
    const resolved = (r: Recorded): Recorded => {
      r.deps = {
        ...r.deps,
        registry: registryFor,
        healthy: async (origin) => {
          probed.push(origin);
          return false;
        },
      };
      return r;
    };
    await withRegistrySetting(
      "",
      async () => {
        const r = resolved(recorded({ answer: START_ACTION }));
        assert.strictEqual(
          await new LocalRegistry(r.deps).ensureRunning(),
          true,
          "the official registry is usable as is",
        );
        assert.deepStrictEqual(
          [r.asked, r.starts, probed],
          [[], [], []],
          "the default never prompts, starts or probes",
        );
      },
      ConfigurationTarget.Global,
    );
    for (const origin of [
      "http://127.0.0.1:8787",
      "http://localhost:9911",
      "http://[::1]:8788",
    ]) {
      await withRegistrySetting(
        origin,
        async () => {
          const r = resolved(recorded());
          assert.strictEqual(
            await new LocalRegistry(r.deps).ensureRunning(),
            false,
            `${origin}: declined`,
          );
          assert.strictEqual(r.asked.length, 1, `${origin} asks once`);
          assert.ok(
            r.asked[0]?.includes("is not running. Start the local registry?"),
            r.asked[0],
          );
          assert.strictEqual(r.starts.length, 0);
        },
        ConfigurationTarget.Global,
      );
    }
    assert.deepStrictEqual(probed, [
      "http://127.0.0.1:8787",
      "http://localhost:9911",
      "http://[::1]:8788",
    ]);
  });

  test("a running or remote registry is used without asking", async () => {
    for (const r of [
      recorded({ health: [true] }),
      recorded({ registry: "https://packages.example" }),
    ]) {
      assert.strictEqual(await new LocalRegistry(r.deps).ensureRunning(), true);
      assert.strictEqual(r.asked.length, 0);
    }
  });

  test("refresh reflects whether something answers", async () => {
    const r = recorded({ health: [true, false] });
    const registry = new LocalRegistry(r.deps);
    assert.strictEqual(await registry.refresh(), "external");
    assert.strictEqual(await registry.refresh(), "stopped");

    const remote = recorded({
      registry: "https://packages.example",
      health: [true],
    });
    assert.strictEqual(
      await new LocalRegistry(remote.deps).refresh(),
      "stopped",
      "a remote registry has no local state to probe",
    );
    assert.deepStrictEqual(remote.states, [], "and announces none");

    // health answers: launch probe, two waits, then the refreshes below.
    const own = recorded({ health: [false, false, true, true, false, true] });
    const started = new LocalRegistry(own.deps, 10_000, 1);
    const before = started.current;
    const starting = started.start();
    assert.strictEqual(
      await started.refresh(),
      before,
      "a refresh during start reports the current state without probing",
    );
    assert.strictEqual(await starting, true);
    assert.strictEqual(
      await started.refresh(),
      "running",
      "the server this window started answers",
    );
    assert.strictEqual(
      await started.refresh(),
      "starting",
      "this window's silent server is still coming up",
    );
    assert.strictEqual(
      await started.start(),
      true,
      "a second start finds this window's server answering",
    );
    assert.strictEqual(started.current, "running");
    assert.strictEqual(own.starts.length, 1, "and starts nothing more");
  });

  test("the health probe accepts only 200 from /v1/health", async () => {
    const paths: string[] = [];
    const server = http.createServer((request, response) => {
      paths.push(request.url ?? "");
      response.statusCode = request.url === "/v1/health" ? 200 : 404;
      response.end("{}");
    });
    await new Promise<void>((resolve) =>
      server.listen(0, "127.0.0.1", resolve),
    );
    const origin = `http://127.0.0.1:${(server.address() as { port: number }).port}`;
    try {
      assert.strictEqual(await healthCheck(origin), true);
      assert.deepStrictEqual(paths, ["/v1/health"]);
    } finally {
      server.closeAllConnections();
      await new Promise<void>((resolve) => server.close(() => resolve()));
    }
    assert.strictEqual(await healthCheck(origin, 500), false);
  });
});

// The bundled server over the repository's own packages, published into a fresh folder
// registry by the bundled `osprey-pkg` on a free port. The VSIX bundles no packages.
suite("local package registry server", () => {
  const bundle = path.resolve(
    __dirname,
    "..",
    "..",
    "..",
    "bin",
    shipwrightPlatform(),
  );
  const executable = path.join(
    bundle,
    process.platform === "win32" ? "osprey-registry.exe" : "osprey-registry",
  );

  test("the bundled server serves the repository's published packages, @osprey/native included, and stops", async function () {
    this.timeout(120_000);
    const port = await freePort();
    const storage = fs.mkdtempSync(
      path.join(os.tmpdir(), "osprey local registry "),
    );
    // The client reads one whitespace-separated command line, so the tree's path has no spaces.
    const root = fs.mkdtempSync(
      path.join(os.tmpdir(), "osprey-local-registry-"),
    );
    const keys = [
      "@osprey/graphics",
      "@osprey/json",
      "@osprey/native",
      "@osprey/re",
      "@osprey/torch",
    ];
    for (const key of keys) {
      const project = path.resolve(
        __dirname,
        "../../../../../osprey/packages",
        present(key.split("/")[1], `the folder of ${key}`),
      );
      const report = execFileSync(
        path.join(
          bundle,
          process.platform === "win32" ? "osprey-pkg.exe" : "osprey-pkg",
        ),
        [],
        {
          input: `publish --folder ${root} --project ${project}\n`,
          encoding: "utf8",
          timeout: 60_000,
        },
      );
      assert.ok(
        report.split(/\r?\n/).includes("status: 0"),
        `osprey-pkg publishes ${key}: ${report}`,
      );
    }
    const r = recorded();
    const deps: LocalRegistryDeps = {
      ...r.deps,
      registry: () => `http://127.0.0.1:${port}`,
      layout: () => ({ executable, root }),
      exists: (file) => fs.existsSync(file),
      writeConfig: (text) => {
        fs.writeFileSync(path.join(storage, "registry-server.json"), text);
        return storage;
      },
      start: spawnServer,
      healthy: (origin) => healthCheck(origin),
      pause: (ms) => new Promise((resolve) => setTimeout(resolve, ms)),
    };
    const registry = new LocalRegistry(deps);
    try {
      assert.strictEqual(await registry.start(), true, r.errors.join("|"));
      const response = await fetch(`http://127.0.0.1:${port}/v1/packages`, {
        signal: AbortSignal.timeout(15_000),
      });
      assert.strictEqual(response.status, 200);
      const listing = (await response.json()) as {
        packages: { key: string }[];
      };
      assert.deepStrictEqual(
        listing.packages.map((entry) => entry.key).sort(),
        keys,
      );
    } finally {
      registry.stop();
      fs.rmSync(storage, { recursive: true, force: true });
      fs.rmSync(root, { recursive: true, force: true });
    }
    await assertStopped(`http://127.0.0.1:${port}`);
  });

  // The extension's own wiring: its bundled layout, the configuration in its global storage,
  // the output channel and the notifications, through the commands a person runs.
  test("the start and stop commands run the bundled server for the configured origin", async function () {
    this.timeout(120_000);
    await extensions.getExtension("nimblesite.osprey")?.activate();
    const origin = `http://127.0.0.1:${await freePort()}`;
    await withRegistrySetting(
      origin,
      async () => {
        try {
          assert.strictEqual(
            await commands.executeCommand(START_COMMAND),
            true,
          );
          assert.strictEqual(await healthCheck(origin), true);
          await commands.executeCommand(STOP_COMMAND);
          await assertStopped(origin);
          await withRegistrySetting(
            "https://packages.example",
            async () => {
              assert.strictEqual(
                await commands.executeCommand(START_COMMAND),
                false,
              );
            },
            ConfigurationTarget.Global,
          );
        } finally {
          await commands.executeCommand(STOP_COMMAND);
        }
      },
      ConfigurationTarget.Global,
    );
  });

  // The same wiring with a configured serverPath standing in for the bundled server, so it runs
  // without the package manager's binaries (#561): the process is spawned in the stored config's
  // folder, its health answers on the origin that config names, and a server that fails names why.
  test("the start and stop commands spawn the configured server and report one that fails", async function () {
    this.timeout(60_000);
    await extensions.getExtension("nimblesite.osprey")?.activate();
    const folder = fs.mkdtempSync(
      path.join(os.tmpdir(), "osprey-stub-registry-"),
    );
    const stub = (name: string, body: string): string => {
      const file = path.join(folder, name);
      fs.writeFileSync(file, `#!/usr/bin/env node\n${body}\n`, { mode: 0o755 });
      return file;
    };
    const serving = stub(
      "serving",
      [
        'const config = JSON.parse(require("fs").readFileSync("registry-server.json", "utf8"));',
        'require("http").createServer((q, r) => { r.statusCode = q.url === "/v1/health" ? 200 : 404; r.end(); })',
        "  .listen(config.port, config.address, () => console.log(`serving ${config.root}`));",
      ].join("\n"),
    );
    const failing = stub(
      "failing",
      'console.log("error: the stub refuses its root"); process.exit(3);',
    );
    const config = workspace.getConfiguration("osprey");
    const origin = `http://127.0.0.1:${await freePort()}`;
    try {
      await withRegistrySetting(
        origin,
        async () => {
          await config.update(
            "packages.localRegistry.serverPath",
            serving,
            ConfigurationTarget.Global,
          );
          try {
            assert.strictEqual(
              await commands.executeCommand(START_COMMAND),
              true,
            );
            assert.strictEqual(await healthCheck(origin), true);
            await commands.executeCommand(STOP_COMMAND);
            await assertStopped(origin);
            await commands.executeCommand(STOP_COMMAND);
            await config.update(
              "packages.localRegistry.serverPath",
              failing,
              ConfigurationTarget.Global,
            );
            assert.strictEqual(
              await commands.executeCommand(START_COMMAND),
              false,
            );
            assert.strictEqual(await healthCheck(origin, 250), false);
          } finally {
            await commands.executeCommand(STOP_COMMAND);
            await config.update(
              "packages.localRegistry.serverPath",
              undefined,
              ConfigurationTarget.Global,
            );
          }
        },
        ConfigurationTarget.Global,
      );
    } finally {
      fs.rmSync(folder, { recursive: true, force: true });
    }
  });
});

/** Waits briefly for a stopped server to release its port, then requires it silent. */
async function assertStopped(origin: string): Promise<void> {
  for (let i = 0; i < 40 && (await healthCheck(origin, 250)); i++)
    await new Promise((resolve) => setTimeout(resolve, 50));
  assert.strictEqual(await healthCheck(origin, 250), false);
}
