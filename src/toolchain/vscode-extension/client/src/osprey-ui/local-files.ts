// Implements [LESSONS-FILES]: hosts map application-relative assets only
// after resolving their real location within an explicitly approved root.
import * as fs from "node:fs";
import * as path from "node:path";

/** Whether a relative path climbs out of its root: `..`, or `..` plus a separator. */
const climbs = (relative: string): boolean => relative === ".." || relative.startsWith(`..${path.sep}`);

/** Whether a canonical path is contained by an approved canonical directory. */
export function inside(root: string, candidate: string): boolean {
  const relative = path.relative(root, candidate);
  return relative === "" || (!climbs(relative) && !path.isAbsolute(relative));
}

/** Resolve an application asset to an existing file without accepting URL or traversal syntax. */
function approvedFile(root: string, source: string): string {
  if (source === "" || /[\\:#?\x00-\x1f\x7f]/.test(source) || path.isAbsolute(source)
    || source.split("/").some((part) => part === "" || part === "." || part === "..")) {
    throw new Error("Invalid application asset path");
  }
  const candidate = fs.realpathSync(path.join(root, source));
  if (!inside(root, candidate)) throw new Error("Asset is outside the approved directory");
  if (!fs.statSync(candidate).isFile()) throw new Error("Asset must be a file");
  return candidate;
}

/** Give a host URI mapper only approved canonical files, including when an asset is a symlink. */
export function createAssetResolver(root: string, uri: (file: string) => string): (source: string) => string {
  const canonicalRoot = fs.realpathSync(root);
  if (!fs.statSync(canonicalRoot).isDirectory()) throw new Error("Asset root must be a directory");
  return (source) => uri(approvedFile(canonicalRoot, source));
}
