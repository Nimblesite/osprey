# Osprey's AST next to Python, TypeScript, C# and Rust [AST-COMPARE]

Osprey's AST is declared in typeDiagram at
[src/toolchain/schemas/ast.td](../../../src/toolchain/schemas/ast.td). Each file in this folder
holds another language's AST, generated from that language's **own compiler** and then checked
against the same compiler parsing real code. No `.td` here is written by hand.

`make ast-compare` ([scripts/ast-compare/run.sh](../../../scripts/ast-compare/run.sh)) regenerates
all four and fails on any mismatch.

## The map

The larger models are too big to read side by side, so `make ast-map` builds a map of all five at
`target/ast-map/index.html`. It starts with one bubble per language feature. Click a feature for
its concepts and a concept for the AST nodes behind it, so only what you opened is on screen. Each
ring shows how many lines of each AST the feature takes, and the side panels give node, line and
constellation counts. A node's constellation is the node plus every declaration the tree reaches
only through it.

Every concept says how Osprey serves it:

- `=` Osprey has a node for it.
- `~` Osprey has no node of its own: source compiles to other nodes.
- `∅` Osprey has no node for it.

[concepts.txt](../../../scripts/ast-compare/map/concepts.txt) files each AST node under a concept
by hand. [ast-map.py](../../../scripts/ast-compare/map/ast-map.py), an Osprey program, checks it:

- **Every node is filed once.** Every declaration and split-union variant of the five models
  belongs to exactly one concept, and every line of concepts.txt matches a node.
- **The Osprey side is compiled, not asserted.** Each `=` and `~` claim carries probes: Osprey,
  Python or TypeScript source run through `osprey --ast-json`. The tree must contain the named
  node, and a probe marked rejected must be rejected. The map shows each probe with the
  compiler's own answer.
- **Dead nodes are marked.** `Expr.Pipe` is declared in Osprey's AST, but `a |> f` compiles to
  `Expr.Call` in the default and ML flavors, and no parser builds a `Pipe`.

Which C#, Rust, Python or TypeScript node belongs to which concept is a judgement by name and
shape; only its Osprey side is proven.

<!-- osprey:begin -->
- **Osprey has a node for:** Literal values, Names and paths, String interpolation, Binary operators, Unary operators, List and array literals, Map literals, Record and object literals, Record update, Indexing and slicing, Member access, Function declarations, Lambdas and closures, Calls and arguments, Method calls, Blocks, Expression statements, Match expressions, Wildcard pattern, Literal pattern, Constructor pattern, Type-test pattern, Field pattern, List pattern, Binding pattern, Alternative patterns, Variable declarations, Assignment, Named, array and built-in types, Type parameters, Type arguments, Records, enums and tagged unions, Imports, Visibility, Namespaces, Modules with signatures, Foreign function declarations, Effect declarations, Performing and handling effects, async and await, Fibers, Channels and select, Structured doc comments, Program root.
- **Osprey has no node and compiles it to other nodes:** Comprehensions, Pipe operator, Return, if and else, Iterating a collection, Switch on a value, Function types, Type aliases, Classes and inheritance, Interfaces and traits.
- **Osprey has no node for:** Tagged templates, Casts and type tests, Overflow-checked arithmetic, Range expressions, Null-conditional access, Set literals, Tuples, Spread and unpacking, Query expressions, Generators, Condition loops, break, continue, goto and labels, Range and comparison patterns, Reference and guard patterns, Destructuring declarations, Deleting names and reaching outer scopes, Union, intersection and computed types, Bounds and where clauses, Fields, methods and properties, Constructors and destructors, this and base, User-defined operators and conversions, Implementations and extension members, Delegate types, Exports, Exceptions, Error propagation operators, Assertions, Locks, Scoped resources, Attributes and decorators, Macros, Preprocessor and file directives, Compile-time blocks, Unstable compiler features, Unsafe blocks, Pointers and raw memory, References and borrowing, Inline assembly, Embedded markup.
<!-- osprey:end -->

Nodes and lines per feature (lines of each `.td`, so the five are counted the same way):

