// Pure .gitignore / .git/info/exclude matcher for workspace discovery (#500).
// Runs without spawning git so read-only navigation stays safe in untrusted workspaces.
import * as fs from "fs";
import * as path from "path";

interface IgnoreRule {
  readonly negated: boolean;
  readonly dirOnly: boolean;
  readonly anchored: boolean;
  readonly regex: RegExp;
}

interface IgnoreCache {
  readonly rules: Map<string, readonly IgnoreRule[]>;
  readonly repoRoots: Map<string, string>;
}

const REGEX_META = /[.+^${}()|[\]\\]/;

function stripTrailingSpaces(line: string): string {
  let end = line.length;
  while (end > 0 && line[end - 1] === " ") {
    let slashes = 0;
    while (end - 2 - slashes >= 0 && line[end - 2 - slashes] === "\\") slashes += 1;
    if (slashes % 2 === 1) break;
    end -= 1;
  }
  return line.slice(0, end);
}

function readCharClass(pattern: string, start: number): [string, number] | undefined {
  let index = start + 1;
  let negate = false;
  if (pattern[index] === "!" || pattern[index] === "^") {
    negate = true;
    index += 1;
  }
  const bodyStart = index;
  while (index < pattern.length) {
    if (pattern[index] === "\\" && index + 1 < pattern.length) index += 2;
    else if (pattern[index] === "]" && index > bodyStart) {
      const inner = pattern.slice(bodyStart, index).replace(/\//g, "");
      return [`[${negate ? "^" : ""}${inner}]`, index + 1];
    } else index += 1;
  }
  return undefined;
}

function globToken(pattern: string, index: number): [string, number] {
  if (pattern.startsWith("**/", index) && (index === 0 || pattern[index - 1] === "/")) return ["(?:.+/)?", index + 3];
  if (pattern.startsWith("/**", index) && index + 3 === pattern.length) return ["/.*", index + 3];
  if (pattern.startsWith("/**/", index)) return ["(?:/|/.+/)", index + 4];
  if (pattern.startsWith("**", index)) return [".*", index + 2];
  const ch = pattern[index]!;
  if (ch === "*") return ["[^/]*", index + 1];
  if (ch === "?") return ["[^/]", index + 1];
  if (ch === "\\" && index + 1 < pattern.length) return [escapeMeta(pattern[index + 1]!), index + 2];
  if (ch === "[") return readCharClass(pattern, index) ?? ["\\[", index + 1];
  return [escapeMeta(ch), index + 1];
}

function escapeMeta(ch: string): string {
  return REGEX_META.test(ch) ? `\\${ch}` : ch;
}

function globToRegExp(pattern: string): RegExp {
  let body = "";
  let index = 0;
  while (index < pattern.length) {
    const [token, next] = globToken(pattern, index);
    body += token;
    index = next;
  }
  return new RegExp(`^${body}$`);
}

function parseRule(rawLine: string): IgnoreRule | undefined {
  let line = stripTrailingSpaces(rawLine.replace(/\r$/, ""));
  if (line === "" || line.startsWith("#")) return undefined;
  const negated = line.startsWith("!");
  if (negated) line = line.slice(1);
  const dirOnly = line.endsWith("/") && !line.endsWith("\\/");
  if (dirOnly) line = line.slice(0, -1);
  if (line === "") return undefined;
  const anchored = line.includes("/");
  if (line.startsWith("/")) line = line.slice(1);
  return { negated, dirOnly, anchored, regex: globToRegExp(line) };
}

function parseIgnoreFile(filePath: string): IgnoreRule[] {
  try {
    return fs.readFileSync(filePath, "utf8")
      .split("\n")
      .map(parseRule)
      .filter((rule): rule is IgnoreRule => rule !== undefined);
  } catch {
    return [];
  }
}

function gitInfoExcludePath(repoRoot: string): string | undefined {
  const dotGit = path.join(repoRoot, ".git");
  try {
    if (fs.statSync(dotGit).isDirectory()) return path.join(dotGit, "info", "exclude");
    const match = /^gitdir:\s*(.+)\s*$/m.exec(fs.readFileSync(dotGit, "utf8"));
    return match?.[1] ? path.resolve(repoRoot, match[1], "info", "exclude") : undefined;
  } catch {
    return undefined;
  }
}

function findRepoRoot(startDir: string, cache: IgnoreCache): string {
  const resolved = path.resolve(startDir);
  const cached = cache.repoRoots.get(resolved);
  if (cached !== undefined) return cached;
  let dir = resolved;
  while (true) {
    if (fs.existsSync(path.join(dir, ".git"))) {
      cache.repoRoots.set(resolved, dir);
      return dir;
    }
    const parent = path.dirname(dir);
    if (parent === dir) {
      cache.repoRoots.set(resolved, resolved);
      return resolved;
    }
    dir = parent;
  }
}

function rulesForDir(dir: string, repoRoot: string, cache: IgnoreCache): readonly IgnoreRule[] {
  const key = `${repoRoot}\0${dir}`;
  const cached = cache.rules.get(key);
  if (cached !== undefined) return cached;
  const excludePath = dir === repoRoot ? gitInfoExcludePath(repoRoot) : undefined;
  const rules = [
    ...(excludePath ? parseIgnoreFile(excludePath) : []),
    ...parseIgnoreFile(path.join(dir, ".gitignore")),
  ];
  cache.rules.set(key, rules);
  return rules;
}

function posixRelative(from: string, to: string): string {
  return path.relative(from, to).split(path.sep).join("/");
}

function directoryChain(ancestor: string, descendant: string): string[] {
  const rel = posixRelative(ancestor, descendant);
  if (rel === "") return [ancestor];
  if (rel.startsWith("..") || path.isAbsolute(rel)) return [descendant];
  const chain = [ancestor];
  let current = ancestor;
  for (const segment of rel.split("/")) {
    current = path.join(current, segment);
    chain.push(current);
  }
  return chain;
}

function isEntryIgnored(entryPath: string, isDir: boolean, repoRoot: string, cache: IgnoreCache): boolean {
  const name = path.basename(entryPath);
  let ignored = false;
  for (const dir of directoryChain(repoRoot, path.dirname(entryPath))) {
    const rel = posixRelative(dir, entryPath);
    for (const rule of rulesForDir(dir, repoRoot, cache)) {
      if (rule.dirOnly && !isDir) continue;
      if (rule.regex.test(rule.anchored ? rel : name)) ignored = !rule.negated;
    }
  }
  return ignored;
}

function isPathIgnored(filePath: string, workspaceRoot: string, cache: IgnoreCache): boolean {
  const resolvedRoot = path.resolve(workspaceRoot);
  const resolvedFile = path.resolve(filePath);
  const rel = posixRelative(resolvedRoot, resolvedFile);
  if (rel === "" || rel.startsWith("..") || path.isAbsolute(rel)) return false;
  const repoRoot = findRepoRoot(resolvedRoot, cache);
  const segments = rel.split("/");
  let current = resolvedRoot;
  for (let i = 0; i < segments.length - 1; i += 1) {
    current = path.join(current, segments[i]!);
    if (isEntryIgnored(current, true, repoRoot, cache)) return true;
  }
  return isEntryIgnored(resolvedFile, false, repoRoot, cache);
}

/** Drop paths matched by `.gitignore` or `.git/info/exclude` beneath each path's workspace folder. */
export function filterGitignored(
  files: readonly string[],
  workspaceRootFor: (file: string) => string | undefined,
): string[] {
  const cache: IgnoreCache = { rules: new Map(), repoRoots: new Map() };
  return files.filter((file) => {
    const root = workspaceRootFor(file);
    return root === undefined || !isPathIgnored(file, root, cache);
  });
}
