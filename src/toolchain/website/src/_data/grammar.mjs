// [WEBSITE-GRAMMAR] The /docs/grammar/ page's railroad diagrams, generated at build time
// from the parser's own grammar (src/toolchain/tree-sitter-osprey/src/grammar.json), so the
// picture can never drift from the language. Suggested by @mingodad in #47.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const GRAMMAR = fileURLToPath(new URL("../../../tree-sitter-osprey/src/grammar.json", import.meta.url));

// Precedence, fields and token wrappers change how the parser builds its tree, not
// which text it accepts, so the diagram shows only what they wrap.
const WRAPPERS = new Set(["PREC", "PREC_LEFT", "PREC_RIGHT", "PREC_DYNAMIC", "FIELD", "TOKEN", "IMMEDIATE_TOKEN", "ALIAS"]);

const quoted = (text) => (text.includes('"') ? `'${text}'` : `"${text}"`);
const pattern = (regex) => `? /${regex}/ ?`;
// Only a sequence under a repeat needs brackets: a choice brings its own.
const grouped = (text, node) => (node.type === "SEQ" && text.includes(" ") ? `( ${text} )` : text);

function ebnf(node) {
  if (WRAPPERS.has(node.type)) return ebnf(node.content);
  switch (node.type) {
    case "SYMBOL": return node.name;
    case "STRING": return quoted(node.value);
    case "PATTERN": return pattern(node.value);
    case "BLANK": return "";
    case "SEQ": return node.members.map(ebnf).filter(Boolean).join(" ");
    case "REPEAT": return `{ ${ebnf(node.content)} }`;
    case "REPEAT1": return `${grouped(ebnf(node.content), node.content)}+`;
    case "CHOICE": return choice(node.members);
    default: throw new Error(`grammar.mjs: no EBNF for tree-sitter node ${node.type}`);
  }
}

// tree-sitter writes `optional(x)` as a choice of x and nothing.
function choice(members) {
  const present = members.filter((m) => m.type !== "BLANK").map(ebnf);
  const alternatives = present.length > 1 ? `( ${present.join(" | ")} )` : present[0];
  return present.length < members.length ? `[ ${alternatives.replace(/^\( (.*) \)$/, "$1")} ]` : alternatives;
}

export default function grammar() {
  const { rules } = JSON.parse(readFileSync(GRAMMAR, "utf8"));
  const lines = Object.entries(rules).map(([name, rule]) => `${name} = ${ebnf(rule)} ;`);
  const text = lines.join("\n");
  // One diagram per rule, so a short rule draws full size instead of shrinking to the
  // widest. Mermaid's railroad renderer escapes `<` inside a terminal a second time and
  // draws `&lt;`; the full-width `＜` looks the same. The copyable EBNF keeps the real `<`.
  return { ebnf: text, diagrams: lines.map((line) => line.replaceAll("<", "＜")), rules: lines.length };
}
