// Shared harness for the Test Explorer integration suite: the Osprey fixture
// sources and a recording TestRunSink that captures run events for assertion.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as sinon from "sinon";
import * as vscode from "vscode";
import { registerOspreyTestExplorer } from "../../client/src/test-explorer";
import { type TestRunSink } from "../../client/src/test-explorer-report";
import { present } from "../present";

/** Two passing cases ("addition works" line 3, "zero identity" line 7). */
export const PASS_FIXTURE = `fn add(a, b) = wrapAdd(a, b)

test("addition works", fn() => {
    expect(add(2, 3), 5)
})

test("zero identity", fn() => {
    expect(add(0, 0), 0)
})
`;

/** "bad math" fails (expected 3, got 2), "good math" passes. */
export const FAIL_FIXTURE = `fn add(a, b) = wrapAdd(a, b)

test("bad math", fn() => {
    expect(add(1, 1), 3)
})

test("good math", fn() => {
    expect(add(1, 1), 2)
})
`;

/** One passing ML-flavor case, "ml addition". */
export const ML_FIXTURE = `add (a, b) = wrapAdd a b

test "ml addition" (\\() =>
    check "sum" 5 (add (2, 3)))
`;

/**
 * "parked case" reports the `Skip` verdict, "live case" passes
 * ([TESTING-SKIP-WARNING]): a run must raise a Warning diagnostic for the
 * skipped case and none for the live one.
 */
export const SKIP_FIXTURE = `type Verdict = Pass | Fail(string) | Skip(string)

test("parked case", fn() => Skip("blocked on #123"))

test("live case", fn() => expect(1, 1))
`;

/**
 * A skip that names NO reason ([TESTING-SKIP-REASON]): the run must raise an
 * ERROR diagnostic rather than a warning, because a hole in coverage whose
 * cause was never written down cannot be weighed by anyone reading it.
 */
export const UNEXPLAINED_SKIP_FIXTURE = `type Verdict = Pass | Fail(string) | Skip(string)

test("unexplained case", fn() => Skip(""))

test("live case", fn() => expect(1, 1))
`;

/**
 * UNEXPLAINED_SKIP_FIXTURE with the SAME case given a reason: its Error must
 * become a Warning in place ([TESTING-SKIP-REASON]).
 */
export const EXPLAINED_SKIP_FIXTURE = `type Verdict = Pass | Fail(string) | Skip(string)

test("unexplained case", fn() => Skip("blocked on #456"))

test("live case", fn() => expect(1, 1))
`;

/** SKIP_FIXTURE with "parked case" revived — its warning must clear. */
export const SKIP_FIXED_FIXTURE = `type Verdict = Pass | Fail(string) | Skip(string)

test("parked case", fn() => Pass)

test("live case", fn() => expect(1, 1))
`;

/** SKIP_FIXTURE re-parked under a DIFFERENT reason — the message must update. */
export const SKIP_REPARKED_FIXTURE = `type Verdict = Pass | Fail(string) | Skip(string)

test("parked case", fn() => Skip("now blocked on #456"))

test("live case", fn() => expect(1, 1))
`;

/**
 * Every outcome in one suite ([TESTING-TAP], [TESTING-VERDICT]): a pass, a
 * failure, a STATIC skip, and a DYNAMIC skip that only the run can discover
 * (line 3 helper). Exactly the two skips may warn; the pass and the failure
 * must not.
 */
export const MIXED_FIXTURE = `type Verdict = Pass | Fail(string) | Skip(string)

fn guard(n) = match n > 100 {
    true => Pass
    false => Skip("runtime precondition unmet")
}

test("passes cleanly", fn() => expect(2 + 2, 4))

test("fails loudly", fn() => expect(1, 3))

test("statically parked", fn() => Skip("static reason"))

test("dynamically parked", fn() => guard(1))
`;

/**
 * [TESTING-TAP-AMBIGUITY] a PASSING case whose NAME contains `# SKIP`, beside
 * a genuinely skipped one. A naive TAP split reports the passing case as
 * skipped; the discovered names must break the tie.
 */
export const AMBIGUOUS_NAME_FIXTURE = `type Verdict = Pass | Fail(string) | Skip(string)

test("name with # SKIP inside it", fn() => expect(1, 1))

test("really parked", fn() => Skip("genuinely skipped"))
`;

/** The ML twin of SKIP_FIXTURE — layout syntax, same warnings. */
export const ML_SKIP_FIXTURE = `type Verdict = Pass | Fail string | Skip string

test "ml parked case" (\\() => Skip "ml blocked")

test "ml live case" (\\() => Pass)
`;

/** Does not parse — `--list-tests` and `--run` both fail with syntax errors. */
export const BROKEN_FIXTURE = "fn broken( = nonsense !!\n";

