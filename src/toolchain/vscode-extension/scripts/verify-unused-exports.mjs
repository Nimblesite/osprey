// [LINTS-DEADCODE-REACH] Product exports cannot be kept alive by tests.
// Pure-Node analyzer with no TypeScript JS API dependency (TS 7 compatible).
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(
  process.argv[2] ?? join(dirname(fileURLToPath(import.meta.url)), ".."),
);
const productDir = join(root, "client", "src");
const manifest = JSON.parse(readFileSync(join(root, "package.json"), "utf8"));
const main = resolve(
  root,
  manifest.main.replace(/^\.\/out\//, "").replace(/\.js$/, ".ts"),
);
if (!existsSync(main)) throw new Error(`Missing VS Code entry point: ${main}`);

const EXTENSION_HOOKS = new Set(["activate", "deactivate"]);
const REGEX_PREV = new Set([
  "",
  "(",
  "[",
  "{",
  ",",
  ";",
  ":",
  "=",
  "!",
  "?",
  "&",
  "|",
  "^",
  "~",
  "+",
  "-",
  "*",
  "%",
  "<",
  ">",
  "return",
  "case",
  "throw",
  "in",
  "of",
  "typeof",
  "void",
  "delete",
  "new",
  "else",
  "do",
  "=>",
]);

function walkTs(dir, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) walkTs(full, out);
    else if (/\.tsx?$/.test(entry.name) && !entry.name.endsWith(".d.ts"))
      out.push(full);
  }
  return out;
}

function skipString(src, i, quote) {
  for (i += 1; i < src.length; i += 1) {
    if (src[i] === "\\") {
      i += 1;
      continue;
    }
    if (src[i] === quote) return i + 1;
  }
  return src.length;
}

function skipRegex(src, i) {
  let inClass = false;
  for (i += 1; i < src.length; i += 1) {
    if (src[i] === "\\") {
      i += 1;
      continue;
    }
    if (src[i] === "[") inClass = true;
    else if (src[i] === "]") inClass = false;
    else if (src[i] === "/" && !inClass) {
      i += 1;
      while (i < src.length && /[a-z]/i.test(src[i])) i += 1;
      return i;
    } else if (src[i] === "\n") return i;
  }
  return src.length;
}

