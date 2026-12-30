// Osprey VSIX DAP integration-test harness.
//
// This is the *vendored mirror* of `@nimblesite/lspkit-debug/testing`
// (lsp_toolkit/packages/lspkit-debug) — the language-neutral DAP test harness
// shared with the SharpLsp and Basilisk extensions. It is kept here, importing
// `vscode` directly, only because that package is not yet published to npm; once
// it is, this file is replaced by `import { ... } from
// "@nimblesite/lspkit-debug/testing"`. Until then it is the SINGLE copy of the
// DAP helpers in this extension — every debugger test imports it, none re-derive
// it. [DEBUGGER-REUSE]

import * as assert from "assert";
import * as vscode from "vscode";
import {
  isBreakpointVerified,
  isSessionLive,
  lastStop,
  normDebugPath,
} from "./dap-tracker";
import { testDeadline } from "./osprey-test-env";

/** A source breakpoint: a bare 1-based line, or a line with a hit condition. */
export type BreakpointSpec = number | { line: number; condition?: string };

/** A DAP stack frame (the fields the tests assert on). */
export interface DapStackFrame {
  id: number;
  name: string;
  source?: { path?: string; name?: string };
  line: number;
  column: number;
}

/** A DAP variable/scope entry. */
export interface DapVariable {
  name: string;
  value: string;
  type?: string;
  variablesReference: number;
}

/** A DAP scope. */
export interface DapScope {
  name: string;
  variablesReference: number;
  expensive?: boolean;
}

/** A stopped debuggee: the thread and its current stack. */
export interface DapStop {
  threadId: number;
  stack: { stackFrames: DapStackFrame[] };
}

const DEFAULT_STACK_LEVELS = 20;
const POLL_INTERVAL_MS = 100;

export const LAUNCH_TIMEOUT_MS = testDeadline(45_000);
const STEP_TIMEOUT_MS = testDeadline(30_000);

export function clearDebugBreakpoints(): void {
  vscode.debug.removeBreakpoints(vscode.debug.breakpoints);
}

export async function stopActiveDebugSession(): Promise<void> {
  const active = vscode.debug.activeDebugSession;
  if (!active) {
    return;
  }
  try {
    await vscode.debug.stopDebugging(active);
    await waitForDebugSessionEnd(STEP_TIMEOUT_MS, active.id);
  } catch {
    // Session can terminate naturally while cleanup races it.
  }
}

export function setSourceBreakpoints(
  filePath: string,
  specs: BreakpointSpec[],
): void {
  clearDebugBreakpoints();
  vscode.debug.addBreakpoints(
    specs.map((spec) => {
      const line = typeof spec === "number" ? spec : spec.line;
      const condition = typeof spec === "number" ? undefined : spec.condition;
      return new vscode.SourceBreakpoint(
        new vscode.Location(
          vscode.Uri.file(filePath),
          new vscode.Position(line - 1, 0),
        ),
        true,
        condition,
      );
    }),
  );
}

export async function waitForDebugSessionStart(
  timeoutMs = STEP_TIMEOUT_MS,
): Promise<vscode.DebugSession> {
  return new Promise((resolve, reject) => {
    const timer = setTimeout(() => {
      disposable.dispose();
      reject(new Error(`Debug session did not start within ${timeoutMs}ms`));
    }, timeoutMs);
    const disposable = vscode.debug.onDidStartDebugSession((session) => {
      clearTimeout(timer);
      disposable.dispose();
      resolve(session);
    });
  });
}

export async function waitForDebugSessionEnd(
  timeoutMs = STEP_TIMEOUT_MS,
  sessionId?: string,
): Promise<void> {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    const active = vscode.debug.activeDebugSession;
    const activeGone =
      !active || (sessionId !== undefined && active.id !== sessionId);
    const trackerGone = sessionId === undefined || !isSessionLive(sessionId);
    if (activeGone && trackerGone) {
      return;
    }
    await new Promise((resolve) => setTimeout(resolve, POLL_INTERVAL_MS));
  }
  throw new Error(`Debug session did not end within ${timeoutMs}ms`);
}

export async function getStackTrace(
  session: vscode.DebugSession,
  threadId: number,
): Promise<{ stackFrames: DapStackFrame[] }> {
  return session.customRequest("stackTrace", {
    threadId,
    startFrame: 0,
    levels: DEFAULT_STACK_LEVELS,
  }) as Promise<{ stackFrames: DapStackFrame[] }>;
}

export async function getScopes(
  session: vscode.DebugSession,
  frameId: number,
): Promise<{ scopes: DapScope[] }> {
  return session.customRequest("scopes", { frameId }) as Promise<{
    scopes: DapScope[];
  }>;
}

export async function getVariables(
  session: vscode.DebugSession,
  variablesReference: number,
): Promise<{ variables: DapVariable[] }> {
  return session.customRequest("variables", { variablesReference }) as Promise<{
    variables: DapVariable[];
  }>;
}