/**
 * One passing case plus a failing assertion OUTSIDE any test: TAP is all-ok
 * but the process exits 1 ([TESTING-EXIT]).
 */
export const STRAY_FIXTURE = `fn add(a, b) = wrapAdd(a, b)

test("fine", fn() => {
    expect(add(1, 1), 2)
})

expect(add(1, 1), 5)
`;

/**
 * A covered `double` (line 1) and a never-called `unused` (line 3): a coverage
 * run must report line 3 with 0 hits ([TESTING-COVERAGE-VSCODE]).
 */
export const COVERAGE_FIXTURE = `fn double(x) = wrapMul(x, 2)

fn unused(x) = wrapMul(x, 99)

test("doubles", fn() => {
    expect(double(5), 10)
})
`;

/**
 * A documented suite ([TESTING-DOC]). "documented case" (line 22) carries every
 * recognised doc section; "summary only" (line 25) carries a bare summary;
 * "undocumented case" (line 27) carries none. `fn add` is documented too — a
 * declaration's doc must NOT leak onto the cases.
 */
export const DOC_FIXTURE = `/// Adds two integers.
fn add(a, b) = wrapAdd(a, b)

/// Addition is commutative.
///
/// Swapping the operands cannot change the sum, so both orders agree.
///
/// # Parameters
/// - left: the first addend
/// - right: the second addend
///
/// # Returns
/// Unit, reported through \`expect\`.
///
/// # Raises
/// - Overflow: when the sum leaves int range
///
/// # See also
/// [add]
///
/// # Since
/// 0.3
test("documented case", fn() => expect(add(1, 2), add(2, 1)))

/// Zero is the additive identity.
test("summary only", fn() => expect(add(5, 0), 5))

test("undocumented case", fn() => expect(add(1, 1), 2))
`;

/** A documented case that FAILS — proves docs reach the failure message. */
export const DOC_FAIL_FIXTURE = `fn add(a, b) = wrapAdd(a, b)

/// Proves the broken invariant.
///
/// # Since
/// 0.9
test("documented failure", fn() => {
    expect(add(1, 1), 3)
})
`;

/** The ML twin of DOC_FIXTURE's first case, using \`(** … *)\` blocks. */
export const ML_DOC_FIXTURE = `add a b = wrapAdd a b

(** Addition is commutative.

    Swapping the operands cannot change the sum. *)
test "ml documented" (\\() => check "sum" (add 1 2) (add 2 1))

test "ml bare" (\\() => check "bare" 1 1)
`;

/**
 * A busy suite the sampling profiler can collect frames from ([TESTING-PROFILE]).
 *
 * The iteration count is a sampling floor, not an arbitrary number. A run that
 * yields ~20 on-CPU samples locally is few enough that the profiler's own report
 * appends "run longer for confidence", and on a Linux CI runner, whose sampler is
 * a separate SIGPROF path, it yielded none at all, so `presentProfile` refused
 * the empty export with "speedscope file has no profiles".
 *
 * `spin` uses checked `+`/`-` under an `Arith` handler on purpose: with the
 * total `wrapAdd`/`wrapSub` helpers the optimizer folds the sum into a closed
 * form and the run ends before the first sample. Checked arithmetic costs about
 * 0.4ns per iteration, so measured yield scales cleanly: 60M -> 24 samples,
 * 600M -> 255, 1.2B -> 503. 1,500,000,000 buys a ~30x margin over the failure
 * point for under a second of CPU, and its sum stays far below the int range.
 */
export const PROFILE_FIXTURE = `fn spin(n, acc) = match n <= 0 {
    true => acc
    false => spin(n - 1, acc + n)
}

/// Burns enough CPU for the sampling profiler to collect frames.
test("profiled work", fn() => {
    expect((try spin(1500000000, 0) ?: 0) > 0, true)
})
`;

export interface SinkEvent {
  kind:
    | "enqueued"
    | "started"
    | "passed"
    | "failed"
    | "errored"
    | "skipped"
    | "end";
  id?: string;
  message?: string;
}

type SinkMessage = vscode.TestMessage | readonly vscode.TestMessage[];

function messageText(message: SinkMessage): string {
  const first = (
    Array.isArray(message) ? message[0] : message
  ) as vscode.TestMessage;
  return typeof first.message === "string"
    ? first.message
    : first.message.value;
}

/** A TestRunSink that records every reported event and all appended output. */
export class RecordingSink implements TestRunSink {
  public readonly events: SinkEvent[] = [];
  public output = "";
  /** Coverage reports ([TESTING-COVERAGE-VSCODE]): fsPath → line → hits. */
  public readonly coverage = new Map<string, ReadonlyMap<number, number>>();

