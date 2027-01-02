// C numbers and records by value, in the INSTALLED VSIX: the editor accepts every C value field and refuses every
// other, and the bundled compiler gets each number back from real C code. [FFI-NUMERIC-WIDTH] [FFI-STRUCT-VALUE]
//
// C's own `div`, `lldiv`, `conjf`, `conj` and `csqrt` answer two numbers in one record. Every expected answer is worked out
// here, by JavaScript, from a grid that holds both ends of each width. Each field is then declared one width off in
// turn, and the calls that use it have to fail.

import * as assert from "assert";
import { spawnSync } from "child_process";
import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";
import { closeEditors, diagnostics, openSource, rangeOf, replace, save, waitFor } from "./editor";

/** One call as its helper takes it: the arguments for C, then the two answers C has to give. */
type Row = [helper: string, ...numbers: string[]];

interface Flavor {
  extension: string;
  declarations: string;
  call: (row: Row) => string;
  check: (name: string, calls: string[]) => string;
}

const DEFAULT: Flavor = {
  extension: "osp",
  declarations: `type Narrow = { quot: int32, rem: int32 }
type Wide = { most: int, rest: int }
type Single = { re: float32, im: float32 }
type Double = { real: float, imaginary: float }
extern fn div(numer: int32, denom: int32) -> Narrow ![]
extern fn lldiv(numer: int, denom: int) -> Wide ![]
extern fn conjf(z: Single) -> Single ![]
extern fn conj(z: Double) -> Double ![]
extern fn csqrt(z: Double) -> Double ![]
fn narrow(n, d, q, r) = {
    let got = div(numer: n, denom: d)
    got.quot == q && got.rem == r
}
fn wide(n, d, q, r) = {
    let got = lldiv(numer: n, denom: d)
    got.most == q && got.rest == r
}
fn single(a, b, x, y) = {
    let got = conjf(z: Single { re: a, im: b })
    got.re == x && got.im == y
}
fn double(a, b, x, y) = {
    let got = conj(z: Double { real: a, imaginary: b })
    got.real == x && got.imaginary == y
}
fn root(a, b, x, y) = {
    let got = csqrt(z: Double { real: a, imaginary: b })
    got.real == x && got.imaginary == y
}
`,
  call: ([helper, ...numbers]) => {
    const names = ["single", "double", "root"].includes(helper) ? ["a", "b", "x", "y"] : ["n", "d", "q", "r"];
    return `${helper}(${numbers.map((each, at) => `${names[at]}: ${each}`).join(", ")})`;
  },
  check: (name, calls) => `fn ${name}Case() = checkAll("${name}", [\n    ${calls.join(",\n    ")}\n])\ntest("${name}", ${name}Case)\n`,
};

const ML: Flavor = {
  extension: "ospml",
  declarations: `type Narrow =
    quot : int32
    rem : int32

type Wide =
    most : int
    rest : int

type Single =
    re : float32
    im : float32

type Double =
    real : float
    imaginary : float

extern div (numer : int32) (denom : int32) -> Narrow ![]
extern lldiv (numer : int) (denom : int) -> Wide ![]
extern conjf (z : Single) -> Single ![]
extern conj (z : Double) -> Double ![]
extern csqrt (z : Double) -> Double ![]

narrow (n, d, q, r) =
    got = div n d
    got.quot == q && got.rem == r

wide (n, d, q, r) =
    got = lldiv n d
    got.most == q && got.rest == r

single (a, b, x, y) =
    got = conjf (Single(re = a, im = b))
    got.re == x && got.im == y

double (a, b, x, y) =
    got = conj (Double(real = a, imaginary = b))
    got.real == x && got.imaginary == y

root (a, b, x, y) =
    got = csqrt (Double(real = a, imaginary = b))
    got.real == x && got.imaginary == y

`,
  call: ([helper, ...numbers]) => `${helper} (${numbers.join(", ")})`,
  check: (name, calls) => `${name}Case () = checkAll ("${name}", [\n    ${calls.join(",\n    ")}\n])\ntest "${name}" ${name}Case\n\n`,
};