<!-- features:begin -->
| Feature | Osprey | Python | TypeScript | C# | Rust |
| --- | --- | --- | --- | --- | --- |
| Literals and names | 9 / 14 | 8 / 31 | 28 / 131 | 17 / 89 | 15 / 45 |
| Operators | 2 / 10 | 8 / 55 | 16 / 109 | 19 / 100 | 13 / 65 |
| Collections and data literals | 9 / 28 | 14 / 59 | 15 / 70 | 40 / 156 | 11 / 54 |
| Functions | 7 / 42 | 9 / 45 | 10 / 81 | 23 / 112 | 21 / 116 |
| Control flow | 2 / 10 | 8 / 28 | 17 / 70 | 18 / 88 | 15 / 58 |
| Pattern matching | 11 / 31 | 11 / 41 | 11 / 49 | 32 / 136 | 27 / 120 |
| Bindings and mutation | 2 / 13 | 7 / 29 | 5 / 22 | 6 / 38 | 11 / 68 |
| Type annotations | 1 / 10 | 1 / 5 | 32 / 164 | 6 / 43 | 23 / 97 |
| Generics | 3 / 14 | 1 / 15 | 3 / 18 | 16 / 53 | 24 / 166 |
| Data type declarations | 3 / 20 |  | 2 / 10 | 7 / 61 | 8 / 54 |
| Classes, interfaces and traits |  | 1 / 8 | 27 / 198 | 36 / 271 | 16 / 75 |
| Modules, imports and visibility | 17 / 115 | 3 / 14 | 34 / 163 | 6 / 33 | 22 / 107 |
| Errors and effects | 12 / 70 | 5 / 27 | 3 / 13 | 7 / 28 | 3 / 10 |
| Concurrency | 7 / 24 | 4 / 24 | 1 / 3 | 2 / 8 | 1 / 4 |
| Resource scopes |  | 2 / 9 |  | 1 / 7 |  |
| Metaprogramming |  | 1 / 6 | 3 / 6 | 34 / 148 | 54 / 247 |
| Unsafe and low-level code |  |  |  | 21 / 72 | 23 / 133 |
| Documentation and markup | 3 / 24 |  | 100 / 557 | 39 / 199 | 1 / 1 |
| Tree plumbing | 7 / 15 | 3 / 20 | 71 / 474 | 10 / 181 | 26 / 71 |
<!-- features:end -->

## The models

| File | Generated from | Verified by |
| --- | --- | --- |
| [python.td](python.td) | CPython 3.15.2's own `ast` module (`_fields`, `_field_types`), read at run time | `ast.parse` of every file in that interpreter's standard library: 5,456,510 nodes from 2,057 files, each field value type-checked |
| [typescript.td](typescript.td) | TypeScript 6.0.3's public `typescript.d.ts`, read with TypeScript's own checker | TypeScript 6.0.3 parsing its 110 bundled lib `.d.ts` files and its own 9 MB `typescript.js`: 1,313,895 nodes, each child checked against the declared type of the field holding it |
| [csharp.td](csharp.td) | Roslyn's `Syntax.xml`, the file Roslyn generates its syntax classes from, at the exact commit of the .NET 11.0.100 SDK's compiler | Reflection over every public syntax class in that SDK's `Microsoft.CodeAnalysis.CSharp.dll`, plus that compiler parsing 1,254 C# files (Roslyn's own C# compiler and workspace sources): 2,479,728 nodes |
| [rust.td](rust.td) | `rustc_ast/src/ast.rs` at tag 1.100.1 (the installed `rustc`), parsed with `syn` | `rustc 1.100.1 -Zunpretty=ast-tree` dumps of 222 crates, pinned in [crates.txt](../../../scripts/ast-compare/rust/crates.txt): 2,349,449 values type-checked |

## What the verification caught

These came from the real compilers, not from reading the definitions:

- **`python.td` corrects two of CPython's field types.** `Dict.keys` and `arguments.kw_defaults` are
  `List<Option<expr>>` here, which is what the parser stores: `None` marks a `**spread` entry and a
  keyword-only argument without a default. CPython declares both `list[expr]`; the generator
  widens any list it sees holding `None` and names each one in its output.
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
| AST | type | union | union variants | alias | lines | fields | Option fields | List fields |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Osprey | 25 | 16 | 88 | 1 | 440 | 261 | 27% | 21% |
| Python | 8 | 12 | 106 | 1 | 416 | 198 | 22% | 37% |
| TypeScript | 209 | 160 | 766 | 9 | 2138 | 1309 | 20% | 6% |
| C# | 250 | 89 | 541 | 1 | 1823 | 896 | 20% | 18% |
| Rust | 89 | 69 | 312 | 27 | 1491 | 627 | 12% | 8% |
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
