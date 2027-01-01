// What the Dependencies rows say of a project file the package client can't read, and of a dependency from a folder (#1051).
import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { clientPackageGraph, projectChildren, type Loaded, type ModuleNode } from "../../client/src/module-explorer";
import type { PackageGraph } from "../../client/src/module-packages";
import { makeProjectDir, present } from "./osprey-test-env";

const NEAR = '[project]\nname = "demo"\n\n[dependencies]\n"@org/a" = { epoch = 1 }\n"@org/near" = { path = "../near" }\n';

/** What the client's refusal `reason` becomes. */
const refused = (reason: string) => clientPackageGraph({ run: async () => ({ status: 1, lines: [reason] }) as never })("/p");

suite("Module Explorer dependencies [EDITOR-MODULE-EXPLORER]", () => {
  let root = "";
  setup(() => { root = makeProjectDir("osprey-dependencies-", { "osprey.toml": NEAR }); });
  teardown(() => fs.rmSync(root, { recursive: true, force: true }));

  /** The Dependencies rows of that project for what the client answered. */
  const rows = (packages: Loaded<PackageGraph>): readonly ModuleNode[] => {
    const groups = projectChildren({ id: "q", label: "q", projectRoot: root }, { ok: { sources: [], declarations: [] } }, packages);
    return present(groups[0], "the Dependencies group").children ?? [];
  };
  const unlocked = (direct: readonly string[]) => rows({ ok: { direct, packages: [], findings: ["tree.no-lock"] } });

  test("a project file the client can't read is a plain sentence with its line, and no internal code", async () => {
    assert.deepStrictEqual(await refused("manifest.project.source-roots at 17:1"), {
      error: "The package client can't read line 17 of osprey.toml (project source roots). Select this row to open that line and correct it.", line: 17,
    });
    assert.deepStrictEqual(await refused("manifest.project.missing at 1:1"), {
      error: "osprey.toml has no [project] table. Add one with a name and its source_roots.", line: 1,
    });
    assert.deepStrictEqual(await refused("lock.corrupt"), { error: "The package client could not read this project (lock.corrupt)." });
  });

  test("the row opens the line at fault, and nothing when no line is", () => {
    const [fault] = rows({ error: "line 6 is wrong", line: 6 });
    assert.deepStrictEqual([fault?.label, fault?.description], ["Dependencies unavailable", "line 6 is wrong"]);
    assert.deepStrictEqual(fault?.location, { file: path.join(root, "osprey.toml"), line: 6, column: 0 });
    const [other] = rows({ error: "lock.corrupt" });
    assert.deepStrictEqual([other?.label, other?.location], ["Dependencies unavailable", undefined]);
  });

  test("a dependency that the compiler reads from a folder shows, though the client leaves it out", () => {
    const listed = unlocked(["@org/a"]);
    assert.deepStrictEqual(listed.map((row) => row.label), ["No lock file", "@org/a", "@org/near"]);
    const near = present(listed[2], "the folder's row");
    assert.deepStrictEqual([near.description, near.tooltip, near.icon], ["folder ../near · direct", "Direct dependency\nRead from the folder ../near", "package"]);
    assert.strictEqual(near.packageKey, undefined, "it has no registry page or release to act on");
    assert.deepStrictEqual(unlocked([]).map((row) => row.label), ["@org/near"], "alone it isn't \"No dependencies\", and has nothing to lock");
  });
});
