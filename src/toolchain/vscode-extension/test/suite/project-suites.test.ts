// Project suites in the Test Explorer ([TESTING-PROJECT-SUITE], [TESTING-VSCODE]):
// a workspace with no `*.test.osp` file at all (#442), each suite labelled with
// its project's name and never with its manifest's file name (#502).

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";
import { readManifest } from "../../client/src/module-projects";
import { executeRunRequest } from "../../client/src/test-explorer";
import { fileItems, makeDiscovery, PROJECT_SUITE_GLOB } from "../../client/src/test-explorer-items";
import { fileTestId, leafTestId } from "../../client/src/test-explorer-parse";
import { PLAIN_RUN } from "../../client/src/test-explorer-runs";
import { present, resolveBuiltOsprey } from "./osprey-test-env";
import {
  controllerFactory,
  disposeRegistered,
  freshToken,
  makeFixtureDir,
  PASS_FIXTURE,
  RecordingSink,
  requireCompiler,
  stubFixtureWorkspace,
  type FixtureDir,
} from "./test-explorer-harness";

/** Each suite's folder, its manifest's name line and the label it must carry. */
const SUITES = [
  { folder: "scripts/hunt/tests", name: 'name = "hunt-tests" # shown', label: "hunt-tests" },
  { folder: "scripts/hunt/tests/deep", name: "name = 'literal # name'", label: "literal # name" },
  { folder: "web/tests", name: 'name = "web-tests"', label: "web-tests" },
  { folder: "core/tests", name: "", label: "tests" },
  { folder: "core/blank", name: 'name = ""', label: "blank" },
] as const;

const manifestText = (name: string) =>
  `[project]\n${name}\nsource_roots = ["src"]\ndefault_namespace = "app"\nentry = "src/main.osp"\n`;
const caseText = (folder: string) => `namespace app;\n\ntest("${folder}: passes", fn() => expect(1, 1))\n`;

suite("Project suites in the Test Explorer", () => {
  const compiler = resolveBuiltOsprey();
  let fixtures: FixtureDir;
  let workspace: { restore(): void };
  const disposables: vscode.Disposable[] = [];
  const newController = controllerFactory(disposables, "ospreyTests-projects", () => compiler ?? "osprey");

  setup(() => {
    fixtures = makeFixtureDir("osprey-project-suites-");
    workspace = stubFixtureWorkspace(fixtures.path);
  });
  teardown(() => {
    workspace.restore();
    disposeRegistered(disposables);
    fixtures.remove();
  });

  /** Write every suite of `SUITES`; their manifests, in order. */
  const writeSuites = () =>
    SUITES.map(({ folder, name }) => {
      fixtures.write(`${folder}/src/main.osp`, caseText(folder));
      return fixtures.write(`${folder}/osprey.toml`, manifestText(name));
    });

  /** Discovery over exactly `manifests` and `files`, with its controller. */
  function discovering(osprey: string, manifests: readonly vscode.Uri[], files: readonly vscode.Uri[]) {
    const controller = newController();
    const found = (glob: string) => Promise.resolve([...(glob === PROJECT_SUITE_GLOB ? manifests : files)]);
    return { controller, discovery: makeDiscovery(controller, () => osprey, found) };
  }

  /** The folders above `item`, outermost first, then its own label. */
  const trail = (item: vscode.TestItem): string[] =>
    item.parent === undefined ? [item.label] : [...trail(item.parent), item.label];

  const suiteOf = (controller: vscode.TestController, manifest: vscode.Uri) =>
    present(fileItems(controller.items).find((item) => item.id === fileTestId(manifest.toString())), manifest.fsPath);

  test("a workspace with only project suites lists and runs every one under its project's name", async function () {
    const osprey = requireCompiler(this, compiler, 120000);
    const manifests = writeSuites();
    const { controller, discovery } = discovering(osprey, manifests, []);
    await discovery.rescan();
    assert.strictEqual(fileItems(controller.items).length, SUITES.length, "one item per suite, nothing else");
    for (const [index, { folder, label }] of SUITES.entries()) {
      const manifest = present(manifests[index], folder);
      const item = suiteOf(controller, manifest);
      assert.strictEqual(item.error, undefined, folder);
      assert.deepStrictEqual(trail(item), [...folder.split("/"), label]);
      assert.strictEqual(item.uri?.fsPath, manifest.fsPath, "the suite still opens its manifest");
      const cases = [...item.children].map(([, leaf]) => [leaf.label, leaf.uri?.fsPath, leaf.range?.start.line]);
      const main = path.join(path.dirname(manifest.fsPath), "src", "main.osp");
      assert.deepStrictEqual(cases, [[`${folder}: passes`, main, 2]]);
    }
    const sink = new RecordingSink();
    const everything = new vscode.TestRunRequest();
    await executeRunRequest(controller, everything, sink, freshToken(), () => osprey, PLAIN_RUN);
    const expected = SUITES.map(({ folder }, index) =>
      leafTestId(present(manifests[index], folder).toString(), `${folder}: passes`));
    assert.deepStrictEqual(sink.ofKind("passed").map((event) => event.id).sort(), expected.sort(), sink.output);
    assert.strictEqual(sink.ofKind("failed").length + sink.ofKind("errored").length, 0, sink.output);
  });

  test("a renamed project renames its suite, beside a test file in the same folder", async function () {
    const osprey = requireCompiler(this, compiler, 120000);
    fixtures.write("kit/src/main.osp", caseText("kit"));
    const manifest = fixtures.write("kit/osprey.toml", manifestText('name = "first"'));
    const file = fixtures.write("kit/pass.test.osp", PASS_FIXTURE);
    const { controller, discovery } = discovering(osprey, [manifest], [file]);
    const labels = () => fileItems(controller.items).map((item) => item.label).sort();
    await discovery.rescan();
    assert.deepStrictEqual(labels(), ["first", "pass.test.osp"]);
    const before = suiteOf(controller, manifest);
    for (const [name, label] of [['name = "second"', "second"], ["", "kit"], ["name = 'third'", "third"]] as const) {
      fs.writeFileSync(manifest.fsPath, manifestText(name));
      await discovery.changed(manifest);
      assert.deepStrictEqual(labels(), [label, "pass.test.osp"].sort());
      assert.strictEqual(suiteOf(controller, manifest), before, "the same item, relabelled");
    }
  });

  test("a manifest summary reads both string forms, with comments and quotes inside them", () => {
    const text = [
      "[package]", "name = '@acme/kit' # it's 'quoted'", 'summary = "a # b, \'c\'" # note',
      "[project]", "name = 'kit = \"one\"'", "'entry' = 'src/main.osp'", "source_roots = ['src', \"../lib\"] # 'old'",
      "[dependencies]", "'@osprey/json' = { epoch = 1, min_release = '0.1.0' }", '"@osprey/xml" = { epoch = 1 }',
    ].join("\n");
    const read = readManifest(text);
    assert.strictEqual(read.packageName, "@acme/kit");
    assert.strictEqual(read.summary, "a # b, 'c'");
    assert.strictEqual(read.projectName, 'kit = "one"');
    assert.strictEqual(read.entry, "src/main.osp");
    assert.deepStrictEqual(read.sourceRoots, ["src", "../lib"]);
    assert.deepStrictEqual(read.dependencies, ["@osprey/json", "@osprey/xml"]);
    assert.strictEqual(readManifest("[project]\nname = kit\n").projectName, undefined, "a bare word is no name");
  });
});
