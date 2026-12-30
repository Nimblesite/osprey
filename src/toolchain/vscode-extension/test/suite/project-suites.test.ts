// Project suites in the Test Explorer ([TESTING-PROJECT-SUITE], [TESTING-VSCODE]):
// a workspace with no `*.test.osp` file at all (#442), each suite labelled with
// its project's name and never with its manifest's file name (#502).

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import * as vscode from "vscode";
import {
  manifestOwnsSource,
  readManifest,
} from "../../client/src/module-projects";
import { executeRunRequest } from "../../client/src/test-explorer";
import {
  fileItems,
  makeDiscovery,
  PROJECT_SUITE_GLOB,
} from "../../client/src/test-explorer-items";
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
  {
    folder: "scripts/hunt/tests",
    name: 'name = "hunt-tests" # shown',
    label: "hunt-tests",
  },
  {
    folder: "scripts/hunt/tests/deep",
    name: "name = 'literal # name'",
    label: "literal # name",
  },
  { folder: "web/tests", name: 'name = "web-tests"', label: "web-tests" },
  { folder: "core/tests", name: "", label: "tests" },
  { folder: "core/blank", name: 'name = ""', label: "blank" },
] as const;

const manifestText = (name: string) =>
  `[project]\n${name}\nsource_roots = ["src"]\ndefault_namespace = "app"\nentry = "src/main.osp"\n`;
const caseText = (folder: string) =>
  `namespace app;\n\ntest("${folder}: passes", fn() => expect(1, 1))\n`;

