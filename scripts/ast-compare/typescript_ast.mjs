// Emits the TypeScript compiler's AST as typeDiagram from the compiler's own public
// declarations (typescript.d.ts), read with the TypeScript checker, then verifies
// it: every node the same compiler parses from real code (its lib .d.ts files and
// its own typescript.js) must be a declared node accepted by the field holding it,
// and every child-node property it carries must be a declared field.
// Usage: node typescript_ast.mjs <dir containing node_modules/typescript> <out.td>
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { join, resolve } from "node:path";

const [depDir, outPath] = process.argv.slice(2).map((p) => resolve(p));
const ts = createRequire(join(depDir, "package.json"))("typescript");
const LIB = join(depDir, "node_modules", "typescript", "lib");
const KEYWORDS = new Set(["type", "union", "untagged", "alias", "function", "async", "typeDiagram"]);
const tdName = (n) => (KEYWORDS.has(n) ? `${n}_` : n);
// Bookkeeping every node shares, declared on these bases: position, flags, parent.
const BASES = new Set(["Node", "ReadonlyTextRange", "TextRange"]);
const TOKEN_GENERICS = new Set(["Token", "PunctuationToken", "KeywordToken", "ModifierToken"]);
const PRIMITIVES = { string: "String", number: "Float", boolean: "Bool" };

const program = ts.createProgram([join(LIB, "typescript.d.ts")], { noLib: true, types: [] });
const checker = program.getTypeChecker();
const file = program.getSourceFile(join(LIB, "typescript.d.ts"));
const decls = new Map(); // name -> declaration nodes in namespace ts
ts.forEachChild(file, function visit(n) {
  if ((ts.isInterfaceDeclaration(n) || ts.isTypeAliasDeclaration(n) || ts.isEnumDeclaration(n)) && n.parent && ts.isModuleBlock(n.parent))
    decls.set(n.name.text, [...(decls.get(n.name.text) ?? []), n]);
  ts.forEachChild(n, visit);
});

const interfaces = (name) => (decls.get(name) ?? []).filter(ts.isInterfaceDeclaration);
const supers = (name) => interfaces(name).flatMap((d) => d.heritageClauses?.flatMap((h) => h.types.map((t) => t.expression.getText())) ?? []);
const isNode = (name, seen = new Set()) => name === "Node" || (!seen.has(name) && (seen.add(name), supers(name).some((s) => isNode(s, seen))));
const allNodes = [...decls.keys()].filter((n) => interfaces(n).length && isNode(n) && !BASES.has(n) && !TOKEN_GENERICS.has(n));

function kindsOf(name) {
  const prop = checker.getPropertyOfType(checker.getDeclaredTypeOfSymbol(checker.getSymbolAtLocation(interfaces(name)[0].name)), "kind");
  const declared = checker.getTypeOfSymbol(prop);
  const type = declared.flags & ts.TypeFlags.TypeParameter ? checker.getBaseConstraintOfType(declared) : declared;
  const members = type.isUnion() ? type.types : [type];
  return members.every((t) => t.flags & ts.TypeFlags.EnumLiteral) && members.length < 50 ? members.map((t) => t.value) : null;
}

const allKinds = new Map(allNodes.map((n) => [n, kindsOf(n)]));
const ancestors = (n, seen = new Set()) => supers(n).flatMap((s) => (seen.has(s) ? [] : (seen.add(s), [s, ...ancestors(s, seen)])));
// A node interface that narrows a concrete ancestor of the same kinds (TsConfigSourceFile
// of SourceFile) is a view of that node, not a node of its own.
const sameKinds = (a, b) => allKinds.get(a)?.length === allKinds.get(b)?.length && allKinds.get(a).every((k) => allKinds.get(b).includes(k));
const REFINES = new Map(allNodes.flatMap((n) => {
  const base = allKinds.get(n) && ancestors(n).find((a) => sameKinds(n, a));
  return base ? [[n, base]] : [];
}));
const nodeNames = allNodes.filter((n) => !REFINES.has(n));
// An interface some node narrows to fewer kinds (SignatureDeclarationBase) is a base, not a node.
const isBase = (n) => nodeNames.some((d) => ancestors(d).includes(n) && allKinds.get(d)?.length < allKinds.get(n).length);
const concrete = new Map(nodeNames.map((n) => [n, allKinds.get(n)]).filter(([n, k]) => k && !isBase(n)));
const abstract = nodeNames.filter((n) => !concrete.has(n));
const generic = (name) => interfaces(name).some((d) => d.typeParameters?.length);