function tokenize(src) {
  const tokens = [];
  const tplBraces = [];
  let i = 0;
  let line = 1;
  const advance = (to) => {
    for (; i < to; i += 1) if (src[i] === "\n") line += 1;
  };
  while (i < src.length) {
    const ch = src[i];
    if (ch === " " || ch === "\t" || ch === "\r") {
      i += 1;
      continue;
    }
    if (ch === "\n") {
      line += 1;
      i += 1;
      continue;
    }
    if (ch === "/" && src[i + 1] === "/") {
      const end = src.indexOf("\n", i + 2);
      advance(end === -1 ? src.length : end);
      continue;
    }
    if (ch === "/" && src[i + 1] === "*") {
      const end = src.indexOf("*/", i + 2);
      advance(end === -1 ? src.length : end + 2);
      continue;
    }
    if (ch === "'" || ch === '"') {
      const start = i;
      const startLine = line;
      const end = skipString(src, i, ch);
      tokens.push({
        kind: "str",
        text: src.slice(start + 1, end - 1),
        start,
        end,
        line: startLine,
      });
      advance(end);
      continue;
    }
    if (ch === "`") {
      const start = i;
      const startLine = line;
      i += 1;
      while (i < src.length && src[i] !== "`") {
        if (src[i] === "\\") {
          advance(Math.min(i + 2, src.length));
          continue;
        }
        if (src[i] === "$" && src[i + 1] === "{") {
          tokens.push({
            kind: "str",
            text: "",
            start,
            end: i,
            line: startLine,
          });
          tplBraces.push(0);
          i += 2;
          break;
        }
        if (src[i] === "\n") line += 1;
        i += 1;
      }
      if (src[i] === "`") {
        tokens.push({
          kind: "str",
          text: "",
          start,
          end: i + 1,
          line: startLine,
        });
        i += 1;
      }
      continue;
    }
    if (
      ch === "}" &&
      tplBraces.length > 0 &&
      tplBraces[tplBraces.length - 1] === 0
    ) {
      tplBraces.pop();
      i += 1;
      while (i < src.length && src[i] !== "`") {
        if (src[i] === "\\") {
          advance(Math.min(i + 2, src.length));
          continue;
        }
        if (src[i] === "$" && src[i + 1] === "{") {
          tplBraces.push(0);
          i += 2;
          break;
        }
        if (src[i] === "\n") line += 1;
        i += 1;
      }
      if (src[i] === "`") i += 1;
      continue;
    }
    if (
      ch === "/" &&
      REGEX_PREV.has(tokens.length ? tokens[tokens.length - 1].text : "")
    ) {
      const start = i;
      const startLine = line;
      const end = skipRegex(src, i);
      tokens.push({
        kind: "re",
        text: src.slice(start, end),
        start,
        end,
        line: startLine,
      });
      advance(end);
      continue;
    }
    if (/[A-Za-z_$]/.test(ch)) {
      const start = i;
      while (i < src.length && /[A-Za-z0-9_$]/.test(src[i])) i += 1;
      tokens.push({
        kind: "id",
        text: src.slice(start, i),
        start,
        end: i,
        line,
      });
      continue;
    }
    if (/[0-9]/.test(ch)) {
      const start = i;
      while (i < src.length && /[0-9A-Za-z_.]/.test(src[i])) i += 1;
      tokens.push({
        kind: "num",
        text: src.slice(start, i),
        start,
        end: i,
        line,
      });
      continue;
    }
    if (ch === "." && src[i + 1] === "." && src[i + 2] === ".") {
      tokens.push({ kind: "p", text: "...", start: i, end: i + 3, line });
      i += 3;
      continue;
    }
    if (ch === "=" && src[i + 1] === ">") {
      tokens.push({ kind: "p", text: "=>", start: i, end: i + 2, line });
      i += 2;
      continue;
    }
    if (tplBraces.length > 0) {
      if (ch === "{") tplBraces[tplBraces.length - 1] += 1;
      else if (ch === "}") tplBraces[tplBraces.length - 1] -= 1;
    }
    tokens.push({ kind: "p", text: ch, start: i, end: i + 1, line });
    i += 1;
  }
  return tokens;
}

function resolveImport(fromFile, spec) {
  if (!spec.startsWith(".")) return null;
  const base = resolve(dirname(fromFile), spec.replace(/\.(m?js|cjs)$/, ""));
  for (const cand of [
    base,
    `${base}.ts`,
    `${base}.tsx`,
    join(base, "index.ts"),
    join(base, "index.tsx"),
  ]) {
    if (existsSync(cand) && !cand.endsWith(".d.ts")) return cand;
  }
  return null;
}

function matchBlockEnd(tokens, openIdx) {
  let depth = 0;
  for (let i = openIdx; i < tokens.length; i += 1) {
    if (tokens[i].kind !== "p") continue;
    if (tokens[i].text === "{") depth += 1;
    else if (tokens[i].text === "}") {
      depth -= 1;
      if (depth === 0) return i;
    }
  }
  return tokens.length - 1;
}

function matchDeclEnd(tokens, startIdx) {
  let paren = 0;
  let brace = 0;
  let bracket = 0;
  for (let i = startIdx; i < tokens.length; i += 1) {
    if (tokens[i].kind !== "p") continue;
    const t = tokens[i].text;
    if (t === "(") paren += 1;
    else if (t === ")") paren -= 1;
    else if (t === "[") bracket += 1;
    else if (t === "]") bracket -= 1;
    else if (t === "{") brace += 1;
    else if (t === "}") {
      brace -= 1;
      if (brace === 0 && paren === 0 && bracket === 0) return i;
    } else if (t === ";" && paren === 0 && brace === 0 && bracket === 0)
      return i;
  }
  return tokens.length - 1;
}