export async function evaluate(
  session: vscode.DebugSession,
  expression: string,
  frameId: number,
  context: "watch" | "repl" | "hover" = "watch",
): Promise<{ result: string; type?: string; variablesReference: number }> {
  return session.customRequest("evaluate", {
    expression,
    frameId,
    context,
  }) as Promise<{
    result: string;
    type?: string;
    variablesReference: number;
  }>;
}

export const stepOver = (
  session: vscode.DebugSession,
  threadId: number,
): Thenable<unknown> => session.customRequest("next", { threadId });
export const stepIn = (
  session: vscode.DebugSession,
  threadId: number,
): Thenable<unknown> => session.customRequest("stepIn", { threadId });
export const stepOut = (
  session: vscode.DebugSession,
  threadId: number,
): Thenable<unknown> => session.customRequest("stepOut", { threadId });
export const continueExecution = (
  session: vscode.DebugSession,
  threadId: number,
): Thenable<unknown> => session.customRequest("continue", { threadId });

export async function readFrameVariables(
  session: vscode.DebugSession,
  frameId: number,
): Promise<DapVariable[]> {
  const { scopes } = await getScopes(session, frameId);
  const groups = await Promise.all(
    scopes
      .filter((scope) => scope.variablesReference > 0)
      .map((scope) => getVariables(session, scope.variablesReference)),
  );
  return groups.flatMap((group) => group.variables);
}

export async function findVariable(
  session: vscode.DebugSession,
  frameId: number,
  name: string,
): Promise<DapVariable | undefined> {
  return (await readFrameVariables(session, frameId)).find(
    (variable) => variable.name === name,
  );
}

/** Wait until the adapter acknowledges a breakpoint at `filePath:line` as verified. */
export async function waitForBreakpointVerified(
  session: vscode.DebugSession,
  filePath: string,
  line: number,
  timeoutMs = STEP_TIMEOUT_MS,
): Promise<void> {
  const started = Date.now();
  while (Date.now() - started < timeoutMs) {
    if (isBreakpointVerified(session.id, filePath, line)) {
      return;
    }
    await new Promise((resolve) => setTimeout(resolve, POLL_INTERVAL_MS));
  }
  throw new Error(
    `Breakpoint at ${filePath}:${line} was not verified within ${timeoutMs}ms`,
  );
}

/** Scaled grace for entry/non-source stops before accepting an unresolved frame. */
const SOURCE_RESOLVE_GRACE_MS = testDeadline(2_000);

function topFrameResolved(stop: DapStop): boolean {
  const top = stop.stack.stackFrames[0];
  const path = top?.source?.path;
  return (
    path !== undefined &&
    path !== "" &&
    path !== "." &&
    top !== undefined &&
    top.line >= 1
  );
}

async function stoppedThreadIds(
  session: vscode.DebugSession,
  threadId: number | undefined,
): Promise<number[]> {
  if (threadId !== undefined) {
    return [threadId];
  }
  const response = (await session.customRequest("threads")) as {
    threads?: { id: number }[];
  };
  return (response.threads ?? []).map((thread) => thread.id);
}

async function readStop(
  session: vscode.DebugSession,
): Promise<DapStop | undefined> {
  const stopped = lastStop(session.id);
  if (!stopped) {
    return undefined;
  }
  for (const threadId of await stoppedThreadIds(session, stopped.threadId)) {
    const stack = await getStackTrace(session, threadId);
    if (stack.stackFrames.length > 0) {
      return { threadId, stack };
    }
  }
  return undefined;
}

/** Poll until the adapter has reported the debuggee stopped and a stack frame is readable.
 * Breakpoint and step stops always wait for a resolved source frame (never returning a
 * cold-start `.`/line-0 transient under load); entry stops fall back after the scaled grace. */
export async function waitForStop(
  session: vscode.DebugSession,
  timeoutMs = STEP_TIMEOUT_MS,
): Promise<DapStop> {
  const started = Date.now();
  let lastError = "";
  let unresolved: { stop: DapStop; since: number } | undefined;
  while (Date.now() - started < timeoutMs) {
    try {
      const stop = await readStop(session);
      if (stop && topFrameResolved(stop)) {
        return stop;
      }
      const reason = lastStop(session.id)?.reason;
      const expectResolved = reason === "breakpoint" || reason === "step";
      unresolved = stop && { stop, since: unresolved?.since ?? Date.now() };
      if (
        !expectResolved &&
        unresolved &&
        Date.now() - unresolved.since >= SOURCE_RESOLVE_GRACE_MS
      ) {
        return unresolved.stop;
      }
    } catch (error) {
      lastError = error instanceof Error ? error.message : String(error);
    }
    await new Promise((resolve) => setTimeout(resolve, POLL_INTERVAL_MS));
  }
  if (unresolved) {
    return unresolved.stop;
  }
  throw new Error(
    `Timed out waiting for the debuggee to stop after ${timeoutMs}ms (${lastError})`,
  );
}

/** Accepts a substring, a RegExp, or a predicate to match a rendered value. */
export type ValueMatcher = string | RegExp | ((value: string) => boolean);