// ------------------------------------------------------------ type mapping

const extra = new Map(); // synthesized or referenced unions/aliases: name -> lines
const tokenAlias = (name) => {
  const alias = (decls.get(name) ?? []).find(ts.isTypeAliasDeclaration);
  return alias && ts.isTypeReferenceNode(alias.type) && (TOKEN_GENERICS.has(alias.type.typeName.getText()) || tokenAlias(alias.type.typeName.getText()));
};
const isToken = (t) => ts.isTypeReferenceNode(t) && (TOKEN_GENERICS.has(t.typeName.getText()) || tokenAlias(t.typeName.getText()));

function members(t) {
  if (ts.isUnionTypeNode(t)) return t.types.flatMap(members);
  if (ts.isParenthesizedTypeNode(t)) return members(t.type);
  return [t];
}

function variantOf(t) {
  if (isToken(t)) return { name: ts.isTypeReferenceNode(t) && !TOKEN_GENERICS.has(t.typeName.getText()) ? t.typeName.getText() : enumMember(t), fields: [] };
  if (ts.isTypeReferenceNode(t) && t.typeName.getText().startsWith("SyntaxKind.")) return { name: t.typeName.getText().slice(11), fields: [] };
  const type = mapType(t);
  return { name: type.replace(/\W/g, ""), fields: [["_0", type]] };
}

function enumMember(t) {
  const arg = t.typeArguments?.[0]?.getText() ?? "Token";
  return arg.replace(/^SyntaxKind\./, "");
}

function unionDecl(name, typeNodes) {
  if (extra.has(name)) return name;
  extra.set(name, []);
  const variants = new Map(typeNodes.map(variantOf).map((v) => [v.name, v]));
  extra.set(name, [`union ${tdName(name)} {`, ...[...variants.values()].map(renderVariant), "}"]);
  return name;
}

const renderVariant = (v) => (v.fields.length ? `  ${v.name} { ${v.fields.map(([n, t]) => `${n}: ${t}`).join(", ")} }` : `  ${v.name}`);

// The SyntaxKind members an alias such as BinaryOperator expands to, or null.
function kindMembers(t) {
  if (!ts.isTypeReferenceNode(t)) return null;
  const name = t.typeName.getText();
  if (name.startsWith("SyntaxKind.")) return [t];
  const alias = (decls.get(name) ?? []).find(ts.isTypeAliasDeclaration);
  const parts = alias && members(alias.type).map(kindMembers);
  return parts?.every(Boolean) ? parts.flat() : null;
}

// Token<K>: a closed union of K's kinds when K names a set (BinaryOperator), else Token.
function tokenType(t) {
  const arg = t.typeArguments?.[0];
  if (arg && ts.isTypeReferenceNode(arg) && !arg.typeName.getText().startsWith("SyntaxKind.") && kindMembers(arg)) return unionDecl(arg.typeName.getText(), kindMembers(arg));
  const alias = !TOKEN_GENERICS.has(t.typeName.getText()) && (decls.get(t.typeName.getText()) ?? []).find(ts.isTypeAliasDeclaration);
  return alias && ts.isTypeReferenceNode(alias.type) ? tokenType(alias.type) : "Token";
}

function namedType(name, args, owner, node) {
  if (name === "NodeArray") return `List<${mapType(args[0], owner)}>`;
  if (TOKEN_GENERICS.has(name) || tokenAlias(name)) return tokenType(node);
  if (REFINES.has(name)) return namedType(REFINES.get(name), args, owner, node);
  if (concrete.has(name) || abstract.includes(name)) return name;
  const alias = (decls.get(name) ?? []).find(ts.isTypeAliasDeclaration);
  const parts = alias ? members(alias.type) : [];
  if (alias && !parts.every((m) => ts.isTypeReferenceNode(m) || (ts.isIntersectionTypeNode(m) && PRIMITIVES[m.types[0].getText()]) || PRIMITIVES[m.getText()])) return opaque(name, "String", "not an AST node; opaque here");
  if (alias) return parts.length > 1 ? unionDecl(name, parts) : mapType(alias.type, name);
  if ((decls.get(name) ?? []).some(ts.isEnumDeclaration)) return opaque(name, "String", "an enum of the compiler, held as its member name");
  return opaque(name, "String", "not an AST node; opaque here");
}