function parseNamedList(tokens, openIdx) {
  const closeIdx = matchBlockEnd(tokens, openIdx);
  const items = [];
  for (let i = openIdx + 1; i < closeIdx; i += 1) {
    if (tokens[i].text === ",") continue;
    if (
      tokens[i].text === "type" &&
      tokens[i + 1]?.kind === "id" &&
      tokens[i + 1].text !== "as"
    ) {
      i += 1;
      if (tokens[i + 1]?.text === "as") i += 2;
      continue;
    }
    if (tokens[i].kind !== "id") continue;
    const imported = tokens[i].text;
    let local = imported;
    if (tokens[i + 1]?.text === "as" && tokens[i + 2]?.kind === "id") {
      local = tokens[i + 2].text;
      i += 2;
    }
    items.push({ imported, local });
  }
  return { items, closeIdx };
}

function parseFile(file) {
  const tokens = tokenize(readFileSync(file, "utf8"));
  const exports = []; // { name, line, declStart, declEnd }
  const reexports = []; // { from, imported, exported } or { from, star: true }
  const imports = []; // { from, imported, local, ns?: true }
  const skipRanges = [];
  let braceDepth = 0;

  for (let i = 0; i < tokens.length; i += 1) {
    const t = tokens[i];
    if (t.kind === "p" && t.text === "{") {
      braceDepth += 1;
      continue;
    }
    if (t.kind === "p" && t.text === "}") {
      braceDepth -= 1;
      continue;
    }
    if (braceDepth !== 0 || t.kind !== "id") continue;

    if (t.text === "import") {
      const start = i;
      if (tokens[i + 1]?.text === "type" && tokens[i + 2]?.text !== "from") {
        let j = i + 1;
        while (
          j < tokens.length &&
          tokens[j].text !== ";" &&
          tokens[j].kind !== "str"
        )
          j += 1;
        skipRanges.push([start, j]);
        i = j;
        continue;
      }
      if (tokens[i + 1]?.kind === "str") {
        skipRanges.push([start, i + 1]);
        i += 1;
        continue;
      }
      let j = i + 1;
      const pending = [];
      let nsLocal = null;
      if (tokens[j]?.kind === "id") {
        pending.push({ imported: "default", local: tokens[j].text });
        j += 1;
        if (tokens[j]?.text === ",") j += 1;
      }
      if (
        tokens[j]?.text === "*" &&
        tokens[j + 1]?.text === "as" &&
        tokens[j + 2]?.kind === "id"
      ) {
        nsLocal = tokens[j + 2].text;
        j += 3;
      } else if (tokens[j]?.text === "{") {
        const parsed = parseNamedList(tokens, j);
        pending.push(...parsed.items);
        j = parsed.closeIdx + 1;
      }
      if (tokens[j]?.text === "from" && tokens[j + 1]?.kind === "str") {
        const target = resolveImport(file, tokens[j + 1].text);
        if (target) {
          if (nsLocal)
            imports.push({
              from: target,
              imported: "*",
              local: nsLocal,
              ns: true,
            });
          for (const item of pending)
            imports.push({
              from: target,
              imported: item.imported,
              local: item.local,
            });
        }
        j += 1;
      }
      skipRanges.push([start, j]);
      i = j;
      continue;
    }

    if (t.text === "export") {
      const start = i;
      const next = tokens[i + 1]?.text;
      if (next === "type" || next === "interface" || next === "declare") {
        if (next === "type" && tokens[i + 2]?.text === "{") {
          const close = matchBlockEnd(tokens, i + 2);
          const end = tokens[close + 1]?.text === "from" ? close + 2 : close;
          skipRanges.push([start, end]);
          i = end;
        }
        continue;
      }
      if (next === "*") {
        let j = i + 2;
        if (tokens[j]?.text === "as") j += 2;
        if (tokens[j]?.text === "from" && tokens[j + 1]?.kind === "str") {
          const target = resolveImport(file, tokens[j + 1].text);
          if (target) reexports.push({ from: target, star: true });
          skipRanges.push([start, j + 1]);
          i = j + 1;
        }
        continue;
      }
      if (next === "{") {
        const parsed = parseNamedList(tokens, i + 1);
        let end = parsed.closeIdx;
        if (
          tokens[end + 1]?.text === "from" &&
          tokens[end + 2]?.kind === "str"
        ) {
          const target = resolveImport(file, tokens[end + 2].text);
          if (target) {
            for (const item of parsed.items) {
              reexports.push({
                from: target,
                imported: item.imported,
                exported: item.local,
              });
            }
          }
          end += 2;
        } else {
          for (const item of parsed.items) {
            exports.push({
              name: item.local,
              line: t.line,
              declStart: start,
              declEnd: end,
            });
          }
        }
        skipRanges.push([start, end]);
        i = end;
        continue;
      }
      let k = i + 1;
      if (tokens[k]?.text === "default") k += 1;
      if (tokens[k]?.text === "async" || tokens[k]?.text === "abstract") k += 1;
      const kw = tokens[k]?.text;
      if (
        (kw === "function" ||
          kw === "class" ||
          kw === "enum" ||
          kw === "const" ||
          kw === "let" ||
          kw === "var") &&
        tokens[k + 1]?.kind === "id"
      ) {
        const nameTok = tokens[k + 1];
        const end = matchDeclEnd(tokens, k + 1);
        exports.push({
          name: nameTok.text,
          line: nameTok.line,
          declStart: start,
          declEnd: end,
          nameIdx: k + 1,
        });
      }
    }
  }

  const skipped = new Uint8Array(tokens.length);
  for (const [a, b] of skipRanges)
    for (let k = a; k <= b && k < tokens.length; k += 1) skipped[k] = 1;

  const refsByName = new Map();
  const nsProps = new Map();
  for (let i = 0; i < tokens.length; i += 1) {
    if (skipped[i] || tokens[i].kind !== "id") continue;
    const prev = tokens[i - 1]?.text;
    if (prev === "." || prev === "typeof") continue;
    const name = tokens[i].text;
    let list = refsByName.get(name);
    if (!list) {
      list = [];
      refsByName.set(name, list);
    }
    list.push(i);
    if (tokens[i + 1]?.text === "." && tokens[i + 2]?.kind === "id") {
      let props = nsProps.get(name);
      if (!props) {
        props = new Set();
        nsProps.set(name, props);
      }
      props.add(tokens[i + 2].text);
    }
  }

  return { file, exports, reexports, imports, refsByName, nsProps };
}

