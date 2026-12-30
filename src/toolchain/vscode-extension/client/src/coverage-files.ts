// Which file each `--coverage-json` entry covers ([TESTING-COVERAGE-VSCODE]),
// and how a source the compiler names is spelled in the editor.

import { realpathSync } from "fs";
import * as path from "path";

/**
 * `file` (absolute, or relative to `dir`) as the editor spells it. The compiler
 * names a project's sources by their canonical path, so one under `dir`'s
 * canonical path is rewritten under `dir` as given (macOS's `/var` is
 * `/private/var`), keeping it the same document the editor has open.
 */
export function editorPath(dir: string, file: string): string {
  const absolute = path.resolve(dir, file);
  let canonical = dir;
  try {
    canonical = realpathSync(dir);
  } catch {
    return absolute;
  }
  const relative = path.relative(canonical, absolute);
  const inside =
    canonical !== dir &&
    !relative.startsWith("..") &&
    !path.isAbsolute(relative);
  return inside ? path.join(dir, relative) : absolute;
}

/**
 * Key each `[TESTING-COVERAGE-JSON]` entry by the absolute path of the file
 * it covers. A file suite reports only itself, so its one entry belongs to the
 * file that ran (`ranPath`). A project suite (`ranPath` is its `osprey.toml`)
 * reports every source it measured under that source's own path
 * ([TESTING-PROJECT-SUITE]); a relative one is resolved against the directory
 * the compiler ran in.
 */
export function coverageFiles<T>(
  ranPath: string,
  cwd: string,
  report: ReadonlyMap<string, T>,
): Map<string, T> {
  const [only] = report.values();
  if (
    report.size === 1 &&
    only !== undefined &&
    path.basename(ranPath) !== "osprey.toml"
  ) {
    return new Map([[ranPath, only]]);
  }
  return new Map(
    [...report].map(([file, hits]) => [editorPath(cwd, file), hits]),
  );
}
