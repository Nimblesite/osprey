// Tests for mapping a `--coverage-json` report onto the files it covers
// ([TESTING-COVERAGE-VSCODE], [TESTING-PROJECT-SUITE]).

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import { coverageFiles, editorPath } from "../../client/src/coverage-files";

suite("coverageFiles", () => {
  const ran = path.resolve("/work/app/tests/money.test.osp");
  const cwd = path.resolve("/work/app/tests");

  test("a file suite's one entry belongs to the file that ran", () => {
    const files = coverageFiles(ran, cwd, new Map([["money.test.osp", 1]]));
    assert.deepStrictEqual([...files], [[ran, 1]]);
  });

  test("a project suite keys every source by its own absolute path", () => {
    const framework = path.resolve("/work/framework/src/calc.ospml");
    const report = new Map([
      [framework, 2],
      ["main.ospml", 3],
    ]);
    const files = coverageFiles(ran, cwd, report);
    assert.deepStrictEqual(
      [...files],
      [
        [framework, 2],
        [path.join(cwd, "main.ospml"), 3],
      ],
    );
  });

  test("an empty report covers nothing", () => {
    assert.strictEqual(coverageFiles(ran, cwd, new Map()).size, 0);
  });

  test("a source under a symlinked project keeps the project's spelling; others stay absolute", () => {
    const real = fs.mkdtempSync(path.join(os.tmpdir(), "osprey-editor-path-"));
    const link = `${real}-link`;
    fs.symlinkSync(real, link, "dir");
    try {
      const spelled = path.join(link, "src", "main.osp");
      assert.strictEqual(
        editorPath(link, path.join(fs.realpathSync(real), "src", "main.osp")),
        spelled,
      );
      assert.strictEqual(editorPath(link, "src/main.osp"), spelled);
      const outside = path.resolve(os.tmpdir(), "elsewhere.osp");
      assert.strictEqual(editorPath(link, outside), outside);
      assert.strictEqual(
        editorPath(real, "main.osp"),
        path.join(real, "main.osp"),
      );
      const missing = path.join(real, "absent");
      assert.strictEqual(
        editorPath(missing, "main.osp"),
        path.join(missing, "main.osp"),
      );
    } finally {
      fs.rmSync(link, { force: true });
      fs.rmSync(real, { recursive: true, force: true });
    }
  });
});
