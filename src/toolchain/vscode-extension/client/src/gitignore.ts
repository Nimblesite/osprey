// Pure .gitignore / .git/info/exclude matcher for workspace discovery (#500).
// Runs without spawning git so read-only navigation stays safe in untrusted workspaces.
import * as fs from "fs";
import * as path from "path";

interface IgnoreRule {
  readonly negated: boolean;
  readonly dirOnly: boolean;
  readonly anchored: boolean;
  readonly steps: readonly Step[];
}

interface IgnoreCache {
  readonly rules: Map<string, readonly IgnoreRule[]>;
  readonly repoRoots: Map<string, string>;
}

function stripTrailingSpaces(line: string): string {
  let end = line.length;
  while (end > 0 && line[end - 1] === " ") {
    let slashes = 0;
    while (end - 2 - slashes >= 0 && line[end - 2 - slashes] === "\\")
      slashes += 1;
    if (slashes % 2 === 1) break;
    end -= 1;
  }
  return line.slice(0, end);
}

/** One step of a glob: the character it takes, whether it may take more, and how many steps may be left out from here. */
interface Step {
  readonly takes: (ch: string) => boolean;
  readonly repeats: boolean;
  readonly skip: number;
}

const any = (): boolean => true;
const notSlash = (ch: string): boolean => ch !== "/";
const literal = (wanted: string): Step => ({
  takes: (ch) => ch === wanted,
  repeats: false,
  skip: 0,
});
const run = (takes: Step["takes"]): Step => ({ takes, repeats: true, skip: 1 });
/** `**` between slashes: no directory at all, or any number of them. */
const DIRECTORIES: readonly Step[] = [
  { takes: any, repeats: false, skip: 3 },
  run(any),
  literal("/"),
];

/** A class with a backwards range matches nothing, as in git. */
function classTest(body: string, negate: boolean): Step["takes"] {
  try {
    const inside = new RegExp(`^[${body}]$`);
    return (ch) => notSlash(ch) && inside.test(ch) !== negate;
  } catch {
    return () => false;
  }
}

function readCharClass(
  pattern: string,
  start: number,
): [Step[], number] | undefined {
  const negate = pattern[start + 1] === "!" || pattern[start + 1] === "^";
  const bodyStart = start + (negate ? 2 : 1);
  let index = bodyStart;
  while (index < pattern.length) {
    if (pattern[index] === "\\" && index + 1 < pattern.length) index += 2;
    else if (pattern[index] === "]" && index > bodyStart) {
      const body = pattern.slice(bodyStart, index).replace(/[[\]^]/g, "\\$&");
      return [
        [{ takes: classTest(body, negate), repeats: false, skip: 0 }],
        index + 1,
      ];
    } else index += 1;
  }
  return undefined;
}

/** Stars: two or more standing alone between slashes cross directories; any others stay inside one name. */
function readStars(pattern: string, start: number): [readonly Step[], number] {
  let end = start;
  while (pattern[end] === "*") end += 1;
  const alone = end - start > 1 && (start === 0 || pattern[start - 1] === "/");
  if (alone && pattern[end] === "/") return [DIRECTORIES, end + 1];
  return [[run(alone && end === pattern.length ? any : notSlash)], end];
}

function globToken(pattern: string, index: number): [readonly Step[], number] {
  const ch = pattern[index]!;
  if (ch === "*") return readStars(pattern, index);
  if (ch === "?")
    return [[{ takes: notSlash, repeats: false, skip: 0 }], index + 1];
  if (ch === "\\" && index + 1 < pattern.length)
    return [[literal(pattern[index + 1]!)], index + 2];
  return (
    (ch === "[" ? readCharClass(pattern, index) : undefined) ?? [
      [literal(ch)],
      index + 1,
    ]
  );
}

function globSteps(pattern: string): Step[] {
  const steps: Step[] = [];
  let index = 0;
  while (index < pattern.length) {
    const [found, next] = globToken(pattern, index);
    steps.push(...found);
    index = next;
  }
  return steps;
}

/** Add `index` to `states`, with every later step reachable from it without taking a character. */
function enter(
  steps: readonly Step[],
  states: Set<number>,
  index: number,
): void {
  for (let at = index, skip = 1; skip > 0 && !states.has(at); at += skip) {
    states.add(at);
    skip = steps[at]?.skip ?? 0;
  }
}

/** Follows every way to match at once, so no pattern in an untrusted workspace can make it backtrack. */
function matches(steps: readonly Step[], text: string): boolean {
  let states = new Set<number>();
  enter(steps, states, 0);
  for (const ch of text.split("")) {
    const next = new Set<number>();
    for (const at of states) {
      const step = steps[at];
      if (step?.takes(ch)) enter(steps, next, step.repeats ? at : at + 1);
    }
    states = next;
  }
  return states.has(steps.length);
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
  return { negated, dirOnly, anchored, steps: globSteps(line) };
}

function parseIgnoreFile(filePath: string): IgnoreRule[] {
  try {
    return fs
      .readFileSync(filePath, "utf8")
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
    if (fs.statSync(dotGit).isDirectory())
      return path.join(dotGit, "info", "exclude");
    const match = /^gitdir:\s*(.+)\s*$/m.exec(fs.readFileSync(dotGit, "utf8"));
    if (!match?.[1]) return undefined;
    const gitDir = path.resolve(repoRoot, match[1]);
    // A linked worktree shares the main repository's excludes; a submodule has its own.
    const shared = path.join(gitDir, "commondir");
    const common = fs.existsSync(shared)
      ? fs.readFileSync(shared, "utf8").trim()
      : "";
    return path.resolve(gitDir, common, "info", "exclude");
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

function rulesForDir(
  dir: string,
  repoRoot: string,
  cache: IgnoreCache,
): readonly IgnoreRule[] {
  const key = `${repoRoot}\0${dir}`;
  const cached = cache.rules.get(key);
  if (cached !== undefined) return cached;
  const excludePath =
    dir === repoRoot ? gitInfoExcludePath(repoRoot) : undefined;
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

function isEntryIgnored(
  entryPath: string,
  isDir: boolean,
  repoRoot: string,
  cache: IgnoreCache,
): boolean {
  const name = path.basename(entryPath);
  let ignored = false;
  for (const dir of directoryChain(repoRoot, path.dirname(entryPath))) {
    const rel = posixRelative(dir, entryPath);
    for (const rule of rulesForDir(dir, repoRoot, cache)) {
      if (rule.dirOnly && !isDir) continue;
      if (matches(rule.steps, rule.anchored ? rel : name))
        ignored = !rule.negated;
    }
  }
  return ignored;
}

function isPathIgnored(
  filePath: string,
  workspaceRoot: string,
  cache: IgnoreCache,
): boolean {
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