/** Every quotient and remainder of a grid with both ends of a signed width, but the one C leaves undefined. */
function divisions(helper: string, bits: bigint): Row[] {
  const least = -(2n ** (bits - 1n));
  const numerators = [least, least + 1n, -7n, -1n, 0n, 1n, 7n, -least - 1n];
  const denominators = [least, -10n, -2n, -1n, 1n, 2n, 10n, -least - 1n];
  return numerators.flatMap((n) =>
    denominators.filter((d) => n !== least || d !== -1n).map((d): Row => [helper, ...[n, d, n / d, n % d].map(String)]),
  );
}

/** A number as both flavors write a float. */
const written = (each: number): string => (Number.isInteger(each) ? (each || 0).toFixed(1) : String(each));

/** The conjugate of every pair of numbers that both float widths hold exactly. */
function conjugates(helper: string): Row[] {
  const parts = [-1048576, -1.5, -0.25, 0, 0.5, 3.25];
  return parts.flatMap((re) => parts.map((im): Row => [helper, ...[re, im, re, -im].map(written)]));
}

/**
 * Exact square roots: C has to compute with both parts. `conj` hands the real part back as it came, so on x86-64,
 * where each part has a register of its own, one that is declared too narrow returns whole and nobody notices.
 */
function roots(helper: string): Row[] {
  const imaginaries = [-3, -0.5, 0.25, 2];
  return [0.5, 1, 1.5, 4].flatMap((x) => imaginaries.map((y): Row => [helper, ...[x * x - y * y, 2 * x * y, x, y].map(written)]));
}

const GRIDS: Record<string, Row[]> = {
  narrow: divisions("narrow", 32n),
  wide: divisions("wide", 64n),
  single: conjugates("single"),
  double: [...conjugates("double"), ...roots("root")],
};
const CASES = Object.keys(GRIDS);

/** Each field, the type C gives it, a type one width off, and the one case that has to notice. */
const WRONG_WIDTHS: [field: string, right: string, wrong: string, noticedBy: string][] = [
  ["quot", "int32", "int", "narrow"],
  ["rem", "int32", "int", "narrow"],
  ["re", "float32", "float", "single"],
  ["im", "float32", "float", "single"],
  ["real", "float", "float32", "double"],
  ["imaginary", "float", "float32", "double"],
];

/** The 64-bit fields: one width down, the compiler itself sees that the answers don't fit. */
const TOO_NARROW = ["most", "rest"];

const VALUE_FIELDS = ["int8", "int16", "int32", "int", "uint8", "uint16", "uint32", "float16", "float32", "float", "bool", "Ptr"];
const OTHER_FIELDS = ["string", "any", "List<int>", "Map<string, int>", "Result<int, string>", "(int) -> int"];

/** glibc keeps `conjf`, `conj` and `csqrt` in its maths library, which a C program links by name too. */
const LINKED = "// @link(linux): m\n";

const program = ({ declarations, check, call }: Flavor): string =>
  LINKED + declarations + CASES.map((name) => check(name, GRIDS[name].map(call))).join("");

/** The compiler inside the installed extension, never one on PATH. */
function bundledCompiler(): string {
  const extension = vscode.extensions.getExtension("nimblesite.osprey");
  assert.ok(extension, "Osprey must be installed from the VSIX");
  const executable = process.platform === "win32" ? "osprey.exe" : "osprey";
  return path.join(extension.extensionPath, "bin", `${process.platform}-${process.arch}`, executable);
}

/** The TAP line of every test in `file`, run by the bundled compiler. */
function outcomes(file: string, memory: string): string[] {
  const ran = spawnSync(bundledCompiler(), ["test", file, `--memory=${memory}`], { encoding: "utf8", timeout: 25000 });
  assert.strictEqual(ran.error, undefined, String(ran.error));
  const cases = ran.stdout.split(/\r?\n/).filter((line) => /^(not )?ok /.test(line));
  assert.strictEqual(ran.status === 0, cases.length > 0 && cases.every((line) => line.startsWith("ok ")), ran.stdout + ran.stderr);
  return cases;
}

const tap = (names: string[], failing = ""): string[] =>
  names.map((name, at) => `${name === failing ? "not " : ""}ok ${at + 1} - ${name}`);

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

/** Open the grid with `field` declared as `wrong`, edited and saved as a user does it. */
async function withWidth(flavor: Flavor, field: string, right: string, wrong: string): Promise<vscode.TextDocument> {
  const editor = await openSource(`ffi/wrong_${field}.test.${flavor.extension}`, program(flavor));
  const colon = flavor.extension === "osp" ? ": " : " : ";
  await replace(editor, `${field}${colon}${right}`, `${field}${colon}${wrong}`);
  await save(editor.document);
  return editor.document;
}

