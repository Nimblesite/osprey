// C numbers and records by value, in the INSTALLED VSIX: the editor accepts the right widths and explains a
// field that C has no value for, and the bundled compiler gets each number back from real C code.
// [FFI-NUMERIC-WIDTH] [FFI-STRUCT-VALUE]
//
// C's own `div` and `lldiv` answer two numbers in one record. Declared one width off, the first number
// swallows the second, on every platform: that is how these tests show that they can fail.

import * as assert from "assert";
import { spawnSync } from "child_process";
import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";
import { closeEditors, diagnostics, openSource, rangeOf, replace, save, waitFor } from "./editor";

interface Flavor {
  name: string;
  source: string;
  /** The second field of the 32-bit record, up to its type. */
  field: string;
}

const DEFAULT: Flavor = {
  name: "ffi/division.test.osp",
  field: "small: ",
  source: `type Division = { quot: int32, small: int32 }
type LongDivision = { quot: int, rem: int }
extern fn div(numer: int32, denom: int32) -> Division ![]
extern fn lldiv(numer: int, denom: int) -> LongDivision ![]
fn divides() = {
    let near = div(numer: -7, denom: 2)
    let least = div(numer: -2147483648, denom: 10)
    let far = lldiv(numer: -4294967297, denom: 2)
    checkAll("C returns both fields", [
        near.quot == -3, near.small == -1,
        least.quot == -214748364, least.small == -8,
        far.quot == -2147483648, far.rem == -1
    ])
}
test("C divides by value", divides)
`,
};

const ML: Flavor = {
  name: "ffi/division.test.ospml",
  field: "small : ",
  source: `type Division =
    quot : int32
    small : int32

type LongDivision =
    quot : int
    rem : int

extern div (numer : int32) (denom : int32) -> Division ![]
extern lldiv (numer : int) (denom : int) -> LongDivision ![]

divides () =
    near = div (-7) 2
    least = div (-2147483648) 10
    far = lldiv (-4294967297) 2
    checkAll ("C returns both fields", [
        near.quot == -3, near.small == -1,
        least.quot == -214748364, least.small == -8,
        far.quot == -2147483648, far.rem == -1
    ])

test "C divides by value" divides
`,
};

const REFUSED =
  "Extern `div` cannot pass or return record `Division` by value because field `small` has type `string`, which is not a C value field. " +
  "Use fixed-width numbers, `bool`, `Ptr`, or C-layout records, or pass `Ptr`.";

/** The compiler inside the installed extension, never one on PATH. */
function bundledCompiler(): string {
  const extension = vscode.extensions.getExtension("nimblesite.osprey");
  assert.ok(extension, "Osprey must be installed from the VSIX");
  const executable = process.platform === "win32" ? "osprey.exe" : "osprey";
  return path.join(extension.extensionPath, "bin", `${process.platform}-${process.arch}`, executable);
}

/** Run the tests of `file` with the bundled compiler: its exit code and its TAP lines. */
function runTests(file: string, memory: string): { status: number | null; cases: string[] } {
  const ran = spawnSync(bundledCompiler(), ["test", file, `--memory=${memory}`], { encoding: "utf8", timeout: 25000 });
  assert.strictEqual(ran.error, undefined, String(ran.error));
  return { status: ran.status, cases: ran.stdout.split(/\r?\n/).filter((line) => /^(not )?ok /.test(line)) };
}

function repositoryFile(...parts: string[]): string {
  const extension = process.env.OSPREY_VSIX_SOURCE_EXTENSION;
  assert.ok(extension, "Installed VSIX runner must name the source checkout");
  return fs.readFileSync(path.join(extension, "..", "..", "osprey", ...parts), "utf8");
}

async function hoverAt(document: vscode.TextDocument, name: string): Promise<string> {
  const position = rangeOf(document, name).start;
  const hovers = await waitFor(
    async () => vscode.commands.executeCommand<vscode.Hover[]>("vscode.executeHoverProvider", document.uri, position),
    (found) => found.length > 0,
    `a hover on ${name}`,
  );
  return hovers.flatMap((hover) => hover.contents).map((part) => (typeof part === "string" ? part : part.value)).join("\n");
}

suite("Installed VSIX: C numbers and records by value", () => {
  teardown(closeEditors);

  for (const { name, source, field } of [DEFAULT, ML]) {
    test(`${name}: C's answers arrive whole, and a field one width off is caught`, async () => {
      const editor = await openSource(name, source);
      await diagnostics(editor.document, []);
      for (const memory of ["gc", "arc"])
        assert.deepStrictEqual(runTests(editor.document.fileName, memory), { status: 0, cases: ["ok 1 - C divides by value"] });
      await replace(editor, `${field}int32`, `${field}int`);
      await save(editor.document);
      const widened = runTests(editor.document.fileName, "arc");
      assert.deepStrictEqual(widened.cases, ["not ok 1 - C divides by value"]);
      assert.notStrictEqual(widened.status, 0);
    });

    test(`${name}: a field that C has no value for is refused in the editor, until it is a number again`, async () => {
      const editor = await openSource(name, source);
      await diagnostics(editor.document, []);
      await replace(editor, `${field}int32`, `${field}string`);
      const refused = await waitFor(
        () => vscode.languages.getDiagnostics(editor.document.uri),
        (found) => found.some((each) => each.message === REFUSED),
        "the refusal of the record",
      );
      assert.ok(refused.every((each) => each.severity === vscode.DiagnosticSeverity.Error));
      await replace(editor, `${field}string`, `${field}int32`);
      await diagnostics(editor.document, []);
    });
  }

  for (const flavor of ["osp", "ospml"])
    test(`the SQLite program in .${flavor} keeps C's int at 32 bits, sign and all`, async () => {
      const source = repositoryFile("tests", "regressions", "db", `database_effect.test.${flavor}`);
      const editor = await openSource(`ffi/database_effect.test.${flavor}`, source);
      await diagnostics(editor.document, []);
      assert.match(await hoverAt(editor.document, "sqlite3_column_int"), /int32\b.*\bint32\b/s);
      for (const memory of ["gc", "arc"])
        assert.deepStrictEqual(runTests(editor.document.fileName, memory), {
          status: 0,
          cases: [
            "ok 1 - Database capability binds, queries, and closes through its handler",
            "ok 2 - SQLite FFI binds and reads a typed row",
          ],
        });
    });
});
