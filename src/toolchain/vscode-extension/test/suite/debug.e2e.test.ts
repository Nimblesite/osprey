// Native debugger launch, source mapping, and primitive locals:
// [DEBUGGER-BUILD] [DEBUGGER-SOURCE-MAP] [DEBUGGER-EDITOR-LAUNCH]
// [DEBUGGER-DBG-DECLARE].
import { registerDebugTailTests } from "./debug-workflows";
import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";
import {
  lexicalFixtures,
  mutableFixtures,
  sourceFixtures,
} from "./debug-fixtures";
import { defaultDebugOutputPath } from "../../client/src/client-config";
import {
  pinOspreySettings,
  present,
  resolveBuiltOsprey,
  resolveRequiredLldbDap,
  type PinnedOspreySettings,
} from "./osprey-test-env";
import {
  assertCurrentLine,
  assertFrameLocals,
  assertLocalVariable,
  assertTopLocal,
  assertWatch,
  clearDebugBreakpoints,
  continueExecution,
  type DapStop,
  evaluate,
  readFrameVariables,
  setSourceBreakpoints,
  stepIn,
  stepOut,
  stopActiveDebugSession,
  waitForBreakpointVerified,
  waitForDebugSessionEnd,
  waitForDebugSessionStart,
  waitForStop,
  LAUNCH_TIMEOUT_MS,
} from "./dap-harness";
import { testDeadline } from "./osprey-test-env";

const extensionId = "nimblesite.osprey";

// One multi-construct fixture exercises every debugger workflow: two pure
// functions (so we have real call frames to step in/out of), each called more
// than once (so a conditional breakpoint can pick a single call), and a tail of
// top-level lets (so the final frame has live locals to inspect). Line numbers
// are load-bearing — the assertions below reference them. Verified against the
// real lldb on this exact program before it was written.
const FIXTURE = [
  "fn square(n) = wrapMul(n, n)", // 1
  "fn addThree(n) = wrapAdd(n, 3)", // 2
  "let first = square(5)", // 3
  "let second = square(7)", // 4
  "let third = addThree(second)", // 5
  'print("first=${first} second=${second} third=${third}")', // 6
  "", // 7
].join("\n");

const TEST_TIMEOUT_MS = testDeadline(90_000);

