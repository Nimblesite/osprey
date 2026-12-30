// Existing debugger workflows, mounted in the same suite and sharing its real launch setup.
import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";
import { selectedProfileVariable } from "@nimblesite/lsp-profiler-ui/out/src/debug-selection";
import {
  assertCurrentLine,
  assertLocalVariable,
  assertTopLocal,
  continueExecution,
  getScopes,
  readFrameVariables,
  stepOver,
  waitForBreakpointVerified,
  waitForDebugSessionEnd,
  waitForStop,
  setSourceBreakpoints,
  type DapStop,
} from "./dap-harness";
import { present } from "./osprey-test-env";
import { defaultDebugOutputPath } from "../../client/src/client-config";

type Launch = (
  specs: Parameters<typeof setSourceBreakpoints>[1],
  overrides?: Record<string, unknown>,
) => Promise<{ session: vscode.DebugSession; stop: DapStop }>;

export function registerDebugTailTests(
  launchToFirstStop: Launch,
  getSource: () => string,
  getDebugOutput: () => string,
  hasFrame: (stop: DapStop, name: string) => boolean,
  TEST_TIMEOUT_MS: number,
  LAUNCH_TIMEOUT_MS: number,
): void {
  /** Continue past the last stop and wait for the session to end. */
  async function finishSession(
    session: vscode.DebugSession,
    threadId: number,
  ): Promise<void> {
    await continueExecution(session, threadId);
    await waitForDebugSessionEnd(LAUNCH_TIMEOUT_MS, session.id);
  }

  test("step over executes a call without descending into it", async function () {
    this.timeout(TEST_TIMEOUT_MS);

    // Stop at the first square(5) call site in main.
    const { session, stop } = await launchToFirstStop([3]);
    assertCurrentLine(stop.stack, 3, getSource());

    // Step OVER the call: we stay in main and advance to line 4 (not into square).
    await stepOver(session, stop.threadId);
    const afterFirst = await waitForStop(session, LAUNCH_TIMEOUT_MS);
    assert.ok(hasFrame(afterFirst, "main"), "step over stayed in main");
    assertCurrentLine(afterFirst.stack, 4, getSource());

    // Step OVER again to line 5.
    await stepOver(session, afterFirst.threadId);
    const afterSecond = await waitForStop(session, LAUNCH_TIMEOUT_MS);
    assertCurrentLine(afterSecond.stack, 5, getSource());

    await finishSession(session, afterSecond.threadId);
  });

  test("multiple breakpoints across functions are each hit in order", async function () {
    this.timeout(TEST_TIMEOUT_MS);

    // Breakpoints in BOTH functions; continue walks through every hit.
    const { session, stop } = await launchToFirstStop([1, 2]);

    // First hit: square(5).
    assertCurrentLine(stop.stack, 1, getSource());
    await assertTopLocal(session, stop, "n", /\b5\b/);

    // Second hit: square(7).
    await continueExecution(session, stop.threadId);
    const secondHit = await waitForStop(session, LAUNCH_TIMEOUT_MS);
    assertCurrentLine(secondHit.stack, 1, getSource());
    await assertTopLocal(session, secondHit, "n", /\b7\b/);

    // Third hit: addThree(second) where second == 49.
    await continueExecution(session, secondHit.threadId);
    const thirdHit = await waitForStop(session, LAUNCH_TIMEOUT_MS);
    assertCurrentLine(thirdHit.stack, 2, getSource());
    assert.ok(hasFrame(thirdHit, "addThree"), "third stop is in addThree");
    await assertTopLocal(session, thirdHit, "n", /\b49\b/);

    await finishSession(session, thirdHit.threadId);
  });

  test("profiler links a real debugger variable and clears it on continue", async function () {
    this.timeout(TEST_TIMEOUT_MS);
    const { session, stop } = await launchToFirstStop([6]);
    const top = present(
      stop.stack.stackFrames[0],
      "the top frame at the final print",
    );
    const variables = await readFrameVariables(session, top.id);
    const variable = variables.find((item) => item.name === "first");
    assert.ok(variable);
    await vscode.commands.executeCommand("osprey.profiler.inspectVariable", {
      sessionId: session.id,
      variable,
    });
    assert.strictEqual(selectedProfileVariable.value?.sessionId, session.id);
    assert.strictEqual(selectedProfileVariable.value?.expression, "first");
    assert.match(selectedProfileVariable.value?.value ?? "", /25/);
    await vscode.commands.executeCommand("osprey.profiler.watchVariable");
    await finishSession(session, stop.threadId);
    assert.strictEqual(selectedProfileVariable.value, undefined);
  });

  test("scopes and locals expose the program's computed values", async function () {
    this.timeout(TEST_TIMEOUT_MS);

    // Stop on the final print, by which point every let is assigned and live.
    const { session, stop } = await launchToFirstStop([6]);
    const frameId = assertCurrentLine(stop.stack, 6, getSource()).id;

    const { scopes } = await getScopes(session, frameId);
    assert.ok(
      scopes.some((scope) => scope.variablesReference > 0),
      "the frame exposes at least one inspectable scope",
    );

    const names = (await readFrameVariables(session, frameId)).map(
      (v) => v.name,
    );
    assert.ok(
      names.includes("first") &&
        names.includes("second") &&
        names.includes("third"),
      `locals expose the top-level lets; saw ${names.join(", ")}`,
    );

    // square(5)=25, square(7)=49, addThree(49)=52.
    await assertLocalVariable(session, frameId, "first", /\b25\b/);
    await assertLocalVariable(session, frameId, "second", /\b49\b/);
    await assertLocalVariable(session, frameId, "third", /\b52\b/);

    await finishSession(session, stop.threadId);
  });

  test("stopOnEntry pauses before user code, then resumes to completion", async function () {
    this.timeout(TEST_TIMEOUT_MS);

    // No breakpoints: the only reason we stop is stopOnEntry.
    const { session, stop } = await launchToFirstStop([], {
      stopOnEntry: true,
    });
    assert.ok(
      stop.stack.stackFrames.length > 0,
      "stopOnEntry paused with a live stack",
    );

    await finishSession(session, stop.threadId);
    assert.ok(
      fs.existsSync(getDebugOutput()),
      "the debug launch compiled a native binary for the adapter",
    );
  });
  // #499: a file inside a project is debugged as that project, so a module
  // from another source root resolves and its breakpoints bind.
  for (const fixture of PROJECT_FIXTURES) {
    test(`debugging a project file loads its other source roots (${fixture.extension})`, async function () {
      this.timeout(TEST_TIMEOUT_MS);
      const root = fs.mkdtempSync(
        path.join(path.dirname(getSource()), "project-"),
      );
      const app = path.join(root, "app");
      const shared = path.join(root, "shared");
      fs.mkdirSync(app);
      fs.mkdirSync(shared);
      const program = path.join(app, `main.${fixture.extension}`);
      const module = path.join(shared, `tax.${fixture.extension}`);
      fs.writeFileSync(program, fixture.main);
      fs.writeFileSync(module, fixture.module);
      fs.writeFileSync(
        path.join(app, "osprey.toml"),
        projectManifest(`main.${fixture.extension}`),
      );
      const output = defaultDebugOutputPath(program);
      const { session, stop } = await launchToFirstStop([fixture.mainLine], {
        program,
        cwd: app,
        debugOutput: output,
      });
      assert.ok(fs.existsSync(output), "the debug build produced a binary");
      assert.ok(hasFrame(stop, "main"), "first stop is in main");
      assertCurrentLine(stop.stack, fixture.mainLine, program);
      await assertTopLocal(session, stop, "start", /\b41\b/);
      vscode.debug.addBreakpoints([
        new vscode.SourceBreakpoint(
          new vscode.Location(
            vscode.Uri.file(module),
            new vscode.Position(fixture.moduleLine - 1, 0),
          ),
        ),
      ]);
      await waitForBreakpointVerified(
        session,
        module,
        fixture.moduleLine,
        LAUNCH_TIMEOUT_MS,
      );
      await continueExecution(session, stop.threadId);
      const inModule = await waitForStop(session, LAUNCH_TIMEOUT_MS);
      assertCurrentLine(inModule.stack, fixture.moduleLine, module);
      assert.ok(
        hasFrame(inModule, "billing::Tax::add"),
        "the module frame keeps its name",
      );
      assert.ok(
        hasFrame(inModule, "main"),
        "main is still on the stack below the module call",
      );
      await assertTopLocal(session, inModule, "n", /\b41\b/);
      await assertTopLocal(session, inModule, "bumped", /\b42\b/);
      await finishSession(session, inModule.threadId);
    });
  }
}

const projectManifest = (entry: string): string =>
  `[project]\nname = "app"\nsource_roots = [".", "../shared"]\ndefault_namespace = "app"\nentry = "${entry}"\n`;

const PROJECT_FIXTURES = [
  {
    extension: "osp",
    main: "import billing::Tax::{add}\nfn main() = {\n    let start = 41\n    print(add(start))\n}\n",
    mainLine: 4,
    module:
      "namespace billing;\n\nmodule Tax {\n    export fn add(n) = {\n        let bumped = satAdd(n, 1)\n        bumped\n    }\n}\n",
    moduleLine: 6,
  },
  {
    extension: "ospml",
    main: "import billing::Tax\nmain () =\n    start = 41\n    print (Tax::add start)\n",
    mainLine: 4,
    module:
      "namespace billing\n\nmodule Tax\n    export add n =\n        bumped = satAdd n 1\n        bumped\n",
    moduleLine: 6,
  },
];