function opaque(name, target, why) {
  if (!extra.has(name)) extra.set(name, [`# ${why}`, `alias ${tdName(name)} = ${target}`]);
  return name;
}

function mapType(t, owner) {
  if (ts.isTypeOperatorNode(t)) return mapType(t.type, owner);
  if (ts.isIntersectionTypeNode(t)) return mapType(t.types[0], owner); // branded: `string & { __brand }`
  if (ts.isArrayTypeNode(t)) return `List<${mapType(t.elementType, owner)}>`;
  if (PRIMITIVES[t.getText()]) return PRIMITIVES[t.getText()];
  if (ts.isTypeReferenceNode(t) && t.typeName.getText().startsWith("SyntaxKind.")) return unionDecl(`${owner}Kind`, [t]);
  if (ts.isTypeReferenceNode(t) && SUBST.has(t.typeName.getText())) return mapType(SUBST.get(t.typeName.getText()), owner);
  if (ts.isTypeReferenceNode(t)) return namedType(t.typeName.getText(), t.typeArguments ?? [], owner, t);
  const parts = members(t).filter((m) => m.kind !== ts.SyntaxKind.UndefinedKeyword);
  if (parts.length === 1 && parts[0] !== t) return mapType(parts[0], owner);
  if (parts.length === 1) throw new Error(`${owner}: unmapped type ${ts.SyntaxKind[t.kind]} ${t.getText()} in ${t.parent.parent.getText().slice(0, 200)}`);
  return unionDecl(owner, parts);
}

// --------------------------------------------------------------- fields

const DROPPED = new Map(); // node -> field names dropped as fixed tokens

// Type arguments a node passes to generic bases (ObjectLiteralExpressionBase<T>), by parameter name.
let SUBST = new Map();

function substitutions(name, out = new Map()) {
  for (const d of interfaces(name))
    for (const h of d.heritageClauses ?? [])
      for (const t of h.types) {
        const base = interfaces(t.expression.getText())[0];
        base?.typeParameters?.forEach((p, i) => t.typeArguments?.[i] && !out.has(p.name.text) && out.set(p.name.text, t.typeArguments[i]));
        substitutions(t.expression.getText(), out);
      }
  return out;
}

function fieldsOf(name) {
  SUBST = substitutions(name);
  const type = checker.getDeclaredTypeOfSymbol(checker.getSymbolAtLocation(interfaces(name)[0].name));
  return checker.getPropertiesOfType(type).flatMap((p) => field(name, p));
}

function field(owner, prop) {
  const decl = prop.declarations?.[0];
  if (!decl || !ts.isPropertySignature(decl) || BASES.has(decl.parent.name?.text) || prop.name === "kind" || /^_\w*Brand$/.test(prop.name)) return [];
  if (decl.type.kind === ts.SyntaxKind.NeverKeyword) return []; // declared absent on this node
  const optional = Boolean(decl.questionToken) || members(decl.type).some((m) => m.kind === ts.SyntaxKind.UndefinedKeyword);
  if (!optional && singleToken(decl.type)) return DROPPED.set(owner, [...(DROPPED.get(owner) ?? []), prop.name]), [];
  const type = mapType(decl.type, `${owner}${prop.name[0].toUpperCase()}${prop.name.slice(1)}`);
  return [[prop.name, optional ? `Option<${type}>` : type]];
}

// A required token of exactly one kind (`=>`, `)`) is spelled the same in every program.
function singleToken(t) {
  if (ts.isIntersectionTypeNode(t)) return singleToken(t.types[0]);
  if (!ts.isTypeReferenceNode(t)) return false;
  const name = t.typeName.getText();
  if (TOKEN_GENERICS.has(name)) return /^SyntaxKind\.\w+$/.test(t.typeArguments?.[0]?.getText() ?? "");
  const alias = (decls.get(name) ?? []).find(ts.isTypeAliasDeclaration);
  return Boolean(alias) && singleToken(alias.type);
}

// ------------------------------------------------------------------ emit

const FIELDS = new Map([...concrete.keys()].map((n) => [n, fieldsOf(n)]));
const directSubs = (name) => nodeNames.filter((n) => supers(n).includes(name));

function emitDecls() {
  const types = [...FIELDS].map(([n, fs]) => [`type ${tdName(n)} {`, ...fs.map(([f, t]) => `  ${tdName(f)}: ${t}`), "}"].join("\n"));
  const unions = abstract.map((n) => [`union ${tdName(n)} {`, ...directSubs(n).map((s) => `  ${s} { _0: ${tdName(s)} }`), "}"].join("\n"));
  return [...types, ...unions, ...[...extra.values()].map((l) => l.join("\n"))];
}

