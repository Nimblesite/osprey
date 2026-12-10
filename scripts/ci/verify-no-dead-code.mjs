#!/usr/bin/env node
// Dead-code gate for the Rust workspace. [LINTS-DEADCODE-REACH]
//
// WHY THIS EXISTS. `dead_code = "deny"` (workspace Cargo.toml) catches every
// unused item that is private to a crate, and `unreachable_pub = "deny"` forces
// a `pub` item that nobody can name from outside down to `pub(crate)`, which
// puts it back under `dead_code`. One hole survives both: an item that IS
// reachable from its crate root and IS re-exported, but that no OTHER crate and
// no product code path ever names. rustc assumes such an item is a library's
// public API and stays silent, so it can rot in the tree forever.
//
// That hole is not theoretical. `osprey_debug::DebugBuild` was a two-state
// wrapper over `BuildKind` whose only callers were its own unit tests, and
// `DocComment::summary_only` was a constructor the real parser never used.
// Both compiled clean under the full lint set above.
//
// WHAT COUNTS AS DEAD. An item is dead when no PRODUCT line outside its own
// definition names it. A line is product code unless it sits in a test file
// (`src/osprey/tests/`, `*_tests.rs`, `test_support`/`testutil`) or inside a
// `#[cfg(test)]` block. Tests alone never keep an item alive: code whose sole
// purpose is to be tested is exactly the thing this gate removes.
//
// An item's "own definition" is its declaration block plus, for a type, every
// `impl` block for that type. Without that, a dead type looks alive because its
// own inherent methods mention it.
//
// WHAT IT DELIBERATELY MISSES. Items are tracked by bare NAME, so a dead item
// sharing a name with a live one anywhere in the workspace (`new`, `kind`,
// `path`) is held alive by its namesake, and macro-generated items are not seen
// at all. Both are FALSE NEGATIVES: the gate under-reports and never invents a
// finding, which is what lets it run with no allowlist. It is a floor on top of
// `make -C src/toolchain hawk`, not a replacement for reading the code.
//
// NO ALLOWLIST, deliberately. A gate you can turn off is not a gate. When this
// fails, the fix is to call the item or delete it, never to exempt it.

import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import { basename, join, extname, resolve, dirname, sep } from "node:path";
import { fileURLToPath } from "node:url";

const REPO_ROOT = resolve(dirname(fileURLToPath(import.meta.url)), "..", "..");
const CRATES_ROOT = join(REPO_ROOT, "src", "toolchain", "crates") + sep;

// Only these can NAME a Rust item. Rust is obvious; C is here because an
// `extern "C"` declaration's real user is the C definition it links to, and
// dropping `.c`/`.h` would condemn the whole runtime FFI surface.
//
// Prose and config are deliberately absent. Markdown cannot call a function, so
// counting a doc mention as a use lets any item stay alive by being written
// about — this gate caught its own header comment resurrecting the very example
// it describes.
const REFERENCE_EXTS = new Set([".rs", ".c", ".h"]);

const TYPE_KINDS = new Set(["struct", "enum", "trait", "union"]);

