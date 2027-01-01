🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Math to code [MATH-CODE]

**Status:** fragment 1 (`Float`, `Int64` and `Bool` definitions, including `min`, `max`, `Float.round`, `Float.toInt64`, and `Int64.toFloat`) is implemented in `src/toolchain/crates/osprey-math`. Every other fragment below is a delivery target of [the proof plan](../../plans/proofs/proof-kernel-lean-bridge-and-mathlib.md#mathematics-in-osprey-out-math-code), and a claim about it is not evidence.

## Aim [MATH-CODE-AIM]

Generate a production formula from the Lean definition that its theorems are about, wherever [the fragment](#the-fragment-math-code-fragment) reaches. Implement any other formula in a versioned native Osprey module. A theorem about such a module counts as a proof only when it is [about the IR that the compiler emits for it](#correct-by-construction-correct-by-construction). For a theorem about a native Osprey function, the build must derive its executable definition from that function’s parsed Osprey body, including the callees on which the claim depends. State the domain, primitive semantics and arithmetic assumptions. Check the certificate with the Osprey kernel and exercise the proof with a source edit that violates its conclusion. The [synthesis specification](https://github.com/Nimblesite/perception/blob/main/docs/specs/synth/dsp.md) identifies the verified functions and the outstanding obligations.

Record a less readable Osprey expression in the [ML notation specification](../language/0024-MLFlavorSyntax.md#mathematical-notation-flavor-ml-math-notation) and [implementation plan](../../plans/proofs/proof-kernel-lean-bridge-and-mathlib.md#native-osprey-formulas-math-code-native-notation) with the two source forms, the semantic difference if any, and a check for the proposed improvement.

### Correct by construction [CORRECT-BY-CONSTRUCTION]

A proof is about the code that ships, or it proves nothing about Osprey. A theorem counts only when a tool passes it, from zero, on every run ([PROOF-GUARD-KIND](ProofGuard.md#what-a-proof-is-really-about-proof-guard-kind)), and [two agents have signed it](ProofGuard.md#two-signatures-proof-guard-signed). Nobody types in what a proof is.

1. **Correct by construction.** The code that ships is generated from the definition that the theorem is about. That code may be part of the compiler, a package, or the IR that the compiler emits. The two cannot drift apart, and CI fails when the generated code is not what the generator writes. The generator, everything that compiles its output and the meaning it gives each operation are trusted, and a claim about generated code names them.

Replacing hand-written code with generated code is the job. Generated code passes the tests that the hand-written code passed and is no slower. What happens to every other proof is stated once, in [PROOF-GUARD-RULES](ProofGuard.md#rules-proof-guard-rules).

## Lean proof sources and import tooling [MATH-CODE-LEAN]

Theorem statements and proofs use the pinned Lean 4 format specified by [PROOF-SOURCE](../language/0049-DependentTypesAndProofs.md). Osprey parses production algorithms using its ordinary language frontend. The remaining sections describe the existing Lean import facility used by packages with Lean inputs and by the Proof Workbench. An imported definition must be accepted by the pinned Lean, and the importer must reject unsupported constructs explicitly.

### Deleted format [MATH-CODE-DELETED]

The definition document proposed earlier (`Function … over reals with …`, `Suppose`, `Constant`, `Arithmetic`, `Example` sentences, its term language and its notation rows) was never implemented and is deleted. No reader, writer, test, golden or lesson may be written for it.

## Sources [MATH-CODE-SOURCES]

A `.lean` file under a project's `source_roots` is a math source. Discovery is the project loader's ([MODULES-PROJECT](../language/0025-ModulesAndNamespaces.md)), so the command line, the language server and the test runner see the same sources. There is no manifest key and no marker.

A Lean development that is not program mathematics (a Lake project, a proof corpus) stays outside `source_roots`.

## The fragment [MATH-CODE-FRAGMENT]

The reader accepts the constructs below and refuses everything else by name ([MATH-CODE-REFUSALS]). A construct outside the fragment is never skipped, approximated or guessed.

| Command | Reading |
| --- | --- |
| `namespace N` … `end N` | at most one block, holding every definition; `N` has one or two components |
| `def name (a b : T) (c : T) : T := term` | one generated function; no parameters gives a constant |
| `private def …` | generated, not exported |
| `open Float (exp log)` | the listed `Float` functions may be written unqualified from there on, as Mathlib writes them under `open Real`; the list is required, so no other name changes meaning |
| `/-- text -/` before a `def` | the documentation of the generated function |
| `#eval`, `#check`, `#guard`, `#print` | checked by Lean; generate nothing |
| `--`, `/- … -/`, `/-! … -/` | comments |

`T` is `Float`, `Int64` or `Bool`.

A command of the fragment is recognised by its word. Any other command, and anything else that starts a line in column 0, ends the command before it and is refused by the word the source uses.

**A math source holds no theorem and no proof.** A statement about its definitions lives in a proof file outside the source roots that imports the math source, and the proof side checks it ([PROOF-SOURCE](../language/0049-DependentTypesAndProofs.md)). The toolchain crates therefore name no proof vocabulary ([TYPES-DISCIPLINE-REGISTRY](../language/0050-TypeDisciplines.md)).

| Term | Notes |
| --- | --- |
| `2`, `2.5`, `1.5e-3` | a `Float` literal; decimal digits, optional fraction and exponent |
| `true`, `false` | |
| a parameter, a `let` name, a definition of the same file | definitions are read in order; a use before its definition is refused |
| `f a b` | arguments on the head's line |
| `-a`, `a + b`, `a - b`, `a * b`, `a / b`, `a ^ b` | Lean's precedence and associativity |
| `a &&& b`, <code>a &#124;&#124;&#124; b</code>, `a ^^^ b`, `a <<< b`, `a >>> b` | over `Int64`, and `UInt64` where the target has it; a shift's count is taken modulo 64, as Lean takes it |
| `a < b`, `a ≤ b`, `a > b`, `a ≥ b`, `a == b`, `a != b` (`<=`, `>=`) | over `Float` and `Int64`; `==` and `!=` also over `Bool`, and `≠` over `Bool` and `Int64` only, because Lean cannot decide `=` or `≠` between `Float` values |
| `min a b`, `max a b` | over `Float` (Lean's `if a ≤ b` order, NaN and signed zeros included) and `Int64` |
| `Float.round a`, `Float.toInt64 a`, `Int64.toFloat n` | also `.round`, `.toInt64`, `.toFloat` |
| `a && b`, <code>a &#124;&#124; b</code>, `!a`, `a ∧ b`, `a ∨ b`, `¬a` | over `Bool` |
| `if c then a else b` | as a definition body, a branch, a `let` value or a `let` body |
| `let x := a` then a line break or `;` then `b` | as a definition body, a branch or a `let` body |
| `Float.sqrt a`, `a.sqrt` | the functions of [MATH-CODE-MEANING]; both spellings |
| `( a )` | |

A definition may take the name of an Osprey builtin, as Mathlib names its own `sinh`, provided the source never calls that builtin: the generated call would reach the definition instead, so a source that does both is refused (`ReservedName`). A parameter or a `let` never takes a builtin's name. A doc comment is copied with `(*` written `( *` and `*)` written `* )`, so Lean's text never opens or closes the generated comment.

The reader checks what it reads: every name resolves, every call has its declared arity and argument types, both branches of an `if` have one type, and a body has its declared result type.

### Records [MATH-CODE-RECORD]

`structure Name where` holds `Int64`, `UInt64` and `Bool` fields. A definition takes and returns one by value, reads a field as `s.f`, and builds one as `{ f := v, … }` with every field, or as `{ s with f := v }` from a named value. Only the C target writes records, as a struct with the same fields in the same order. The other targets refuse the module.

**Status:** the generator writes them. `channel_rules.lean` ships one. `c_cases.lean` doesn't cover them yet.

### Cells [MATH-CODE-CELLS]

`Int64 → Int64` is a row of words read by number: a parameter or a record's field, and in C a pointer to the first word. `cells n` reads cell `n`. A store is a definition of exactly this shape, whatever its names:

```lean
def stored (cells : Int64 → Int64) (slot value other : Int64) : Int64 :=
  if other == slot then value else cells other
```

Given all but its last argument it is the row with one cell changed, and C writes that cell in place. Lean still holds the old row afterwards and C does not, so the generator refuses every use that could tell them apart:

- A store stands only as a field of the record that a definition answers, and no other field of that record is a row. Every other field is worked out first, then the cell is written, then the record is returned.
- A call of a definition that stores, itself or through another, is the whole answer of the definition that makes it: never a `let` value, an argument, an operand or a field.

C reads a cell only where Lean's answer needs it:

- `&&` and `||` stay `&&` and `||` when the right side reads a cell, itself or through a call. Otherwise they are `&` and `|`, which need no branch.
- A `let` value or an argument that reads a cell is worked out early only when every path needs it. Otherwise the C works it out where its name is used, and writes the called definition's body in place of the call.
- A record with a field that reads a cell stands only as a whole answer, and so does a call of a definition that answers a record and reads cells. That record's fields are all read, used or not.

Only the C target writes cells.

Lean's row has a word for every number and C's has as many as were allocated. A source with cells therefore owes a theorem that every number it reads or writes is inside the row (`channel_is_a_queue` for the channel), and the hand-written C that calls it must not use a record again after handing it to a definition that stores.

**Status:** `channel_rules.lean` ships `put`, `take` and `front` this way, and `scripts/proof/channel-rules-agree` compares them with Lean on real arrays. `c_target.rs` runs each way to put a read behind a test with no cells at all when the test says no, and `refusals.rs` holds each refusal.

### Trees, lists and strings [MATH-CODE-TREE]

`build_trees` writes Rust from Lean's `inductive` types and structural recursion over them: `src/toolchain/crates/osprey-types/src/type_rules.lean` is the checker's `Type` and the walks over its variables, and `src/toolchain/crates/osprey-types/src/effect_rows/positivity.lean`, which imports it, finds the types that can hand themselves to a function they store. `src/toolchain/crates/osprey-codegen/src/expr/compare_code.lean` writes a comparison that names a number ([INT-COMPARE-CODE](../language/0009-BooleanOperations.md#a-comparison-with-a-written-number--int-compare-code)). It is for Rust only.

- **Types:** `UInt32`, `Int64`, `Bool`, `String`, `List T`, `Option T`, `A × B` and `inductive`. A field that is a tree stands in a `Box`. `Map T none` is a `BTreeMap<String, T>`; `List (String × T)` is a `Vec<(String, T)>` in Lean's order.
- **Maps [MATH-CODE-TREE-MAP]:** a `BTreeMap` has its names in rising order and each once. `Map`, from `src/toolchain/crates/osprey-lean/src/sorted_map.lean`, can hold nothing else: every entry carries the proof that its name stands behind the one before it, so Lean refuses an unsorted or repeated name. Lean checks that in the same file, as `names_rise`. A source reads a map with `match … with | .empty => … | .entry name value behind rest => …` and `lookup`, and goes on with an entry only under a proof that it has a name for. Trusted, and tested on ASCII, accented and astral names: Lean's `<` puts two texts in the same order as Rust's.
- **Names:** a name means one thing. A name bound twice, or one that the Rust or a built-in takes (`out`, `longer`, `contains`, `decimal`, `isEmpty`, `lookup`, `toString`), is refused, and so is `open` of an inductive type.
- **Terms:** `match`, `if`, `let`, `fun` as an argument, constructors, `++`, `::`, `==`, `&&`, `||`, `!`, `contains`, `lookup`, `isEmpty`, `toString` and `decimal`.
- **The text of an `Int64`** is `decimal n`, from `src/toolchain/crates/osprey-lean/src/decimal.lean`, and Rust's `to_string`. `toString` writes the same, but Lean's core library hides how it joins the sign to the digits, so no statement about it can be shown; the generator refuses it.
- **A walk along a list** (`| [] => … | first :: rest => …`) becomes `map`, `flat_map`, `any`, `all` or one loop, so a long list never deepens the stack. What it does with `rest` beyond going on is refused, and so is reading the walked list itself, which in Lean is only what is left of it.
- **A definition that ends each step by answering or starting again** becomes `loop`. Lean checks why it ends (`termination_by`, `decreasing_by`); nothing of that is in the Rust.
- **Imports:** `TreeStyle::imports` names the sources that this one reads. The module that includes the Rust has what they define in scope.
- **Order of parameters:** Lean's structural recursion wants a function parameter first; Rust gets it last.
- **Who may call it:** the types and definitions that `TreeStyle::public` names are `pub`, the rest `pub(crate)`.
- **No conversions [MATH-CODE-TREE-TYPES]:** Lean puts `ofList` round a list where a `Map` is expected, and `some` round a value where an `Option` is. The Rust has neither, so the generator refuses any term whose type is not the expected one: a name, a constant, a call of a definition, a function parameter or a built-in, a literal, an operator, a branch.
- **Where Rust learns no type or binds otherwise:** in a comparison, a `let`, a `match` and in front of a method the Rust says the type of an empty list and of a number above `i32`. A comparison or a truth operator beside a comparison or in front of a method stands in parentheses. A `fun` gives nothing away that stands around it, because it may be called again.
- **Checked against Lean [MATH-CODE-TREE-AGREES]:** `make _test_trees_agree_with_lean` compiles the generated Rust and compares it with Lean on sampled inputs, for `type_rules.lean`, `positivity.lean`, `compare_code.lean` and the precedence and layout traps in `tests/tree_cases.lean`. A map is compared in the order Lean has it, never sorted first. The same run goes over unsorted and repeated names: Lean has to refuse every such map. Every shape that ever came out wrong is a source in `tests/tree_holes/`: the Rust of those in `agree` answers what Lean answers, and the generator refuses those in `refused`. A test of those inputs, not a proof.
- **How it is broken:** MutantKit makes the shipped code wrong and runs every statement of the proof file on sampled inputs ([not in CI yet](ProofGuard.md#every-proof-faces-mutantkit-proof-guard-mutantkit)). A statement counts only when Lean can decide it at one input: write a relation with a `Decidable` instance worked out without the shipped functions, and no `∃` over all numbers.

## Meaning [MATH-CODE-MEANING]

Lean's `Float` and Osprey's `float` are both IEEE-754 binary64, and Lean's `Float` operations are the C library's. Each row is emitted only because both sides compute the same value; a Lean operation with no equal Osprey operation is refused, never approximated.

| Lean | Osprey | Why they agree |
| --- | --- | --- |
| `a + b`, `a - b`, `a * b` | the same operator | IEEE, total on both sides |
| `a / b` | `a / b` when `b` is a nonzero literal, otherwise `floatDiv (a, b)` | Lean's `/` is the IEEE quotient; Osprey's `/` aborts `DivideByZero` at a zero divisor and `floatDiv` never does ([BUILTIN-MATH-FLOATDIV](../runtime/0012-Built-InFunctions.md)) |
| `-a` | a negative literal, otherwise `-1.0 * a` | IEEE multiplication by `-1.0` flips the sign of every non-NaN value, zeros included; a NaN stays a NaN and nothing in the fragment observes its sign. Osprey's unary `-` on an untyped name selects integer negation, so it is not emitted |
| `a ^ b`, `Float.pow a b` | `pow (a, b)` | both are C `pow` |
| comparisons | the same operator | IEEE on both sides: every ordered comparison with a NaN is false, `!=` is true |
| `&&`, <code>&#124;&#124;</code>, `!`, `∧`, `∨`, `¬` | `&&`, <code>&#124;&#124;</code>, `!` | |
| `if c then a else b` | `match c` with `true` and `false` arms | |
| `Float.sqrt`, `.exp`, `.sin`, `.cos`, `.tan`, `.asin`, `.acos`, `.atan`, `.sinh`, `.cosh`, `.tanh`, `.asinh`, `.acosh`, `.atanh`, `.log2`, `.log10`, `.floor`, `.ceil`, `.abs` | the builtin of the same name | the same C library function ([BUILTIN-MATH](../runtime/0012-Built-InFunctions.md)) |
| `Float.log` | `ln` | natural logarithm on both sides |
| `Float.atan2 y x` | `atan2 (y, x)` | |
| `min a b`, `max a b` (`Float`) | private helper `leanMin` / `leanMax` (`match a <= b`) | Lean's `Min Float` / `Max Float` uses `if a ≤ b`, which differs from IEEE `llvm.minimum`/`llvm.maximum` on `NaN` and signed zeros (`-0.0` vs `+0.0`); the helper matches Lean bit-for-bit |
| `Float.round x` | private helper `leanRound` (ties away from zero via `floor`/`ceil`) | C `round` takes ties away from zero while Osprey's `round` takes ties to even; `x - floor x` and `ceil x - x` are exact by Sterbenz's lemma and preserve `±0.0`, `±Inf` and `NaN` |
| `Float.toInt64 x` | private helper `leanFloatToInt64` (`floatToInt` + Lean saturation) | truncates toward zero in range, maps `NaN` to `0`, and saturates out-of-range/infinite values to `INT64_MIN`/`INT64_MAX`, matching Lean's `Float.toInt64` on every binary64 bit pattern |
| `Int64` `+`, `-`, `*`, `-a` | `wrapAdd`, `wrapSub`, `wrapMul`, `wrapSub (0, a)` | two's-complement 64-bit wrapping arithmetic, total on both sides |
| `Int64` `a / b` | private helper `leanInt64Div` (`intDiv` + Lean's total cases) | truncates toward zero; `a / 0` is `0` and the least `Int64` divided by `-1` is itself, as Lean has them |
| `min a b`, `max a b` (`Int64`) | `min (a, b)`, `max (a, b)` | signed 64-bit integer order agrees identically |
| `Int64.toFloat n` | `toFloat n` | IEEE round-to-nearest-even conversion on both sides |

Refused because the two sides differ or Osprey has no equal: `Float.exp2`, `Float.cbrt`, `Float.scaleB`, `Float.toUInt64`, `Int64` remainder `%`, and `Nat`/`Int` types.

### Literals [MATH-CODE-LITERALS]

A literal is emitted as the same decimal: digit for digit, with `.0` appended to an integer and an exponent applied by moving the point. A literal that is not finite in binary64 is refused. Lean's `OfScientific` and Osprey's literal reader are separate conversions, so their agreement is checked, never assumed: the oracle compares the bits of every literal of every tracked source ([MATH-CODE-ORACLE]).

## Generated module [MATH-CODE-EMIT]

One math source generates one ML-flavor module.

- `namespace a.M` generates `namespace a` and `module M`; `namespace M` generates `module M` in the project's default namespace; a source with no namespace generates `module <file stem>`.
- A `def` is `export`ed; a `private def` is not. The generated Osprey is as tight as the Lean source [MATH-CODE-EMIT-ELEGANT]: a parameter carries an annotation only when Osprey's checker would otherwise give it a type other than its Lean type, and a definition keeps a `name : type` header only when annotating every parameter still leaves its result open. The emitter does not predict the checker; it asks it. It emits the module, infers it, annotates the first parameter of each definition that does not infer its Lean type (a `Float` may also infer `number`, which keeps every float a caller passes), and repeats until every definition matches. The checker is the only authority because the rules are not obvious: arithmetic between open values defaults them to `int` (`b * k * k` in `1.0 + b * k * k`), and `floatDiv` is open over `int` too, so `g (w, q) = w * w + floatDiv (w, q)` left bare takes `int`. `every_generated_definition_infers_its_lean_types` in `src/toolchain/crates/osprey-math/tests/generate.rs` checks the property against the checker itself.
- Documentation is the Lean docstring; a public definition without one is documented by its name and source file.
- The bytes are a function of the source text and file name alone. Generation reads no clock, locale, environment or other file.
- Every definition of the source appears in source order, or nothing is generated.
- The module is already in the formatter's form: `osprey fmt --check` accepts it unchanged.

### Untracked by default [MATH-CODE-UNTRACKED]

The module is written to `<project>/.osprey/math/<source path>.ospml`, and only when its bytes change. For a source inside an installed package, `<project>` is the app the package is installed in, never the package: an installed release is verified by its digest, so a build writes nothing into it. The generator writes a `.gitignore` holding `*` into `.osprey/math/`, so in any repository generated modules are untracked unless someone deliberately runs `git add -f`. A generated module is never a source of truth: a build regenerates it from the `.lean` file and overwrites any edit.

## LLVM target [MATH-CODE-LLVM]

`osprey_lean::generate_llvm` writes LLVM IR from definitions over `BitVec`, Lean's machine word. The compiler puts that IR in the programs it builds: `osprey-codegen`'s build generates the [checked integer operations](../language/0037-ArithmeticEffects.md#integer-operations--arith-checked-math) this way.

- The source imports `llvm_ops`, opens `Llvm` and holds one namespace. Each definition has a docstring, takes words of one width, and answers words and truth values. Over `BitVec w` it becomes a function for 8, 16, 32 and 64 bits; over `BitVec 64`, for example, only that one.
- `@[inline]` makes the function `alwaysinline`; `@[noinline]` keeps it out of line and cold.
- `+ - *`, `=`, `!=`, `<` (unsigned) and `∧` are one instruction each. `BitVec`'s overflow tests become LLVM's `with.overflow` intrinsics, and stand only beside the operation they are about, on the same operands.
- `sdiv`, `srem`, `udiv` and `urem` come from `llvm_ops.lean`, where each takes a proof that LLVM defines it for its operands. A definition that divides without the tests is rejected by Lean.
- Any other term, a literal that one of the widths cannot hold, or a name used twice is refused, and nothing is generated.

The generator is tested. A test in `osprey-codegen` compiles the IR it wrote with Clang and compares it with exact arithmetic: every pair of 8-bit operands, and every pair of numbers near a bound, a power of two or zero at the other widths.

## Refusals [MATH-CODE-REFUSALS]

A refusal names the 1-based line, the column in Unicode scalar values and the shortest change that would make the source readable. It is reported at the `.lean` path. A source with any refusal generates nothing, and the project does not build ([COMPILER-RED-FAILS](ErrorMessages.md#errors-stop-the-build-compiler-red-fails)).

The vocabulary is closed, and each code has a test with a minimal near-miss: `UnsupportedCommand`, `UnsupportedTerm`, `UnsupportedType`, `UnsupportedFunction`, `UnsupportedLiteral`, `LiteralOutOfRange`, `UnknownName`, `ReservedName`, `ShadowedName`, `DuplicateName`, `ArityMismatch`, `TypeMismatch`, `NestedConditional`, `MultilineApplication`, `NamespaceShape`, `UnexpectedToken`.

A type error inside a generated module is a generator defect, reported at the generated path, never a fault in the user's mathematics.

## What generation does not claim [MATH-CODE-CLAIMS]

A generated function is not a proof and claims no theorem. `Float` is binary64, not ℝ: a definition over `Float` is a floating-point algorithm, and its distance from the real-valued formula is not measured here. The evidence that generated code computes what Lean computes is the oracle below, on the points it records, and nothing beyond them.

## Verification [MATH-CODE-VERIFICATION]

| Check | Proves |
| --- | --- |
| Reader and emitter goldens, in `osprey-math` | every fragment row reads and emits; every refusal fires on its near-miss; output is byte-identical across runs |
| Compiler agreement | every generated golden is accepted by the real compiler |
| Lean acceptance [MATH-CODE-ORACLE] | every tracked math source is accepted by the pinned Lean; for the oracle corpus, the bits Lean computes equal the bits the generated module computes under GC, ARC and wasm32, including every literal |
| Converted packages | a package whose mathematics moved to `.lean` keeps its recorded outputs byte for byte |

Lean acceptance runs where the pinned Lean is installed (`make -C src/osprey/examples/proof math`); the other rows run in `make ci` with no Lean.

## Commands [MATH-CODE-COMMANDS]

- `osprey math <file.lean>` prints the generated module, or the refusals with exit code 1. It writes nothing.
- Checking a `.lean` math source alone (`osprey <file.lean> --check`) or opening it in the language server reads it as Lean through `osprey-math` instead of parsing it as Osprey syntax ([#1035](https://github.com/Nimblesite/osprey/issues/1035)).
- Checking, building, running or testing a project generates its math sources first.

## Standard library [MATH-CODE-LIBRARY]

`@osprey/math` is Osprey's standard library of well-known formulas, and it holds no Osprey code: every function is a Lean definition. Where Mathlib defines or states the formula, the definition is Mathlib's formula at the pinned commit (`1ccd71f89cbbd82ae7d097723ce1722ca7b01c33`), the docstring names the Mathlib declaration and quotes its source, and the package carries Mathlib's Apache-2.0 licence and the authors' notices. The definitions are over `Float`, so three Mathlib notations that core Lean does not define for `Float` are respelled: `x⁻¹` as `1 / x`, `√x` as `sqrt x` and `π` as `pi`. A function added to the library follows the same rule: find the Mathlib declaration first, and restate it.

## Workbench [MATH-CODE-WORKBENCH]

The Proof Workbench's "mathematics in, Osprey out" activity ([spec 0051](https://github.com/Nimblesite/osprey-native/blob/main/docs/specs/applications/0051-ProofWorkbench.md)) edits a `.lean` document and displays what the toolchain generated from it. The application holds no reader, generator or second format. It shows four statuses, each from its own evidence and none implying another: `Generated` (this revision generated), `Typechecked` (the compiler accepted those exact bytes), `Tested` (recorded points agree) and `EquivalenceProved` (a kernel-checked certificate; unavailable, and shown as unavailable). An edit clears every status before a new one is granted.

## Limits and follow-on fragments [MATH-CODE-LIMITS]

Not in fragment 1, each refused by name until its fragment is specified with its own meaning table, refusals and oracle: unbounded integer types (`Nat`, `Int`); `structure` and record values; `match`, recursion and `where`; `fun` and function-typed parameters; imports between math sources and `open`; definitions over Mathlib's `ℝ`, which need a declared binary64 approximation profile; solving, summation, differentiation and any other form whose algorithm the source does not state.