const files = walkTs(productDir);
const parsed = new Map(files.map((f) => [f, parseFile(f)]));
const usedExports = new Set();
const queue = [];

function markUsed(file, name) {
  const key = `${file}\0${name}`;
  if (usedExports.has(key)) return;
  usedExports.add(key);
  queue.push([file, name]);
}

for (const info of parsed.values()) {
  for (const imp of info.imports) {
    const refs = info.refsByName.get(imp.local);
    if (!refs?.length) continue;
    if (imp.ns) {
      const props = info.nsProps.get(imp.local);
      if (props?.size) for (const prop of props) markUsed(imp.from, prop);
      else
        for (const exp of parsed.get(imp.from)?.exports ?? [])
          markUsed(imp.from, exp.name);
    } else {
      markUsed(imp.from, imp.imported);
    }
  }
}

while (queue.length > 0) {
  const [file, name] = queue.pop();
  const info = parsed.get(file);
  if (!info) continue;
  for (const re of info.reexports) {
    if (re.star) markUsed(re.from, name);
    else if (re.exported === name) markUsed(re.from, re.imported);
  }
}

const findings = [];
for (const info of parsed.values()) {
  for (const exp of info.exports) {
    if (info.file === main && EXTENSION_HOOKS.has(exp.name)) continue;
    if (usedExports.has(`${info.file}\0${exp.name}`)) continue;
    const localRefs = info.refsByName.get(exp.name) ?? [];
    const usedLocally = localRefs.some(
      (idx) => idx < exp.declStart || idx > exp.declEnd,
    );
    if (usedLocally) continue;
    findings.push(`${relative(root, info.file)}:${exp.line}  ${exp.name}`);
  }
}

if (findings.length) {
  console.error(findings.join("\n"));
  process.exitCode = 1;
}