  private record(
    kind: SinkEvent["kind"],
    test?: vscode.TestItem,
    message?: SinkMessage,
  ): void {
    this.events.push({
      kind,
      ...(test ? { id: test.id } : {}),
      ...(message ? { message: messageText(message) } : {}),
    });
  }
  public enqueued(test: vscode.TestItem): void {
    this.record("enqueued", test);
  }
  public started(test: vscode.TestItem): void {
    this.record("started", test);
  }
  public passed(test: vscode.TestItem): void {
    this.record("passed", test);
  }
  public failed(test: vscode.TestItem, message: SinkMessage): void {
    this.record("failed", test, message);
  }
  public errored(test: vscode.TestItem, message: SinkMessage): void {
    this.record("errored", test, message);
  }
  public skipped(test: vscode.TestItem): void {
    this.record("skipped", test);
  }
  public appendOutput(output: string): void {
    this.output += output;
  }
  public end(): void {
    this.record("end");
  }
  public addLineCoverage(
    uri: vscode.Uri,
    hits: ReadonlyMap<number, number>,
  ): void {
    this.coverage.set(uri.fsPath, hits);
  }
  public ofKind(kind: SinkEvent["kind"]): SinkEvent[] {
    return this.events.filter((event) => event.kind === kind);
  }
}

/**
 * The sink's `kind` events carry exactly `ids`, in order, and the first one
 * carries `message` — the shape every verdict assertion in the suites takes.
 * Returns those events so a caller can assert further details on them.
 */
export function assertVerdicts(
  sink: RecordingSink,
  kind: SinkEvent["kind"],
  ids: string[],
  message: RegExp,
): SinkEvent[] {
  const events = sink.ofKind(kind);
  assert.deepStrictEqual(
    events.map((event) => event.id),
    ids,
  );
  assert.match(
    String(present(events[0], "the first verdict event").message),
    message,
  );
  return events;
}

/**
 * Require the freshly built osprey compiler for a test that shells out to it,
 * and give that test `budgetMs` to finish. Returns the compiler so a caller
 * gets a narrowed `string` instead of re-checking the optional resolution.
 */
export function requireCompiler(
  testContext: { timeout(ms: number): unknown },
  compiler: string | undefined,
  budgetMs: number,
): string {
  assert.ok(compiler, "build the Osprey compiler before this suite");
  testContext.timeout(budgetMs);
  return compiler;
}

/** The temp directory one suite's fixture files live in, removed at teardown. */
export interface FixtureDir {
  readonly path: string;
  write(name: string, content: string): vscode.Uri;
  remove(): void;
}

/** A fresh fixture directory under the OS temp dir, named after the suite. */
export function makeFixtureDir(prefix: string): FixtureDir {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), prefix));
  return {
    path: dir,
    write(name, content) {
      const filePath = path.join(dir, name);
      fs.mkdirSync(path.dirname(filePath), { recursive: true });
      fs.writeFileSync(filePath, content);
      return vscode.Uri.file(filePath);
    },
    remove() {
      fs.rmSync(dir, { recursive: true, force: true });
    },
  };
}

/**
 * Pretend `root` is the open workspace folder: discovery asks
 * `getWorkspaceFolder` for it and labels files with `asRelativePath`.
 */
export function stubFixtureWorkspace(root: string): { restore(): void } {
  const workspaceFolder = {
    uri: vscode.Uri.file(root),
    name: "fixture",
    index: 0,
  } satisfies vscode.WorkspaceFolder;
  const getWorkspaceFolder = sinon
    .stub(vscode.workspace, "getWorkspaceFolder")
    .returns(workspaceFolder);
  const asRelativePath = sinon
    .stub(vscode.workspace, "asRelativePath")
    .callsFake((resource: vscode.Uri | string) =>
      path.relative(
        root,
        typeof resource === "string" ? resource : resource.fsPath,
      ),
    );
  return {
    restore(): void {
      getWorkspaceFolder.restore();
      asRelativePath.restore();
    },
  };
}

/** Every suite disposes what it registered the same way, in `teardown`. */
export function disposeRegistered(disposables: vscode.Disposable[]): void {
  for (const disposable of disposables.splice(0)) {
    disposable.dispose();
  }
}

/** A fresh token for a run request, as the UI would hand the controller. */
export function freshToken(): vscode.CancellationToken {
  return new vscode.CancellationTokenSource().token;
}

/**
 * A controller factory for one suite: every call registers a fresh Test
 * Explorer controller with a `idPrefix`-numbered id and records its
 * disposables in `subscriptions`, exactly as an activation would.
 */
export function controllerFactory(
  subscriptions: vscode.Disposable[],
  idPrefix: string,
  resolveCompiler: () => string,
): (override?: () => string) => vscode.TestController {
  let sequence = 0;
  return (override) => {
    sequence += 1;
    return registerOspreyTestExplorer(
      { subscriptions } as unknown as vscode.ExtensionContext,
      override ?? resolveCompiler,
      `${idPrefix}-${sequence}`,
    );
  };
}