const DECL =
  /^(\s*)pub(?:\s*\(\s*(?:crate|self|super)\s*\))?\s+(?:(?:const|async|unsafe|extern\s+"[^"]*")\s+)*(fn|struct|enum|trait|type|const|static|union)\s+([A-Za-z_]\w*)/;
const IMPL = /^\s*impl\b[^{]*?\b([A-Za-z_]\w*)\s*(?:<[^{]*>)?\s*(?:where[^{]*)?\{/;
const VARIANT = /^\s{4,}([A-Z]\w*)\s*(?:[{(,=]|$)/;
const FIELD = /^\s{4,}pub\s+(?:\([^)]*\)\s*)?([a-z_]\w*)\s*:/;
const TEST_ONLY = /^\s*#\[(?:cfg\(test\)|test)\]/;
const EXTERNAL_MODULE = /^(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod ([A-Za-z_]\w*)\s*;/;
const EXTERNAL_PATH = /#\[path\s*=\s*"([^"\\]+)"\]/;
const ITEM_HEADER = /^\s*(?:pub(?:\s*\([^)]*\))?\s+)?(?:(?:async|unsafe|extern(?:\s*"[^"]*")?)\s+)*(?:fn\s+\w|(?:struct|enum|trait|impl|type|use|const|static|mod|union)\b)/;

const QUOTED_STRING = String.raw`"(?:\\[\s\S]|[^"\\])*"`;
const RUST_RAW = String.raw`\b[bc]?r(#{0,255})"`;
const C_RAW = String.raw`\b(?:u8|u|U|L)?R"([^\s()\\]{0,16})\(`;
const RUST_CHAR = String.raw`'(?:\\(?:u\{[\da-fA-F_]+\}|x[\da-fA-F]{2}|[^\r\n])|[^'\\\r\n])'`;
const C_CHAR = String.raw`'(?:\\[\s\S]|[^'\\\r\n])+'`;

function blockEnd(text, start, rust) {
  const blocks = /\/\*|\*\//g;
  blocks.lastIndex = start;
  let depth = 1;
  for (let next; (next = blocks.exec(text)); ) {
    if (next[0] === "/*") {
      if (rust) depth += 1;
    } else if (--depth === 0) {
      return blocks.lastIndex;
    }
  }
  return text.length;
}

function lineEnd(text, start, rust) {
  let end = text.indexOf("\n", start);
  while (!rust && end >= 0 && text[end - (text[end - 1] === "\r" ? 2 : 1)] === "\\") {
    end = text.indexOf("\n", end + 1);
  }
  return end < 0 ? text.length : end;
}

// References in strings still count: codegen names runtime symbols in strings.
// Replace only comments with whitespace so location and test masks use the
// same coordinates as the original source.
function withoutComments(text, rust) {
  const tokens = new RegExp(
    [rust ? RUST_RAW : C_RAW, QUOTED_STRING, rust ? RUST_CHAR : C_CHAR, String.raw`//|/\*`].join("|"), "gu",
  );
  const parts = [];
  let cursor = 0;
  for (let match; (match = tokens.exec(text)); ) {
    const [token, delimiter] = match;
    if (delimiter !== undefined) {
      const close = rust ? '"' + delimiter : ")" + delimiter + '"';
      const end = text.indexOf(close, tokens.lastIndex);
      tokens.lastIndex = end < 0 ? text.length : end + close.length;
      continue;
    }
    if (token[0] !== "/") continue;
    const end = token === "//" ? lineEnd(text, tokens.lastIndex, rust) : blockEnd(text, tokens.lastIndex, rust);
    parts.push(text.slice(cursor, match.index), text.slice(match.index, end).replace(/[^\r\n]/g, " "));
    cursor = tokens.lastIndex = end;
  }
  return parts.join("") + text.slice(cursor);
}

// The repository's own files, tracked or new, never ignored ones: a gitignored lay of a split-out
// repository (Osprey Native's hosts and package) would otherwise name items this repository's CI
// checkout cannot see, passing locally what CI fails.
const sources = () =>
  execFileSync("git", ["ls-files", "-z", "--cached", "--others", "--exclude-standard"], { cwd: REPO_ROOT, encoding: "utf8", maxBuffer: 1 << 28 })
    .split("\0")
    .filter(Boolean)
    .map(name => join(REPO_ROOT, name));

// Matched on the POSIX spelling, so a Windows path's `\tests\` is a test directory too.
const TEST_PATH = /\/tests?\/|_tests\.rs$|test_support|testutil|\/benchmarks\//;
const hasTestPath = (path) => TEST_PATH.test(path.split(sep).join("/"));

const isTestFile = (path) => testModules.has(path) || hasTestPath(path);

const delimiterDepth = (line, initial) =>
  (line.match(/->|[()[\]<>]/g) ?? []).reduce((depth, token) =>
    token === "->" ? depth : Math.max(0, depth + (/[([<]/.test(token) ? 1 : -1)), initial);

// The 1-based span of a brace block, semicolon declaration or comma-terminated
// field; commas inside parameter lists and generic types do not end the span.
const blockSpan = (lines, start) => {
  let depth = 0;
  let sawBrace = false, item = false;
  let delimiters = 0, prefix = "";
  for (let j = start - 1; j < lines.length; j += 1) {
    const line = lines[j];
    if (!item) prefix += ` ${line.replace(/^\s*(?:#\[[^\]]*\]\s*)+/, "").replace(/\/\/.*$/, "")}`;
    item ||= ITEM_HEADER.test(prefix);
    delimiters = delimiterDepth(line.replace(/\/\/.*$/, ""), delimiters);
    depth += (line.match(/\{/g) ?? []).length - (line.match(/\}/g) ?? []).length;
    if (line.includes("{")) sawBrace = true;
    if (sawBrace && depth <= 0) return [start, j + 1];
    if (!sawBrace && line.trimEnd().endsWith(";")) return [start, j + 1];
    if (!sawBrace && !item && delimiters === 0 && /,\s*(?:\/\/.*)?$/.test(line)) return [start, j + 1];
  }
  return [start, lines.length];
};

// Every 1-based line number sitting inside a `#[cfg(test)]` block.
const testMask = (lines) => {
  const mask = new Set();
  let i = 0;
  while (i < lines.length) {
    if (TEST_ONLY.test(lines[i])) {
      const [a, b] = blockSpan(lines, i + 1);
      for (let k = a; k <= b; k += 1) mask.add(k);
      i = b;
    } else i += 1;
  }
  return mask;
};

const files = new Map();
for (const path of sources()) {
  if (!REFERENCE_EXTS.has(extname(path))) continue;
  let text;
  try {
    text = readFileSync(path, "utf8");
  } catch {
    /* unreadable file cannot name anything */
    continue;
  }
  files.set(path, withoutComments(text, path.endsWith(".rs")));
}

const linesOf = new Map();
const maskOf = new Map();
for (const [path, text] of files) {
  const lines = text.split("\n");
  linesOf.set(path, lines);
  maskOf.set(path, path.endsWith(".rs") ? testMask(lines) : new Set());
}

const reachable = (roots, children) => {
  const seen = new Set(roots);
  const pending = [...seen];
  while (pending.length) {
    for (const child of children(pending.pop())) {
      if (seen.has(child)) continue;
      seen.add(child);
      pending.push(child);
    }
  }
  return seen;
};

// A test-only module's descendants are also test-only unless a production
// chain independently reaches them through module declarations available in builds.
const children = new Map();
const testRoots = new Set([...files.keys()].filter(hasTestPath));
const moduleRoots = new Set(["main.rs", "lib.rs", "mod.rs"]);
for (const [path, mask] of maskOf) {
  if (!path.endsWith(".rs")) continue;
  const lines = linesOf.get(path);
  const root = moduleRoots.has(basename(path)) ? dirname(path) : path.slice(0, -3);
  const edges = [];
  lines.forEach((line, index) => {
    const match = EXTERNAL_MODULE.exec(line);
    if (!match) return;
    const explicit = EXTERNAL_PATH.exec(line) ?? EXTERNAL_PATH.exec(lines[index - 1] ?? "");
    const paths = explicit ? [resolve(dirname(path), explicit[1])]
      : [join(root, match[1] + ".rs"), join(root, match[1], "mod.rs")];
    for (const child of paths.filter(path => files.has(path))) {
      const test = mask.has(index + 1);
      edges.push({ child, test });
      if (test) testRoots.add(child);
    }
  });
  if (edges.length) children.set(path, edges);
}
const descendants = reachable(testRoots, path => (children.get(path) ?? []).map(edge => edge.child));
const productRoots = [...children.keys()].filter(path => !descendants.has(path));
const product = reachable(productRoots, path => (children.get(path) ?? [])
  .filter(edge => !edge.test).map(edge => edge.child));
const testModules = new Set([...descendants].filter(path => !product.has(path)));

const crateSrc = (path) =>
  path.startsWith(CRATES_ROOT) && path.endsWith(".rs") && !isTestFile(path);

// name -> { kind, path, line, spans: [[path, start, end]] }
const items = new Map();
const record = (name, kind, path, line, span) => {
  const found = items.get(name);
  if (found) found.spans.push(span);
  else items.set(name, { kind, path, line, spans: [span] });
};

for (const [path, text] of files) {
  if (!crateSrc(path)) continue;
  const lines = linesOf.get(path);
  const mask = maskOf.get(path);
  lines.forEach((line, index) => {
    const lineNo = index + 1;
    if (mask.has(lineNo)) return;
    const decl = DECL.exec(line);
    if (!decl) return;
    const [, , kind, name] = decl;
    const [a, b] = blockSpan(lines, lineNo);
    record(name, kind, path, lineNo, [path, a, b]);
    // Enum variants and public struct fields are members of the same block, and
    // rustc treats both as used the moment the enclosing type is `pub`.
    if (kind === "enum" || kind === "struct") {
      for (let j = a; j < b - 1; j += 1) {
        const member = kind === "enum" ? VARIANT.exec(lines[j]) : FIELD.exec(lines[j]);
        if (member && member[1] !== "Self") record(member[1], `${kind} member`, path, j + 1, [path, a, b]);
      }
    }
  });
}

// A type's inherent and trait `impl` blocks are part of its own definition.
for (const [path, text] of files) {
  if (!path.endsWith(".rs")) continue;
  const lines = linesOf.get(path);
  lines.forEach((line, index) => {
    const impl = IMPL.exec(line);
    if (!impl) return;
    const found = items.get(impl[1]);
    if (!found || !TYPE_KINDS.has(found.kind)) return;
    const [a, b] = blockSpan(lines, index + 1);
    found.spans.push([path, a, b]);
  });
}

const insideOwnSpans = (item, path, lineNo) =>
  item.spans.some(([p, a, b]) => p === path && lineNo >= a && lineNo <= b);

const hasProductReference = (name, item) => {
  const word = new RegExp(`\\b${name.replace(/[.*+?^${}()|[\]\\]/g, "\\$&")}\\b`);
  for (const [path, text] of files) {
    if (!text.includes(name)) continue;
    const testFile = isTestFile(path);
    const mask = maskOf.get(path);
    const lines = linesOf.get(path);
    for (let i = 0; i < lines.length; i += 1) {
      const lineNo = i + 1;
      if (testFile || mask.has(lineNo)) continue;
      if (insideOwnSpans(item, path, lineNo)) continue;
      if (word.test(lines[i])) return true;
    }
  }
  return false;
};

const dead = [];
for (const [name, item] of items) {
  if (!hasProductReference(name, item)) dead.push({ name, ...item });
}
dead.sort((a, b) => a.path.localeCompare(b.path) || a.line - b.line);

if (items.size === 0) {
  console.error("FAIL: no public Rust declarations found in src/toolchain/crates.");
  process.exit(1);
}

if (dead.length === 0) {
  console.log(`==> Dead-code gate: ${items.size} public items checked for product references.`);
  process.exit(0);
}

console.error(
  `FAIL: ${dead.length} public item(s) are never named by product code.\n` +
    "Each is reachable only from its own definition or its own tests, so no\n" +
    "rustc lint can see it. Call it from product code, or delete it.\n",
);
for (const item of dead) {
  console.error(`  ${item.path.slice(REPO_ROOT.length + 1).split(sep).join("/")}:${item.line}  ${item.kind} ${item.name}`);
}
process.exit(1);