suite("Osprey Debugger E2E Workflows", function () {
  let tempDir: string;
  let launchCaseId = 0;
  let source: string;
  let debugOutput: string;
  let lldbDapPath: string;
  let pinned: PinnedOspreySettings;

  suiteSetup(async function () {
    this.timeout(testDeadline(60_000));
    tempDir = fs.mkdtempSync(
      path.join(require("os").tmpdir(), "osprey-debug-e2e-"),
    );
    source = path.join(tempDir, "workflows.osp");
    debugOutput = defaultDebugOutputPath(source);
    fs.writeFileSync(source, FIXTURE);

    const ospreyPath = resolveBuiltOsprey();
    assert.ok(
      ospreyPath && fs.existsSync(ospreyPath),
      "a freshly built osprey binary (target/release) is required for the debugger E2E",
    );
    lldbDapPath = resolveRequiredLldbDap();
    pinned = await pinOspreySettings({
      "server.compilerPath": ospreyPath,
      "debug.lldbDapPath": lldbDapPath,
    });

    const extension = vscode.extensions.getExtension(extensionId);
    assert.ok(extension, "Osprey extension must be installed in the test host");
    await extension.activate();

    const document = await vscode.workspace.openTextDocument(source);
    await vscode.window.showTextDocument(document);
    await document.save();
  });

  suiteTeardown(async () => {
    await pinned.restore();
    if (tempDir && fs.existsSync(tempDir)) {
      fs.rmSync(tempDir, { recursive: true, force: true });
    }
  });

  teardown(async () => {
    clearDebugBreakpoints();
    await stopActiveDebugSession();
  });

  // Set the given breakpoints, launch the real adapter, and wait for the first
  // stop. Every test starts here.
  async function launchToFirstStop(
    specs: Parameters<typeof setSourceBreakpoints>[1],
    overrides: Record<string, unknown> = {},
  ): Promise<{ session: vscode.DebugSession; stop: DapStop }> {
    const program =
      typeof overrides.program === "string" ? overrides.program : source;
    const conditionalLines = specs.flatMap((spec) =>
      typeof spec === "object" && spec.condition ? [spec.line] : [],
    );
    const primeCondition =
      conditionalLines.length > 0 && overrides.stopOnEntry !== true;
    setSourceBreakpoints(program, specs);
    const sessionPromise = waitForDebugSessionStart(LAUNCH_TIMEOUT_MS);
    const started = await vscode.debug.startDebugging(undefined, {
      type: "osprey",
      request: "launch",
      name: "Osprey Debugger E2E",
      program: source,
      cwd: tempDir,
      debugOutput,
      lldbDapPath,
      stopOnEntry: primeCondition,
      ...overrides,
    });
    assert.ok(started, "VS Code accepted the Osprey debug launch");
    const session = await sessionPromise;
    assert.strictEqual(session.type, "osprey");
    if (primeCondition) {
      // Wait for target entry and breakpoint verification before continuing so
      // lldb-dap's DWARF/expression context is ready for the first condition check.
      const entry = await waitForStop(session, LAUNCH_TIMEOUT_MS);
      for (const line of conditionalLines) {
        await waitForBreakpointVerified(
          session,
          program,
          line,
          LAUNCH_TIMEOUT_MS,
        );
      }
      await continueExecution(session, entry.threadId);
    }
    const stop = await waitForStop(session, LAUNCH_TIMEOUT_MS);
    return { session, stop };
  }

  /** Write a fixture into the temp dir and launch it to its first stop. */
  async function launchFile(
    name: string,
    text: string,
    specs: Parameters<typeof setSourceBreakpoints>[1],
  ): Promise<{
    program: string;
    session: vscode.DebugSession;
    stop: DapStop;
  }> {
    const caseDir = path.join(tempDir, `case-${++launchCaseId}`);
    fs.mkdirSync(caseDir, { recursive: true });
    const program = path.join(caseDir, name);
    fs.writeFileSync(program, text);
    const { session, stop } = await launchToFirstStop(specs, {
      program,
      cwd: caseDir,
      debugOutput: defaultDebugOutputPath(program),
    });
    return { program, session, stop };
  }

  /** Continue past the last stop and wait for the session to end. */
  async function finishSession(
    session: vscode.DebugSession,
    threadId: number,
  ): Promise<void> {
    await continueExecution(session, threadId);
    await waitForDebugSessionEnd(LAUNCH_TIMEOUT_MS, session.id);
  }

  for (const extension of ["osp", "ospml"]) {
    test(`debug launch preserves requested build artifacts (${extension})`, async function () {
      this.timeout(TEST_TIMEOUT_MS);
      const program = path.join(tempDir, `artifacts.${extension}`);
      const output = defaultDebugOutputPath(program);
      fs.writeFileSync(
        program,
        extension === "osp"
          ? "fn main() = {\n    let value = 41\n    print(wrapAdd(value, 1))\n}\n"
          : "main () =\n    value = 41\n    print (wrapAdd value 1)\n",
      );
      const { session, stop } = await launchToFirstStop([{ line: 3 }], {
        program,
        debugOutput: output,
        compilerPath: resolveBuiltOsprey(),
        preserveArtifacts: true,
      });
      await assertFrameLocals(session, stop, program, 3, "main", { value: 41 });
      const ir = fs.readFileSync(`${output}.ll`, "utf8");
      assert.ok(
        ir.includes("!DICompileUnit"),
        "the exact debug build retains its IR",
      );
      assert.ok(
        ir.includes(`artifacts.${extension}`),
        "the retained IR belongs to the current source",
      );
      if (process.platform === "darwin")
        assert.ok(fs.existsSync(`${output}.dSYM`));
    });
  }

  test("debug launch honors an explicit compiler override without fallback", async function () {
    this.timeout(TEST_TIMEOUT_MS);
    const started = await vscode.debug.startDebugging(undefined, {
      type: "osprey",
      request: "launch",
      name: "Compiler override",
      program: source,
      compilerPath: path.join(tempDir, "missing-compiler"),
      lldbDapPath,
    });
    assert.strictEqual(
      started,
      false,
      "a missing override must not silently select another compiler",
    );
  });

  const topName = (stop: DapStop): string =>
    stop.stack.stackFrames[0]?.name ?? "no frame";
  const hasFrame = (stop: DapStop, name: string): boolean =>
    stop.stack.stackFrames.some((frame) => frame.name.includes(name));

  for (const { extension, text } of [
    {
      extension: "osp",
      text: 'namespace "billing/api";\nmodule Tax {\n export fn add(n) = satAdd(n, 1)\n}\nfn main() = print(Tax::add(41))\n',
    },
    {
      extension: "ospml",
      text: 'namespace "billing/api"\nmodule Tax\n    export add n = satAdd n 1\nmain () = print (Tax::add 41)\n',
    },
  ]) {
    test(`module stack frames retain their source names (${extension})`, async function () {
      this.timeout(TEST_TIMEOUT_MS);
      const { program, session, stop } = await launchFile(
        `module.${extension}`,
        text,
        [3],
      );
      const frame = assertCurrentLine(stop.stack, 3, program);
      assert.ok(frame.name.includes("billing/api::Tax::add"), frame.name);
      assert.ok(
        !frame.name.includes("__osp_"),
        "no encoded names in user frames",
      );
      await assertLocalVariable(session, frame.id, "n", /\b41\b/);
      await finishSession(session, stop.threadId);
    });
  }

  for (const fixture of sourceFixtures) {
    for (const [extension, text] of Object.entries(fixture.sources)) {
      test(`${fixture.label} (${extension})`, async function () {
        this.timeout(TEST_TIMEOUT_MS);
        const { program, session, stop } = await launchFile(
          `${fixture.prefix}.${extension}`,
          text,
          [fixture.line],
        );
        await assertFrameLocals(
          session,
          stop,
          program,
          fixture.line,
          fixture.prefix,
          fixture.locals,
        );
        await finishSession(session, stop.threadId);
      });
    }
  }

  for (const fixture of mutableFixtures) {
    for (const [extension, source] of Object.entries(fixture.sources)) {
      test(`${fixture.label} (${extension})`, async function () {
        this.timeout(TEST_TIMEOUT_MS);
        const { program, session, stop } = await launchFile(
          `cell.${extension}`,
          source.text,
          [source.line],
        );
        await assertCellState(
          session,
          stop,
          program,
          source.line,
          fixture.prefix,
          present(fixture.arguments[0], "the first call's argument"),
          42,
          fixture.record,
        );
        await continueExecution(session, stop.threadId);
        const second = await waitForStop(session, LAUNCH_TIMEOUT_MS);
        await assertCellState(
          session,
          second,
          program,
          source.line,
          fixture.prefix,
          present(fixture.arguments[1], "the second call's argument"),
          43,
          fixture.record,
        );
        await finishSession(session, second.threadId);
      });
    }
  }

  async function assertCellState(
    session: vscode.DebugSession,
    stop: DapStop,
    program: string,
    line: number,
    prefix: string,
    x: number,
    n: number,
    record: boolean,
  ) {
    await assertFrameLocals(session, stop, program, line, prefix, {
      x,
      n: record ? { count: n } : n,
      ...(prefix === "__closure_fn_" ? { sum: n } : {}),
    });
  }

  for (const fixture of lexicalFixtures) {
    test(`${fixture.label} (${fixture.extension})`, async function () {
      this.timeout(TEST_TIMEOUT_MS);
      const { program, session, stop } = await launchFile(
        `pattern.${fixture.extension}`,
        fixture.text,
        [fixture.innerLine, fixture.outerLine],
      );
      const inside = await assertFrameLocals(
        session,
        stop,
        program,
        fixture.innerLine,
        fixture.prefix,
        fixture.innerLocals,
      );
      await assertWatch(
        session,
        inside,
        "value",
        new RegExp(`^${fixture.innerValue}$`),
      );
      const bindings = await readFrameVariables(session, inside);
      assert.ok(
        !bindings.some((variable) =>
          ["selected", "outside"].includes(variable.name),
        ),
        "bindings whose initializers have not completed must stay out of scope",
      );
      assert.ok(
        bindings.some(
          (variable) =>
            new RegExp(`^value(?: @ .*:${fixture.bindingLine})?$`).test(
              variable.name,
            ) && variable.value === String(fixture.innerValue),
        ),
        `the visible scope exposes its initialized value binding: ${JSON.stringify(bindings)}`,
      );
      if (fixture.uniqueValue)
        assert.strictEqual(
          bindings.filter((variable) => /^value(?: @ .*)?$/.test(variable.name))
            .length,
          1,
          "an incomplete initializer cannot shadow the enclosing debugger binding",
        );
      await continueExecution(session, stop.threadId);
      const outside = await waitForStop(session, LAUNCH_TIMEOUT_MS);
      const frame = await assertFrameLocals(
        session,
        outside,
        program,
        fixture.outerLine,
        fixture.prefix,
        {
          value: 100,
          selected: fixture.selected,
          outside: 100 + fixture.selected,
        },
      );
      assert.ok(
        !(await readFrameVariables(session, frame)).some(
          (variable) => variable.name === "observed",
        ),
        "inner locals leave scope after the expression",
      );
      await assert.rejects(
        evaluate(session, "observed", frame),
        /undeclared identifier 'observed'|unknown identifier.*observed/i,
        "watching a local after its scope ends reports the missing binding",
      );
      await finishSession(session, outside.threadId);
    });
  }

  test("conditional breakpoint stops only on the matching call, with detailed watch", async function () {
    this.timeout(TEST_TIMEOUT_MS);

    // square is called with 5 then 7; the condition must skip the n==5 call and
    // stop on n==7 only.
    const { session, stop } = await launchToFirstStop([
      { line: 1, condition: "n == 7" },
    ]);
    const top = assertCurrentLine(stop.stack, 1, source);
    assert.ok(top.column >= 1, "DAP reports a 1-based source column");
    assert.ok(hasFrame(stop, "square"), "stopped inside the square frame");
    assert.ok(hasFrame(stop, "main"), "the caller main is on the stack");

    // The parameter proves the condition was honoured (n is 7, never 5).
    await assertLocalVariable(session, top.id, "n", /\b7\b/);

    // DETAILED WATCH — arithmetic, multiplication, comparison, equality — each
    // evaluated in the stopped frame through the real adapter.
    await assertWatch(session, top.id, "n", /\b7\b/);
    await assertWatch(session, top.id, "n * n", /\b49\b/);
    await assertWatch(session, top.id, "n + 3", /\b10\b/);
    await assertWatch(session, top.id, "n - 1", /\b6\b/);
    await assertWatch(session, top.id, "n * 2", /\b14\b/);
    await assertWatch(session, top.id, "n > 5", /true|1/);
    await assertWatch(session, top.id, "n == 7", /true|1/);
    await assertWatch(session, top.id, "n == 5", /false|0/);

    await finishSession(session, stop.threadId);
  });

  test("step in descends into the callee; step out returns to the caller", async function () {
    this.timeout(TEST_TIMEOUT_MS);

    // Stop at the addThree(second) call site in main.
    const { session, stop } = await launchToFirstStop([5]);
    assertCurrentLine(stop.stack, 5, source);
    assert.ok(hasFrame(stop, "main"), "first stop is in main");

    // Step IN: we land inside addThree.
    await stepIn(session, stop.threadId);
    const inside = await waitForStop(session, LAUNCH_TIMEOUT_MS);
    const insideTop = assertCurrentLine(inside.stack, 2, source);
    assert.ok(
      hasFrame(inside, "addThree"),
      `stepped into addThree (was ${topName(inside)})`,
    );
    // second = square(7) = 49, so addThree sees n == 49.
    await assertTopLocal(session, inside, "n", /\b49\b/);
    await assertWatch(session, insideTop.id, "n + 3", /\b52\b/);

    // Step OUT: we return to the caller, main.
    await stepOut(session, inside.threadId);
    const back = await waitForStop(session, LAUNCH_TIMEOUT_MS);
    assert.ok(
      hasFrame(back, "main"),
      `stepped back out to main (was ${topName(back)})`,
    );

    await finishSession(session, back.threadId);
  });
  registerDebugTailTests(
    launchToFirstStop,
    () => source,
    () => debugOutput,
    hasFrame,
    TEST_TIMEOUT_MS,
    LAUNCH_TIMEOUT_MS,
  );
});