const header = [
  `# The TypeScript ${ts.version} compiler's AST, read from its own typescript.d.ts with its own checker.`,
  "# Source: https://github.com/microsoft/TypeScript (Apache-2.0, Copyright (c) Microsoft Corporation).",
  "# TypeScript 7 is a native port that ships no JavaScript API; 6.0 is the last release with one.",
  "# Generated; do not edit.",
  "typeDiagram",
  "",
  "# A token whose kind its field names (`questionToken`, an operator).",
  "alias Token = String",
];
const body = emitDecls();
writeFileSync(outPath, `${header.join("\n")}\n\n${body.join("\n\n")}\n`);

// ---------------------------------------------------------------- verify

const kindToNode = new Map([...concrete].flatMap(([n, ks]) => ks.map((k) => [k, n])));
const KIND_NAMES = new Map();
Object.entries(ts.SyntaxKind).forEach(([n, k]) => typeof k === "number" && KIND_NAMES.set(k, [...(KIND_NAMES.get(k) ?? []), n]));
const CLOSURES = new Map();

// Every node name, and every `#kind` a nullary token variant names, a declared type admits.
function closure(t) {
  if (CLOSURES.has(t)) return CLOSURES.get(t);
  const set = new Set(concrete.has(t) ? [t] : []);
  CLOSURES.set(t, set);
  if (abstract.includes(t)) directSubs(t).forEach((s) => closure(s).forEach((x) => set.add(x)));
  for (const line of (extra.get(t) ?? []).slice(1, -1)) {
    const ref = line.match(/_0: (\w+)/)?.[1];
    ref ? closure(ref).forEach((x) => set.add(x)) : set.add(`#${line.trim()}`);
  }
  return set;
}

function accepts(type, child) {
  const t = type.replace(/^Option<(.*)>$/, "$1").replace(/^List<(.*)>$/, "$1");
  const node = kindToNode.get(child.kind);
  if (node) return closure(t).has(node);
  return t === "Token" || KIND_NAMES.get(child.kind).some((n) => closure(t).has(`#${n}`));
}

// The parser also sets properties the public typescript.d.ts declares on no node at
// all (`jsDoc`, `externalModuleIndicator`): internal state, counted and reported.
const PUBLIC = new Set(allNodes.flatMap((n) => checker.getPropertiesOfType(checker.getDeclaredTypeOfSymbol(checker.getSymbolAtLocation(interfaces(n)[0].name))).map((p) => p.name)));
const INTERNAL = new Set(["parent", "original"]);
const internalSeen = new Set();
const isChild = (v) => v && typeof v === "object" && (typeof v.kind === "number" || (Array.isArray(v) && "hasTrailingComma" in v));

function verifyNode(node, failures) {
  const name = kindToNode.get(node.kind);
  if (!name) return;
  const fields = new Map(FIELDS.get(name));
  for (const [key, value] of Object.entries(node)) {
    if (!isChild(value) || INTERNAL.has(key)) continue;
    if (!PUBLIC.has(key)) {
      internalSeen.add(key);
      continue;
    }
    if (!fields.has(key) && !(DROPPED.get(name) ?? []).includes(key)) failures.add(`${name}.${key} is not declared`);
    const children = Array.isArray(value) ? value : [value];
    if (fields.has(key)) children.forEach((c) => accepts(fields.get(key), c) || failures.add(`${name}.${key}: ${fields.get(key)} does not accept ${ts.SyntaxKind[c.kind]}`));
  }
}

const inputs = readdirSync(LIB).filter((f) => f.endsWith(".d.ts") || f === "typescript.js").map((f) => join(LIB, f));
const failures = new Set();
let count = 0;
for (const path of inputs) {
  const source = ts.createSourceFile(path, readFileSync(path, "utf8"), ts.ScriptTarget.Latest, true);
  (function walk(n) {
    count++;
    verifyNode(n, failures);
    ts.forEachChild(n, walk);
  })(source);
}
console.log(`typescript ${ts.version}: ${FIELDS.size} node types, ${abstract.length} abstract; verified ${count} nodes from ${inputs.length} files; internal child properties skipped: ${[...internalSeen].join(", ")}`);
if (failures.size) {
  console.log([...failures].slice(0, 40).join("\n"));
  process.exit(1);
}
