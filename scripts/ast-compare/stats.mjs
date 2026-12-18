// [AST-COMPARE] Counts declarations, variants and fields in each .td and writes the
// table between the stats markers of docs/designs/ast-comparison/README.md.
// Usage: node stats.mjs <osprey ast.td> <ast-comparison dir>
import { readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const [osprey, dir] = process.argv.slice(2);
const FILES = [["Osprey", osprey], ...["python", "typescript", "csharp", "rust"].map((l) => [l, join(dir, `${l}.td`)])];
const count = (text, pattern) => (text.match(pattern) ?? []).length;

function line(acc, raw) {
  const text = raw.replace(/#.*$/, "");
  const head = text.match(/^(type|union|alias) /)?.[1];
  const kind = head ?? acc.kind;
  const variant = kind === "union" && acc.depth === 1 && /^\s*\w+\s*(\{|$)/.test(text);
  const depth = acc.depth + count(text, /\{/g) - count(text, /\}/g);
  return { ...acc, kind, depth, [head ?? "none"]: (acc[head] ?? 0) + 1, variants: acc.variants + (variant ? 1 : 0), fields: acc.fields + count(text, /\w+\s*:/g), option: acc.option + count(text, /:\s*Option</g), list: acc.list + count(text, /:\s*List</g) };
}

function stats(path) {
  const s = readFileSync(path, "utf8").split("\n").reduce(line, { kind: "", depth: 0, type: 0, union: 0, alias: 0, variants: 0, fields: 0, option: 0, list: 0 });
  const pct = (n) => `${Math.round((100 * n) / s.fields)}%`;
  return [s.type, s.union, s.variants, s.alias, s.fields, pct(s.option), pct(s.list)];
}

const HEAD = ["AST", "type", "union", "union variants", "alias", "fields", "Option fields", "List fields"];
const table = [HEAD, HEAD.map(() => "---"), ...FILES.map(([label, path]) => [label, ...stats(path)])].map((r) => `| ${r.join(" | ")} |`).join("\n");
const readme = join(dir, "README.md");
const [before, rest] = readFileSync(readme, "utf8").split("<!-- stats:begin -->");
writeFileSync(readme, `${before}<!-- stats:begin -->\n${table}\n<!-- stats:end -->${rest.split("<!-- stats:end -->")[1]}`);
