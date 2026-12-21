// [FERROUI-WASM] Reads @osprey/ferroui's extern declarations (abi.osp) and writes the signature
// table the browser's FerroUI host (src/osprey/examples/wasm/ferroui-host.mjs) marshals each
// `ferroui` import of a compiled program with: every parameter's name and kind, and the result's.
//   node scripts/wasm/ferroui-abi.mjs <abi.osp> <out.json>
import { readFileSync, writeFileSync } from "node:fs";

const SCALARS = { int: "i64", int32: "i32", bool: "i32", float: "f64", string: "str", Ptr: "ptr", Unit: "void" };

/** Splits `text` at the commas outside parentheses. */
function topLevel(text) {
  const parts = [];
  let depth = 0;
  let start = 0;
  for (let at = 0; at < text.length; at += 1) {
    if (text[at] === "(") depth += 1;
    if (text[at] === ")") depth -= 1;
    if (text[at] === "," && depth === 0) {
      parts.push(text.slice(start, at).trim());
      start = at + 1;
    }
  }
  const last = text.slice(start).trim();
  return last === "" ? parts : [...parts, last];
}

/** The kind of an Osprey extern type: a scalar name, or a callback's own signature. */
function kind(type) {
  const callback = /^fn\((.*)\)\s*->\s*(.+)$/.exec(type.trim());
  if (callback !== null) return { fn: topLevel(callback[1]).map(kind), ret: kind(callback[2]) };
  const scalar = SCALARS[type.trim()];
  if (scalar === undefined) throw new Error(`no browser form for the extern type \`${type}\``);
  return scalar;
}

/** The closing parenthesis of the parameter list that opens at `open`. */
function closing(line, open) {
  let depth = 0;
  for (let at = open; at < line.length; at += 1) {
    if (line[at] === "(") depth += 1;
    if (line[at] === ")" && --depth === 0) return at;
  }
  throw new Error(`unbalanced extern: ${line}`);
}

function signature(line) {
  const name = /^extern fn (\w+)\(/.exec(line)[1];
  const open = line.indexOf("(");
  const close = closing(line, open);
  const ret = /^\s*->\s*([^!]+?)\s*(!\[\])?\s*$/.exec(line.slice(close + 1));
  const params = topLevel(line.slice(open + 1, close)).map((param) => {
    const colon = param.indexOf(":");
    return { name: param.slice(0, colon).trim(), kind: kind(param.slice(colon + 1)) };
  });
  return [name, { params, ret: ret === null ? "void" : kind(ret[1]) }];
}

const [source, out] = process.argv.slice(2);
if (source === undefined || out === undefined) throw new Error("usage: ferroui-abi.mjs <abi.osp> <out.json>");
const externs = readFileSync(source, "utf8").split("\n").filter((line) => line.startsWith("extern fn ferro_"));
writeFileSync(out, JSON.stringify(Object.fromEntries(externs.map(signature))));
console.log(`${externs.length} FerroUI signatures -> ${out}`);
