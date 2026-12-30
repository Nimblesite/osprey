// How the Module Explorer names, describes and orders a project and its sources [EDITOR-MODULE-EXPLORER]:
// from the manifest's own `[package]` and `[project]` keys, so thirty projects called `tests` read apart.
// The manifest is read for display only; the code tree still comes from the compiler. Project discovery
// (which manifests are projects) lives here too.
import * as fs from "fs";
import * as path from "path";
import {
  DiagnosticSeverity,
  languages,
  RelativePattern,
  Uri,
  workspace,
} from "vscode";
import type { SortOrder } from "./module-arrange";
import { claimedFlavorFile } from "./flavor-documents";
import { filterGitignored } from "./gitignore";
import { MANIFEST_FILE } from "./package-commands";

/** What a project row shows of its `osprey.toml`. */
export interface ManifestSummary {
  readonly packageName?: string;
  readonly projectName?: string;
  readonly summary?: string;
  readonly version?: string;
  readonly entry?: string;
  readonly sourceRoots: readonly string[];
  readonly dependencies: readonly string[];
  /** What each `[dependencies]` entry asks for, as a reader would say it. */
  readonly constraints: Readonly<Record<string, string>>;
  readonly capabilities: readonly string[];
}

const TABLE = /^\s*\[([^\]]+)\]\s*(#.*)?$/;
const STRING = /"((?:[^"\\]|\\.)*)"|'([^']*)'/g;
/** A key, bare or quoted, and its value up to a comment; a `#` inside a string is text. */
const PAIR =
  /^\s*(["']?)([^"'=\s]+)\1\s*=\s*((?:"(?:[^"\\]|\\.)*"|'[^']*'|[^#"'])+)/;

/** The strings in a TOML value, basic or literal: one for a string, each item for an inline array. */
function strings(value: string): string[] {
  return [...value.matchAll(STRING)].map((match) => match[1] ?? match[2] ?? "");
}

/** `line` before its first `#` outside a string, and how many `[` it leaves open. */
function scanLine(line: string): {
  readonly code: string;
  readonly open: number;
} {
  let quote = "";
  let open = 0;
  for (let index = 0; index < line.length; index += 1) {
    const character = line.charAt(index);
    if (quote) {
      if (character === "\\" && quote === '"') index += 1;
      else if (character === quote) quote = "";
    } else if (character === '"' || character === "'") quote = character;
    else if (character === "#") return { code: line.slice(0, index), open };
    else if (character === "[") open += 1;
    else if (character === "]") open -= 1;
  }
  return { code: line, open };
}

/** The manifest's logical lines: an assignment whose `[` is open takes the lines that close it (#598). */
function logicalLines(text: string): string[] {
  const lines: string[] = [];
  let open = 0;
  for (const raw of text.split(/\r?\n/)) {
    const { code, open: opened } = scanLine(raw);
    if (open > 0) lines[lines.length - 1] += ` ${code.trim()}`;
    else lines.push(code);
    open = open > 0 ? open + opened : code.includes("=") ? opened : 0;
  }
  return lines;
}

const CONSTRAINT_PART = /(\w+)\s*=\s*("[^"]*"|\[[^\]]*\]|[^,}\s]+)/g;

/** A dependency entry as words: `{ epoch = 1, min_release = 10 }` reads "epoch 1, release 10 or later". */
function constraintText(value: string): string {
  const parts = [...value.matchAll(CONSTRAINT_PART)].flatMap(
    ([, key = "", raw = ""]) => {
      const text = raw.replace(/^["']|["']$/g, "");
      if (key === "epoch") return [`epoch ${text}`];
      if (key === "min_release")
        return [text === "0" ? "any release" : `release ${text} or later`];
      return [];
    },
  );
  return parts.length ? parts.join(", ") : strings(value).join(", ");
}

/** The keys a project row needs, read from a manifest's tables; anything else is ignored. */
export function readManifest(text: string): ManifestSummary {
  const found: Record<string, string[]> = {};
  const dependencies: string[] = [];
  const constraints: Record<string, string> = {};
  const capabilities: string[] = [];
  let table = "";
  for (const line of logicalLines(text)) {
    const header = TABLE.exec(line);
    if (header) {
      table = (header[1] ?? "").trim();
      continue;
    }
    const pair = PAIR.exec(line);
    if (!pair) continue;
    const [, , key = "", value = ""] = pair;
    if (table === "dependencies") {
      dependencies.push(key);
      constraints[key] = constraintText(value);
    } else if (key === "capability") capabilities.push(...strings(value));
    else found[`${table}.${key}`] ??= strings(value);
  }
  const first = (key: string) => found[key]?.[0] || undefined;
  return {
    packageName: first("package.name"),
    projectName: first("project.name"),
    summary:
      first("package.summary") ??
      first("package.description") ??
      first("project.description"),
    version: first("package.version") ?? first("project.version"),
    entry: first("project.entry"),
    sourceRoots: found["project.source_roots"] ?? [],
    dependencies,
    constraints,
    capabilities,
  };
}

/** A project row: its label, the greyed text beside it and its hover. */
export interface ProjectRow {
  readonly label: string;
  readonly description?: string;
  readonly tooltip: string;
}

/**
 * The row for the project at `root`, `relative` being its directory from the workspace folder ("" for the
 * folder itself). The package name names it, else that directory, else the folder's own name.
 */
export function projectRow(
  root: string,
  relative: string,
  manifest: ManifestSummary,
): ProjectRow {
  const where = relative || path.basename(root);
  const label = manifest.packageName ?? where;
  const description = manifest.summary ?? (label === where ? undefined : where);
  const lines = [
    `**${label}**${manifest.version ? ` ${manifest.version}` : ""}`,
    manifest.summary,
    `Manifest: \`${path.join(where, "osprey.toml")}\``,
    manifest.entry && `Entry: \`${manifest.entry}\``,
    manifest.sourceRoots.length
      ? `Source roots: ${manifest.sourceRoots.map((root) => `\`${root}\``).join(", ")}`
      : undefined,
    `Dependencies: ${manifest.dependencies.length ? manifest.dependencies.map((name) => `\`${name}\``).join(", ") : "none"}`,
    manifest.capabilities.length
      ? `Capabilities: ${manifest.capabilities.map((name) => `\`${name}\``).join(", ")}`
      : undefined,
  ];
  return {
    label,
    description,
    tooltip: lines.filter((line): line is string => !!line).join("\n\n"),
  };
}

/** Projects by label then path; Source order is the workspace's own path order. */
export function sortProjects<
  T extends { readonly label: string; readonly projectRoot: string },
>(projects: readonly T[], order: SortOrder): T[] {
  const byPath = (a: T, b: T) => a.projectRoot.localeCompare(b.projectRoot);
  return [...projects].sort(
    order === "source"
      ? byPath
      : (a, b) => a.label.localeCompare(b.label) || byPath(a, b),
  );
}

function within(root: string, file: string): boolean {
  const relative = path.relative(root, file);
  return (
    relative !== "" && !relative.startsWith("..") && !path.isAbsolute(relative)
  );
}

function sameOrWithin(root: string, file: string): boolean {
  const resolvedRoot = path.resolve(root);
  const resolvedFile = path.resolve(file);
  return resolvedRoot === resolvedFile || within(resolvedRoot, resolvedFile);
}

/** Whether `manifest` at `root` is a project suite (`[TESTING-PROJECT-SUITE]`) that owns `file`. */
export function manifestOwnsSource(
  root: string,
  manifest: ManifestSummary,
  file: string,
): boolean {
  if (manifest.entry === undefined) return false;
  const roots =
    manifest.sourceRoots.length > 0
      ? manifest.sourceRoots
      : [fs.existsSync(path.join(root, "src")) ? "src" : "."];
  return (
    sameOrWithin(path.resolve(root, manifest.entry), file) ||
    roots.some((sourceRoot) =>
      sameOrWithin(path.resolve(root, sourceRoot), file),
    )
  );
}

/** Whether the project manifest at `root` owns `file` as one of its sources (#680). */
export function projectSuiteOwns(root: string, file: string): boolean {
  return manifestOwnsSource(root, readManifest(manifestText(root)), file);
}

/** The project's own sources first, then those its manifest reaches outside it, each by path. */
export function orderSources(root: string, files: readonly string[]): string[] {
  const own = files.filter((file) => within(root, file)).sort();
  return [...own, ...files.filter((file) => !within(root, file)).sort()];
}

/** `root` from its workspace folder; "" when it is the folder itself or in none. */
function workspaceDirectory(root: string): string {
  const folder = workspace.getWorkspaceFolder(Uri.file(root));
  return folder
    ? path.relative(folder.uri.fsPath, root).split(path.sep).join("/")
    : "";
}

function manifestText(root: string): string {
  try {
    return fs.readFileSync(path.join(root, MANIFEST_FILE), "utf8");
  } catch {
    return "";
  }
}

/** The row for the project at `root`, from its manifest and where it sits in the workspace. */
export function describeProject(root: string): ProjectRow {
  return projectRow(
    root,
    workspaceDirectory(root),
    readManifest(manifestText(root)),
  );
}

/** What each dependency of the project at `root` asks for, read fresh from its manifest. */
export function manifestConstraints(
  root: string,
): Readonly<Record<string, string>> {
  return readManifest(manifestText(root)).constraints;
}

/** Whether the language server reports an error on the project's `osprey.toml` ([LSP-DIAGNOSTICS-MANIFEST-ERRORS], #598). */
export function manifestBroken(root: string): boolean {
  return languages
    .getDiagnostics(Uri.file(path.join(root, MANIFEST_FILE)))
    .some((diagnostic) => diagnostic.severity === DiagnosticSeverity.Error);
}

/** A project suite's Test Explorer label: its `[project] name`, else its folder's ([TESTING-VSCODE]). */
export function suiteLabel(root: string): string {
  return readManifest(manifestText(root)).projectName ?? path.basename(root);
}

const SOURCE_GLOB = "**/*.{osp,ospml,py,ts,dart,clj}";
const GENERATED_GLOB = "{**/node_modules/**,**/.osprey/**,**/target/**}";

/** Files found without running anything, for an untrusted workspace. */
export async function plainSources(root: string): Promise<string[]> {
  const files = await workspace.findFiles(
    new RelativePattern(root, SOURCE_GLOB),
    GENERATED_GLOB,
  );
  const scope =
    workspace.getWorkspaceFolder(Uri.file(root))?.uri.fsPath ?? root;
  const manifest = path.join(root, MANIFEST_FILE);
  // Another tool owns a `.ts`, `.dart` or `.clj` file unless its header or the manifest claims it.
  const ours = files
    .map((file) => file.fsPath)
    .filter(
      (file) =>
        !/\.(ts|dart|clj)$/.test(file) || claimedFlavorFile(file, manifest),
    );
  return filterGitignored(ours, () => scope);
}

/** A manifest is a project when it has a `[project]` table; a discipline-only package has none. */
const PROJECT_TABLE = /^\s*\[project\]\s*(#.*)?$/m;

/** Every workspace manifest with a `[project]` table, by directory, excluding gitignored paths (#500). */
export async function workspaceProjects(): Promise<string[]> {
  const manifests = await workspace.findFiles(
    `**/${MANIFEST_FILE}`,
    GENERATED_GLOB,
  );
  const kept = filterGitignored(
    manifests.map((manifest) => manifest.fsPath),
    (file) => workspace.getWorkspaceFolder(Uri.file(file))?.uri.fsPath,
  );
  const texts = await Promise.all(
    kept.map((file) => workspace.fs.readFile(Uri.file(file))),
  );
  return kept
    .flatMap((file, index) => {
      const text = texts[index];
      return text !== undefined &&
        PROJECT_TABLE.test(Buffer.from(text).toString("utf8"))
        ? [path.dirname(file)]
        : [];
    })
    .sort();
}
