// Which TypeScript-, Python-, Dart- and Clojure-flavor files the Osprey language
// server claims. Other languages own `.ts`, `.py`, `.dart` and `.clj`, so a file
// is Osprey only when a project manifest lists it or its leading comments carry
// an Osprey header; any other such file stays the editor's own. The
// editor's own services keep serving a claimed file too, so both sets of
// diagnostics appear together. Implements [FLAVOR-TS-SELECT],
// [FLAVOR-TS-VERIFICATION] and [FLAVOR-PYTHON-SELECT].

import * as fs from "fs";
import * as path from "path";

/** A syntax flavor whose files share an extension with another language. */
export type SharedFlavor = "typescript" | "python" | "dart" | "clojure";

/** A file a project opts into Osprey, by the editor's language id. */
export interface FlavorSource {
  readonly language: SharedFlavor;
  readonly path: string;
}

/** The manifest key that lists each flavor's sources. */
const KEYS: ReadonlyArray<[SharedFlavor, string]> = [
  ["typescript", "typescript_sources"],
  ["python", "python_sources"],
  ["dart", "dart_sources"],
];

/**
 * The sources `manifestText` lists under `typescript_sources` and
 * `python_sources`, resolved against the manifest's directory.
 */
export function listedSources(
  manifestPath: string,
  manifestText: string,
): FlavorSource[] {
  const directory = path.dirname(manifestPath);
  const project = projectSettings(manifestText);
  const sources = KEYS.flatMap(([language, key]) => {
    const list =
      new RegExp(`^\\s*${key}\\s*=\\s*\\[([^\\]]*)\\]`, "m").exec(
        project,
      )?.[1] ?? "";
    return [...list.matchAll(/"([^"]+)"/g)].flatMap((match) => {
      const quoted = match[1];
      return quoted === undefined
        ? []
        : [{ language, path: path.resolve(directory, quoted) }];
    });
  });
  const entry = /^\s*entry\s*=\s*"([^"]+)"/m.exec(project)?.[1];
  if (entry) {
    const absolute = path.resolve(directory, entry);
    const language = sharedFlavor(entry);
    if (language && !sources.some((source) => source.path === absolute))
      sources.push({ language, path: absolute });
  }
  return sources;
}

/** Read only project assignments, preserving hash characters inside quoted paths. */
function projectSettings(manifest: string): string {
  const settings: string[] = [];
  let project = false;
  for (const line of manifest.split("\n")) {
    const clean = line
      .replace(/"(?:\\.|[^"\\])*"|#.*$/g, (part) =>
        part.startsWith("#") ? "" : part,
      )
      .trim();
    if (/^\[[\w.-]+\]$/.test(clean)) project = clean === "[project]";
    else if (project) settings.push(clean);
  }
  return settings.join("\n");
}

function sharedFlavor(file: string): SharedFlavor | undefined {
  if (file.endsWith(".ts")) return "typescript";
  if (file.endsWith(".py")) return "python";
  if (file.endsWith(".dart")) return "dart";
  if (file.endsWith(".clj")) return "clojure";
  return undefined;
}

/** A line that ends the comments a header can stand in, as the compiler reads it. */
function endsHeader(line: string): boolean {
  return line !== "" && !/^(#|\/\/|;;)/.test(line);
}

/** Match the compiler's leading-comment flavor markers. */
export function markedFlavor(text: string): SharedFlavor | undefined {
  for (const line of text.replace(/^\uFEFF/, "").split("\n")) {
    const trimmed = line.trim();
    if (/^#\s*osprey:\s*flavor\s*=\s*python$/.test(trimmed)) return "python";
    if (/^\/\/\s*osprey:\s*flavor\s*=\s*typescript$/.test(trimmed))
      return "typescript";
    if (/^\/\/\s*osprey:\s*flavor\s*=\s*dart$/.test(trimmed)) return "dart";
    if (/^;; osprey: flavor=\s*clojure$/.test(trimmed)) return "clojure";
    if (endsHeader(trimmed)) break;
  }
  return undefined;
}

function hasOspreyHeader(text: string, comment: "#" | "//"): boolean {
  const pattern = comment === "#" ? /^#\s*osprey:/ : /^\/\/\s*osprey:/;
  for (const line of text.replace(/^\uFEFF/, "").split("\n")) {
    const trimmed = line.trim();
    if (pattern.test(trimmed)) return true;
    if (endsHeader(trimmed)) break;
  }
  return false;
}

/** Whether a marker or the nearest manifest selects this shared-extension file. */
export function claimedFlavorFile(file: string, manifest: string): boolean {
  return (
    claimedFile(file, path.basename(file)).length > 0 ||
    listedSources(manifest, readText(manifest)).some(
      (source) => source.path === file,
    )
  );
}

/** One document filter per claimed file, by its exact path. */
export function flavorSelectors(
  sources: ReadonlyArray<FlavorSource>,
): { scheme: string; language: SharedFlavor; pattern: string }[] {
  const seen = new Set<string>();
  return sources
    .filter((source) => !seen.has(source.path) && seen.add(source.path))
    .map((source) => ({
      scheme: "file",
      language: source.language,
      pattern: source.path,
    }));
}

/** Folders a workspace walk never enters: dependencies and build output. */
const SKIPPED = new Set([
  "node_modules",
  ".git",
  "target",
  "dist",
  "out",
  ".osprey",
  "coverage",
]);
/** The walk's bounds, so activation stays fast in a large workspace. */
const MAX_DEPTH = 8;
const MAX_FILES = 20000;

/**
 * Every file the workspace `roots` opt into Osprey: the sources each
 * `osprey.toml` lists, and each `.ts` or `.py` file whose first line is its
 * flavor marker.
 */
export function claimedSources(roots: ReadonlyArray<string>): FlavorSource[] {
  const found: FlavorSource[] = [];
  let budget = MAX_FILES;
  const visit = (directory: string, depth: number): void => {
    if (depth > MAX_DEPTH || budget <= 0) {
      return;
    }
    let entries: fs.Dirent[];
    try {
      entries = fs.readdirSync(directory, { withFileTypes: true });
    } catch {
      return;
    }
    for (const entry of entries) {
      budget -= 1;
      const full = path.join(directory, entry.name);
      if (entry.isDirectory() && !SKIPPED.has(entry.name)) {
        visit(full, depth + 1);
      } else if (entry.isFile()) {
        found.push(...claimedFile(full, entry.name));
      }
    }
  };
  roots.forEach((root) => visit(root, 0));
  return found;
}

function claimedFile(full: string, name: string): FlavorSource[] {
  if (name === "osprey.toml") {
    return listedSources(full, readText(full));
  }
  const extension = sharedFlavor(name);
  if (!extension) {
    return [];
  }
  const text = readText(full);
  const language = markedFlavor(text);
  if (language === extension) {
    return [{ language, path: full }];
  }
  // A `.dart` file defaults to Dart flavor in Osprey, so any leading `// osprey:`
  // directive (e.g. `types=bounded`, `namespace=...`) opts it into the LSP.
  if (extension === "dart" && hasOspreyHeader(text, "//")) {
    return [{ language: "dart", path: full }];
  }
  return [];
}

function readText(file: string): string {
  try {
    return fs.readFileSync(file, "utf8");
  } catch {
    return "";
  }
}