suite("Project suites in the Test Explorer", () => {
  const compiler = resolveBuiltOsprey();
  let fixtures: FixtureDir;
  let workspace: { restore(): void };
  const disposables: vscode.Disposable[] = [];
  const newController = controllerFactory(
    disposables,
    "ospreyTests-projects",
    () => compiler ?? "osprey",
  );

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
  function discovering(
    osprey: string,
    manifests: readonly vscode.Uri[],
    files: readonly vscode.Uri[],
  ) {
    const controller = newController();
    const found = (glob: string) =>
      Promise.resolve([...(glob === PROJECT_SUITE_GLOB ? manifests : files)]);
    return {
      controller,
      discovery: makeDiscovery(controller, () => osprey, found),
    };
  }

  /** The folders above `item`, outermost first, then its own label. */
  const trail = (item: vscode.TestItem): string[] =>
    item.parent === undefined
      ? [item.label]
      : [...trail(item.parent), item.label];

  const suiteOf = (controller: vscode.TestController, manifest: vscode.Uri) =>
    present(
      fileItems(controller.items).find(
        (item) => item.id === fileTestId(manifest.toString()),
      ),
      manifest.fsPath,
    );

  test("a workspace with only project suites lists and runs every one under its project's name", async function () {
    const osprey = requireCompiler(this, compiler, 120000);
    const manifests = writeSuites();
    const { controller, discovery } = discovering(osprey, manifests, []);
    await discovery.rescan();
    assert.strictEqual(
      fileItems(controller.items).length,
      SUITES.length,
      "one item per suite, nothing else",
    );
    for (const [index, { folder, label }] of SUITES.entries()) {
      const manifest = present(manifests[index], folder);
      const item = suiteOf(controller, manifest);
      assert.strictEqual(item.error, undefined, folder);
      assert.deepStrictEqual(trail(item), [...folder.split("/"), label]);
      assert.strictEqual(
        item.uri?.fsPath,
        manifest.fsPath,
        "the suite still opens its manifest",
      );
      const cases = [...item.children].map(([, leaf]) => [
        leaf.label,
        leaf.uri?.fsPath,
        leaf.range?.start.line,
      ]);
      const main = path.join(path.dirname(manifest.fsPath), "src", "main.osp");
      assert.deepStrictEqual(cases, [[`${folder}: passes`, main, 2]]);
    }
    const sink = new RecordingSink();
    const everything = new vscode.TestRunRequest();
    await executeRunRequest(
      controller,
      everything,
      sink,
      freshToken(),
      () => osprey,
      PLAIN_RUN,
    );
    const expected = SUITES.map(({ folder }, index) =>
      leafTestId(
        present(manifests[index], folder).toString(),
        `${folder}: passes`,
      ),
    );
    assert.deepStrictEqual(
      sink
        .ofKind("passed")
        .map((event) => event.id)
        .sort(),
      expected.sort(),
      sink.output,
    );
    assert.strictEqual(
      sink.ofKind("failed").length + sink.ofKind("errored").length,
      0,
      sink.output,
    );
  });

  test("a renamed project renames its suite, beside a test file in the same folder", async function () {
    const osprey = requireCompiler(this, compiler, 120000);
    fixtures.write("kit/src/main.osp", caseText("kit"));
    const manifest = fixtures.write(
      "kit/osprey.toml",
      manifestText('name = "first"'),
    );
    const file = fixtures.write("kit/pass.test.osp", PASS_FIXTURE);
    const { controller, discovery } = discovering(osprey, [manifest], [file]);
    const labels = () =>
      fileItems(controller.items)
        .map((item) => item.label)
        .sort();
    await discovery.rescan();
    assert.deepStrictEqual(labels(), ["first", "pass.test.osp"]);
    const before = suiteOf(controller, manifest);
    for (const [name, label] of [
      ['name = "second"', "second"],
      ["", "kit"],
      ["name = 'third'", "third"],
    ] as const) {
      fs.writeFileSync(manifest.fsPath, manifestText(name));
      await discovery.changed(manifest);
      assert.deepStrictEqual(labels(), [label, "pass.test.osp"].sort());
      assert.strictEqual(
        suiteOf(controller, manifest),
        before,
        "the same item, relabelled",
      );
    }
  });

  test("project-suite *.test.* helpers never appear or run as separate suites (#680)", async function () {
    const osprey = requireCompiler(this, compiler, 120000);
    // Talon-shaped project suite: entry + three *.test.ospml helpers inside source_roots = [".", "../domain"].
    fixtures.write(
      "talon/backend/domain/money.ospml",
      "namespace bank\nmodule Money\n    export twice n = satAdd n n\n",
    );
    const talonManifest = fixtures.write(
      "talon/backend/test/osprey.toml",
      '[project]\nname = "talon-bank-tests"\nsource_roots = [".", "../domain"]\ndefault_namespace = "bank"\nentry = "main.ospml"\n',
    );
    const helpers = [
      fixtures.write(
        "talon/backend/test/accounts.test.ospml",
        "namespace bank\nmodule AccountCases\n    export check () = expect (Money::twice 2) 4\n",
      ),
      fixtures.write(
        "talon/backend/test/json.test.ospml",
        "namespace bank\nmodule JsonCases\n    export check () = expect (Money::twice 3) 6\n",
      ),
      fixtures.write(
        "talon/backend/test/money.test.ospml",
        "namespace bank\nmodule MoneyCases\n    export check () = expect (Money::twice 4) 8\n",
      ),
    ];
    fixtures.write(
      "talon/backend/test/main.ospml",
      [
        "namespace bank",
        'test "accounts helper" AccountCases::check',
        'test "json helper" JsonCases::check',
        'test "money helper" MoneyCases::check',
        "",
      ].join("\n"),
    );
    // CleanArch-shaped project suite with file-listed source_roots.
    fixtures.write(
      "cleanarch/src/domain.osp",
      "namespace todo;\nmodule Domain { export fn ok() = 1 }\n",
    );
    const cleanManifest = fixtures.write(
      "cleanarch/test/osprey.toml",
      '[project]\nname = "cleanarch-todo-tests"\nsource_roots = ["cases", "../src/domain.osp"]\ndefault_namespace = "todo"\nentry = "cases/main.osp"\n',
    );
    fixtures.write(
      "cleanarch/test/cases/main.osp",
      'namespace todo;\ntest("cleanarch: domain ok", fn() => expect(Domain::ok(), 1))\n',
    );
    // Standalone file suite in the same mixed workspace.
    const standalone = fixtures.write("standalone.test.osp", PASS_FIXTURE);

    const { controller, discovery } = discovering(
      osprey,
      [talonManifest, cleanManifest],
      [...helpers, standalone],
    );
    await discovery.rescan();

    // Only the two project suites and the standalone file join the tree — never the three helpers.
    assert.deepStrictEqual(
      fileItems(controller.items)
        .map((item) => item.label)
        .sort(),
      ["cleanarch-todo-tests", "standalone.test.osp", "talon-bank-tests"],
    );
    const talon = suiteOf(controller, talonManifest);
    assert.strictEqual(talon.children.size, 3);
    assert.strictEqual(suiteOf(controller, cleanManifest).children.size, 1);

    // Run All executes every case once with zero helper runs and zero entry-only diagnostics.
    const allSink = new RecordingSink();
    await executeRunRequest(
      controller,
      new vscode.TestRunRequest(),
      allSink,
      freshToken(),
      () => osprey,
      PLAIN_RUN,
    );
    const expectedAll = [
      leafTestId(talonManifest.toString(), "accounts helper"),
      leafTestId(talonManifest.toString(), "json helper"),
      leafTestId(talonManifest.toString(), "money helper"),
      leafTestId(cleanManifest.toString(), "cleanarch: domain ok"),
      leafTestId(standalone.toString(), "addition works"),
      leafTestId(standalone.toString(), "zero identity"),
    ].sort();
    assert.deepStrictEqual(
      allSink
        .ofKind("passed")
        .map((event) => event.id)
        .sort(),
      expectedAll,
      allSink.output,
    );
    assert.strictEqual(
      allSink.ofKind("failed").length + allSink.ofKind("errored").length,
      0,
      allSink.output,
    );
    assert.ok(
      !allSink.output.includes("only allowed in the entry source"),
      allSink.output,
    );

    // Selecting one Talon case runs only that case through the owning manifest.
    const selected = present(
      talon.children.get(leafTestId(talonManifest.toString(), "json helper")),
      "json helper",
    );
    const oneSink = new RecordingSink();
    await executeRunRequest(
      controller,
      new vscode.TestRunRequest([selected]),
      oneSink,
      freshToken(),
      () => osprey,
      PLAIN_RUN,
    );
    assert.deepStrictEqual(
      oneSink.ofKind("passed").map((event) => event.id),
      [selected.id],
      oneSink.output,
    );
    assert.strictEqual(
      oneSink.ofKind("failed").length + oneSink.ofKind("errored").length,
      0,
      oneSink.output,
    );

    // Editing a helper re-lists the owning project suite without re-adding the helper as a suite.
    await discovery.changed(present(helpers[0], "accounts helper"));
    assert.deepStrictEqual(
      fileItems(controller.items)
        .map((item) => item.label)
        .sort(),
      ["cleanarch-todo-tests", "standalone.test.osp", "talon-bank-tests"],
    );
  });

  test("manifestOwnsSource separates project-suite sources from standalone file suites", () => {
    const root = fixtures.path;
    const withEntry = readManifest(
      '[project]\nsource_roots = ["src", "helpers/one.ospml"]\nentry = "main.ospml"\n',
    );
    assert.strictEqual(
      manifestOwnsSource(
        root,
        withEntry,
        path.join(root, "src", "a.test.ospml"),
      ),
      true,
    );
    assert.strictEqual(
      manifestOwnsSource(
        root,
        withEntry,
        path.join(root, "helpers", "one.ospml"),
      ),
      true,
    );
    assert.strictEqual(
      manifestOwnsSource(root, withEntry, path.join(root, "main.ospml")),
      true,
    );
    assert.strictEqual(
      manifestOwnsSource(
        root,
        withEntry,
        path.join(root, "outside.test.ospml"),
      ),
      false,
    );
    const noEntry = readManifest('[project]\nsource_roots = ["."]\n');
    assert.strictEqual(
      manifestOwnsSource(root, noEntry, path.join(root, "a.test.osp")),
      false,
    );
    const defaultDot = readManifest('[project]\nentry = "main.osp"\n');
    assert.strictEqual(
      manifestOwnsSource(root, defaultDot, path.join(root, "helper.test.osp")),
      true,
    );
    fs.mkdirSync(path.join(root, "src"), { recursive: true });
    assert.strictEqual(
      manifestOwnsSource(
        root,
        defaultDot,
        path.join(root, "src", "helper.test.osp"),
      ),
      true,
    );
    assert.strictEqual(
      manifestOwnsSource(root, defaultDot, path.join(root, "helper.test.osp")),
      false,
    );
  });

  test("a manifest summary reads both string forms, with comments and quotes inside them", () => {
    const text = [
      "[package]",
      "name = '@acme/kit' # it's 'quoted'",
      "summary = \"a # b, 'c'\" # note",
      "[project]",
      "name = 'kit = \"one\"'",
      "'entry' = 'src/main.osp'",
      "source_roots = ['src', \"../lib\"] # 'old'",
      "[dependencies]",
      "'@osprey/json' = { epoch = 1, min_release = '0.1.0' }",
      '"@osprey/xml" = { epoch = 1 }',
    ].join("\n");
    const read = readManifest(text);
    assert.strictEqual(read.packageName, "@acme/kit");
    assert.strictEqual(read.summary, "a # b, 'c'");
    assert.strictEqual(read.projectName, 'kit = "one"');
    assert.strictEqual(read.entry, "src/main.osp");
    assert.deepStrictEqual(read.sourceRoots, ["src", "../lib"]);
    assert.deepStrictEqual(read.dependencies, ["@osprey/json", "@osprey/xml"]);
    assert.deepStrictEqual(read.constraints, {
      "@osprey/json": "epoch 1, release 0.1.0 or later",
      "@osprey/xml": "epoch 1",
    });
    assert.strictEqual(
      readManifest("[project]\nname = kit\n").projectName,
      undefined,
      "a bare word is no name",
    );

    // An array may span lines, with comments (holding quotes and brackets) and a trailing comma (#598).
    const spread = readManifest(
      [
        "[project]",
        "source_roots = [",
        '  "src", # the app\'s "main" [code]',
        "  'lib',",
        "",
        "]",
        'entry = "src/main.osp"',
        "[dependencies]",
        '"@osprey/json" = { epoch = 2, min_release = 3 }',
      ].join("\n"),
    );
    assert.deepStrictEqual(spread.sourceRoots, ["src", "lib"]);
    assert.strictEqual(
      spread.entry,
      "src/main.osp",
      "the key after the array still reads",
    );
    assert.deepStrictEqual(spread.dependencies, ["@osprey/json"]);
    assert.strictEqual(
      manifestOwnsSource(
        fixtures.path,
        spread,
        path.join(fixtures.path, "lib", "x.test.osp"),
      ),
      true,
    );
  });
});