/** The editor shows exactly one problem: the refusal of `Answer` for its field of type `type`. */
async function assertRefused(document: vscode.TextDocument, type: string): Promise<void> {
  const message = `Extern \`div\` cannot pass or return record \`Answer\` by value because field \`rem\` has type \`${type}\`, which is not a C value field. Use fixed-width numbers, \`bool\`, \`Ptr\`, or C-layout records, or pass \`Ptr\`.`;
  const shown = (): { message: string; severity: vscode.DiagnosticSeverity }[] =>
    vscode.languages.getDiagnostics(document.uri).map((each) => ({ message: each.message, severity: each.severity }));
  const wanted = [{ message, severity: vscode.DiagnosticSeverity.Error }];
  assert.deepStrictEqual(await waitFor(shown, (found) => JSON.stringify(found) === JSON.stringify(wanted), message), wanted);
}

suite("Installed VSIX: C numbers and records by value", () => {
  teardown(closeEditors);

  test("the grids hold every case they name", () => {
    assert.deepStrictEqual(CASES.map((name) => GRIDS[name].length), [63, 63, 36, 52]);
  });

  for (const flavor of [DEFAULT, ML]) {
    const { extension } = flavor;
    for (const memory of ["gc", "arc"])
      test(`.${extension}: 214 answers of C arrive whole under ${memory}`, async () => {
        const { document } = await openSource(`ffi/grid.test.${extension}`, program(flavor));
        await diagnostics(document, []);
        assert.deepStrictEqual(outcomes(document.fileName, memory), tap(CASES));
      });

    for (const [field, right, wrong, noticedBy] of WRONG_WIDTHS)
      test(`.${extension}: \`${field}\` as ${wrong} instead of ${right} fails \`${noticedBy}\` and nothing else`, async () => {
        const document = await withWidth(flavor, field, right, wrong);
        assert.deepStrictEqual(outcomes(document.fileName, "arc"), tap(CASES, noticedBy));
      });

    for (const field of TOO_NARROW)
      test(`.${extension}: \`${field}\` as int32 instead of int is refused in the editor, and no test runs`, async () => {
        const document = await withWidth(flavor, field, "int", "int32");
        const found = await waitFor(() => vscode.languages.getDiagnostics(document.uri), (each) => each.length > 0, "the refusal");
        for (const { message, severity } of found) {
          assert.match(message, /^The literal `-?\d+` does not fit in `int32`\. /);
          assert.strictEqual(severity, vscode.DiagnosticSeverity.Error);
        }
        assert.deepStrictEqual(outcomes(document.fileName, "arc"), []);
      });

    test(`the SQLite program in .${extension} keeps C's int at 32 bits, sign and all`, async () => {
      const source = repositoryFile("tests", "regressions", "db", `database_effect.test.${extension}`);
      const { document } = await openSource(`ffi/database_effect.test.${extension}`, source);
      await diagnostics(document, []);
      assert.match(await hoverAt(document, "sqlite3_column_int"), /int32\b.*\bint32\b/s);
      const names = ["Database capability binds, queries, and closes through its handler", "SQLite FFI binds and reads a typed row"];
      for (const memory of ["gc", "arc"]) assert.deepStrictEqual(outcomes(document.fileName, memory), tap(names));
    });
  }

  test("the editor accepts every C value field and refuses every other, edit by edit", async () => {
    const source = "type Answer = { quot: int32, rem: int32 }\nextern fn div(numer: int32, denom: int32) -> Answer ![]\nprint(\"${div(numer: -7, denom: 2).quot}\")\n";
    const editor = await openSource("ffi/fields.osp", source);
    let current = "int32";
    const declare = async (type: string): Promise<void> => {
      if (type !== current) await replace(editor, `rem: ${current} }`, `rem: ${type} }`);
      current = type;
    };
    for (const [at, type] of VALUE_FIELDS.entries()) {
      const other = OTHER_FIELDS[at % OTHER_FIELDS.length];
      await declare(other);
      await assertRefused(editor.document, other);
      await declare(type);
      await diagnostics(editor.document, []);
    }
  });
});
