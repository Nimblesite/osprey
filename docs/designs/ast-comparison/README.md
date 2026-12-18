# Osprey's AST next to Python, TypeScript, C# and Rust [AST-COMPARE]

Osprey's AST is declared in typeDiagram at
[src/toolchain/schemas/ast.td](../../../src/toolchain/schemas/ast.td). Each file in this folder
holds another language's AST, generated from that language's **own compiler** and then checked
against the same compiler parsing real code. No `.td` here is written by hand.

`make ast-compare` ([scripts/ast-compare/run.sh](../../../scripts/ast-compare/run.sh)) regenerates
all four and fails on any mismatch.

| File | Generated from | Verified by |
| --- | --- | --- |
| [python.td](python.td) | CPython 3.15.2's own `ast` module (`_fields`, `_field_types`), read at run time | `ast.parse` of every file in that interpreter's standard library: 5,456,510 nodes from 2,057 files, each field value type-checked |
| [typescript.td](typescript.td) | TypeScript 6.0.3's public `typescript.d.ts`, read with TypeScript's own checker | TypeScript 6.0.3 parsing its 110 bundled lib `.d.ts` files and its own 9 MB `typescript.js`: 1,313,895 nodes, each child checked against the declared type of the field holding it |
| [csharp.td](csharp.td) | Roslyn's `Syntax.xml`, the file Roslyn generates its syntax classes from, at the exact commit of the .NET 11.0.100 SDK's compiler | Reflection over every public syntax class in that SDK's `Microsoft.CodeAnalysis.CSharp.dll`, plus that compiler parsing 1,254 C# files (Roslyn's own C# compiler and workspace sources): 2,479,728 nodes |
| [rust.td](rust.td) | `rustc_ast/src/ast.rs` at tag 1.100.1 (the installed `rustc`), parsed with `syn` | `rustc 1.100.1 -Zunpretty=ast-tree` dumps of 222 crates, pinned in [crates.txt](../../../scripts/ast-compare/rust/crates.txt): 2,349,449 values type-checked |

## What the verification caught

These came from the real compilers, not from reading the definitions:

- **CPython's declared types are wrong in two places.** `Dict.keys` and `arguments.kw_defaults` are
  declared `list[expr]`, but the parser stores `None` in them (for a `**spread` entry and for a
  keyword-only argument without a default). The `.td` says `List<Option<expr>>`.
- **TypeScript has refinement interfaces.** `TsConfigSourceFile` and
  `JsonObjectExpressionStatement` redeclare an existing node's `kind`. They are views of
  `SourceFile` and `ExpressionStatement`, not nodes of their own.
- **Roslyn has public properties that `Syntax.xml` omits.** These are lambda `Body`,
  `UsingDirective.Name`, `Subpattern.NameColon` and `ShebangDirectiveTrivia.Content`. On every
  parsed node, each returned a declared child (or, for `Content`, a declared token's leading
  trivia), so they are views, not children.
- **rustc_ast.** 129 of its 162 declarations appear in the corpus. The other 33 only appear in
  unstable or macro-expanded syntax: inline asm, delegation, EII, contracts, unsafe binders, type
  patterns, `TraitAlias`, `yield`, `WhereRegionPredicate` and precise capturing.

## Noise removed, by rule

- **TypeScript:** position, flags and parent (declared on the `Node` base); `kind` (the type name
  says it); `_brand` properties; and fields typed `never` (declared absent). A required token of
  one kind is dropped; on every parsed node it is spelled the same. `Token<BinaryOperator>`
  becomes a closed union of its kinds.
- **C#:** a required token the grammar fixes is dropped: one with a single kind, or one kind per
  node kind (`BinaryExpressionSyntax.OperatorToken` follows from its `kind`). The verifier proves
  each dropped token is fixed on every parsed node.
- **Rust:** `id: NodeId` and cached `tokens`. Only declarations reachable from `Crate` are kept.
- **Python:** node positions are `_attributes` on every node, outside `_fields`, so they are not
  emitted.

<!-- stats:begin -->
| AST | type | union | union variants | alias | fields | Option fields | List fields |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Osprey | 25 | 16 | 88 | 1 | 261 | 27% | 21% |
| python | 8 | 12 | 106 | 1 | 198 | 22% | 37% |
| typescript | 209 | 160 | 766 | 9 | 1309 | 20% | 6% |
| csharp | 250 | 89 | 541 | 1 | 896 | 20% | 18% |
| rust | 89 | 69 | 312 | 27 | 627 | 12% | 8% |
<!-- stats:end -->

## How the trees compare

| Concept | Osprey | Python | TypeScript | C# (Roslyn) | Rust (rustc) |
| --- | --- | --- | --- | --- | --- |
| Expressions | `Expr`: one union, 34 variants | `expr`: one union, 29 variants | `Expression`: interface hierarchy, 15 direct subtypes | `ExpressionSyntax`: 47 direct subtypes | `Expr` record (`kind`, `span`, `attrs`) around `ExprKind`, 50 variants |
| Statements | `Stmt`, 11 variants | `stmt`, 28 variants | `Statement`, 19 direct subtypes | `StatementSyntax`, 24 direct subtypes | `StmtKind`, 6 variants |
| Binary operators | `op: String` | `operator` union, 13 variants | `BinaryOperator` union, 42 kinds | `BinaryExpressionSyntaxKind`, 22 kinds | `BinOpKind`, 18 variants |
| Patterns | `Pattern`, 8 variants | `pattern`, 8 variants | no pattern matching; `BindingPattern` for destructuring | `PatternSyntax`, 12 direct subtypes | `PatKind`, 19 variants |

Observations, each checkable in the files:

- **Osprey's operators are strings.** All four other compilers make the operator set a closed type.
- **Osprey's shape is closest to CPython's:** small, closed sum types with fields inline.
- **rustc separates node from kind.** Every `Expr`, `Pat`, `Ty` and `Stmt` is a record carrying a
  span and attributes around a `*Kind` union. Osprey puts `position` on some variants only.

## Rendering

The editor can be slow to open the larger files. Rendering time grows much faster than declaration
count ([Nimblesite/typeDiagram#90](https://github.com/Nimblesite/typeDiagram/issues/90)).

## Licenses

Each file is derived from its source and names it in its header: CPython (PSF License Version 2,
Copyright (c) 2001 Python Software Foundation), TypeScript (Apache-2.0, Microsoft Corporation),
Roslyn (MIT, .NET Foundation and Contributors) and rustc (MIT OR Apache-2.0, The Rust Project
Developers).