function matchValue(value: string, matcher: ValueMatcher): boolean {
  if (typeof matcher === "string") {
    return value.includes(matcher);
  }
  if (matcher instanceof RegExp) {
    return matcher.test(value);
  }
  return matcher(value);
}

/** Assert a named local/argument exists in `frameId` and matches. Returns it. */
export async function assertLocalVariable(
  session: vscode.DebugSession,
  frameId: number,
  name: string,
  matcher: ValueMatcher,
): Promise<DapVariable> {
  const variable = await findVariable(session, frameId, name);
  assert.ok(
    variable,
    `expected a local named "${name}" in frame ${frameId}; saw ${(
      await readFrameVariables(session, frameId)
    )
      .map((v) => v.name)
      .join(", ")}`,
  );
  assert.ok(
    matchValue(variable.value, matcher),
    `local "${name}" = ${JSON.stringify(variable.value)} did not match ${String(matcher)}`,
  );
  return variable;
}

/**
 * Assert a named local in the TOP frame of `stop` matches — the frame a test
 * stopped at a breakpoint always inspects.
 */
export async function assertTopLocal(
  session: vscode.DebugSession,
  stop: DapStop,
  name: string,
  matcher: ValueMatcher,
): Promise<DapVariable> {
  const frame = stop.stack.stackFrames[0];
  assert.ok(frame, "a stop must report at least one stack frame");
  return assertLocalVariable(session, frame.id, name, matcher);
}

/** Assert an evaluated watch expression matches. Returns the result string. */
export async function assertWatch(
  session: vscode.DebugSession,
  frameId: number,
  expression: string,
  matcher: ValueMatcher,
): Promise<string> {
  const result = await evaluate(session, expression, frameId, "watch");
  assert.ok(
    matchValue(result.result, matcher),
    `watch "${expression}" = ${JSON.stringify(result.result)} did not match ${String(matcher)}`,
  );
  return result.result;
}

const norm = normDebugPath;

/** The top frame of `stop`, asserted to sit in `sourcePath`. */
export function assertTopFrameInSource(
  stack: { stackFrames: DapStackFrame[] },
  sourcePath: string,
): DapStackFrame {
  const top = stack.stackFrames[0];
  assert.ok(top, "expected at least one stack frame");
  assert.ok(
    top.source?.path && norm(top.source.path) === norm(sourcePath),
    `expected top frame in ${sourcePath}, was ${top.source?.path}`,
  );
  return top;
}

/** Assert the top frame is on `expectedLine` (and optionally in `sourcePath`). */
export function assertCurrentLine(
  stack: { stackFrames: DapStackFrame[] },
  expectedLine: number,
  sourcePath?: string,
): DapStackFrame {
  const top = stack.stackFrames[0];
  assert.ok(top, "expected at least one stack frame");
  const frames = stack.stackFrames
    .map((frame) => `${frame.name}:${frame.line}`)
    .join(", ");
  assert.strictEqual(
    top.line,
    expectedLine,
    `expected to stop on line ${expectedLine}, stopped in ${frames}`,
  );
  if (sourcePath !== undefined) {
    assert.ok(
      top.source?.path && norm(top.source.path) === norm(sourcePath),
      `expected top frame in ${sourcePath}, was ${top.source?.path}`,
    );
  }
  return top;
}

/** Expected primitive or expanded record fields. */
export type DebugValue = number | string | { [name: string]: DebugValue };

/** Assert the source frame and exact primitive/record values through DAP. */
export async function assertFrameLocals(
  session: vscode.DebugSession,
  stop: DapStop,
  program: string,
  line: number,
  prefix: string,
  locals: Record<string, DebugValue | undefined>,
) {
  const frame = assertCurrentLine(stop.stack, line, program);
  assert.ok(frame.name.includes(prefix), frame.name);
  for (const [name, value] of Object.entries(locals)) {
    if (typeof value === "object") {
      const variable = await assertLocalVariable(session, frame.id, name, /./);
      await assertRecordFields(session, variable, value);
    } else {
      await assertLocalVariable(
        session,
        frame.id,
        name,
        new RegExp(`^${value}$`),
      );
    }
  }
  return frame.id;
}

async function assertRecordFields(
  session: vscode.DebugSession,
  variable: DapVariable,
  expected: Record<string, DebugValue>,
): Promise<void> {
  assert.ok(
    variable.variablesReference > 0,
    `${variable.name} must expose record fields: ${JSON.stringify(variable)}`,
  );
  const { variables } = await getVariables(
    session,
    variable.variablesReference,
  );
  assert.deepStrictEqual(
    variables.map((field) => field.name).sort(),
    Object.keys(expected).sort(),
  );
  for (const field of variables) {
    const value = expected[field.name];
    if (typeof value === "object")
      await assertRecordFields(session, field, value);
    else {
      const rendered =
        typeof value === "string" && value.startsWith('"')
          ? field.value.replace(/^0x[0-9a-f]+ (?=")/i, "")
          : field.value;
      assert.strictEqual(rendered, String(value), field.name);
    }
  }
}
