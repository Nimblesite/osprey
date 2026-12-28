🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](../tooling/ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Pluggable type disciplines [TYPES-DISCIPLINE]

**Status:** **implemented and gated except where marked**: the marker, the registry, the checker process with one deadline over build, spawn, request and response, protocol version 2 with imported signatures, `omitted[]` and checker-declared `dependencies`, keyed binary and result caches, outline-only parsing of disciplined sources, erasure ascribed to the written signature, and four reference disciplines (`passthrough`, `bounded`, `dependent`, `leanexport`) under GC, ARC and wasm32 in `make _test_disciplines`. Open: exported types and values rendered in an inferred `hm` signature (named in `omitted[]` today) and theory evolution below. Delivery: [the proof plan](../../plans/proofs/proof-kernel-lean-bridge-and-mathlib.md#pluggable-type-disciplines-proof-completion-disciplines). Dependent disciplines: [spec 0049](0049-DependentTypesAndProofs.md). This contract stands on its own: it is the mechanism by which any type system other than Hindley-Milner checks an Osprey module, and it is complete before any such system exists.

## Aim `[TYPES-DISCIPLINE-AIM]`

Osprey has one type system today, the Hindley-Milner discipline of [spec 0004](0004-TypeSystem.md), and it stays the type system of every Osprey program. This contract lets a **module** opt into a different checker, called a **discipline**, without the compiler learning what that checker does. The flavors of [spec 0023](0023-LanguageFlavors.md) made syntax pluggable above one canonical AST; disciplines make typing pluggable above the same AST and the module signatures of [spec 0025](0025-ModulesAndNamespaces.md). Three consequences:

1. A dependent type theory, a refinement-type checker over an SMT solver, a higher-order logic, a separation logic or a linear type system is a **package**, written in Osprey, published like any other, and chosen per module.
2. Modules under different disciplines link into one program. They meet at the signature boundary; nothing below the canonical AST knows which discipline checked a module.
3. The compiler never grows a second type system. `src/toolchain/crates/osprey-types` gains one dispatch point and no theory.

## Guarantees are pluggable, never baked in `[TYPES-DISCIPLINE-PLUGGABLE]`

**This is what separates Osprey from other languages with verified guarantees.** They build one contract syntax and one proof system into the language: `requires` and `ensures` are keywords in the grammar, and the compiler owns what they mean. Someone who wants a different notation, a different logic or a different kind of promise has to change the language or leave it.

Osprey bakes in neither. A guarantee system is a package. It brings its own syntax, its own rules and its own checker, and anyone can write, publish, fork or replace one. These rules are normative:

1. `[TYPES-DISCIPLINE-PLUGGABLE-SYNTAX]` **The notation belongs to the package.** The Osprey grammar has no contract keyword and never gains one. The seam hands a checker the module's source, comments and AST, and the checker decides what a promise looks like. No notation is privileged, those of Osprey's own packages included.
2. `[TYPES-DISCIPLINE-PLUGGABLE-SYSTEM]` **The meaning belongs to the package.** Ranges, contracts, units of measure, access rules, protocols, theorems and house rules nobody else needs all plug into the same place. The compiler does not know which one is running.
3. `[TYPES-DISCIPLINE-PLUGGABLE-OWN]` **Users define their own.** A guarantee written by a user has the same standing as one written by the Osprey project: same registry, same protocol, same diagnostics, same editor services. If an Osprey package can do something a user's package cannot, that is a bug in the seam.
4. `[TYPES-DISCIPLINE-PLUGGABLE-FLAVORS]` **One guarantee serves every flavor.** Default, ML, Python, TypeScript and Dart lower to one AST, so a checker is written once, and a promise made in one flavor binds callers in all of them. A guarantee that works in only some flavors is a bug.
5. `[TYPES-DISCIPLINE-PLUGGABLE-EDITOR]` **Pluggable does not mean second class in the editor.** Guarantees have IntelliSense: errors as you type, hover, completion, signature help and colouring. See [LSP-GUARANTEE-INTELLISENSE](../tooling/0020-LanguageServerAndEditors.md#intellisense-for-guarantees-lsp-guarantee-intellisense).

6. `[TYPES-DISCIPLINE-PLUGGABLE-JOY]` **Using a guarantee is a joy.** Flexibility is no excuse for a clumsy experience. Guarantees must be beautiful to read, elegant to write and a delight to use, whoever wrote the package:
   - **It reads like a thought.** A promise is one short line beside the code it protects, with no ceremony around it.
   - **It starts in one step.** Add the package, name it in the file header, write the first promise. Nothing else to configure.
   - **The editor leads.** Completion offers the next thing to write, hover explains it in plain words, and errors arrive as you type.
   - **A refusal helps.** It names the promise, shows the values that break it and says how to fix it. Nobody needs to know proof theory to act on it.
   - **Proof stays out of the way.** The checker does the work it can do alone, and asks for help only when it truly needs it.

   An experience that is correct but unpleasant is unfinished, and is logged as a bug.

Osprey's own packages already use three unrelated notations through this one seam:

| Package | What its author chose to write | What it checks |
| --- | --- | --- |
| `bounded` | `// @bound pct in 0..100` | integer ranges, by interval arithmetic |
| `dependent` | `library`, `def` and `theorem` lines inside the module | definitions and theorems, by the proof kernel |
| `leanexport` | `uses lean <Name> from <certificate>` | cited Lean theorems, re-checked from their certificates |

A team that prefers another style writes another package. Both lines below are illustrations, not shipped packages. They state a similar promise in two notations, and neither needs a change to Osprey:

```osprey
// guard: tank.litres + added never exceeds tank.capacity
// {pre: added <= room(tank)}  {post: litres(answer) = litres(tank) + added}
```

**Where this stands.** Selection, separate checkers, the protocol and diagnostics are built. Open: on 0.51.1 a `bounded` Dart module is refused with a `discipline-error` about its signature, and editor services beyond diagnostics do not yet reach a user's own notation. Both fall short of the rules above, the experience in rule 6 included.

## Design principles from the literature `[TYPES-DISCIPLINE-PRINCIPLES]`

These rules are normative. Each states the research it comes from, how Osprey meets it, and where it is tested or still open.

1. `[TYPES-DISCIPLINE-PRINCIPLES-OPTIONAL]` **An optional type system never changes what a program means.** Pluggable types are layered over a language whose run-time semantics do not depend on them [Bracha 2004]; practical checkers run as separate plug-ins over one host type system [Papi et al. 2008]. Osprey: a discipline only accepts or rejects and returns an erased module, and a program with no marker is compiled exactly as before ([TYPES-DISCIPLINE-NO-HARM]). The [corpus test](../../../src/toolchain/crates/osprey-project/src/discipline/tests/markerless.rs) compares LLVM IR and diagnostics with and without discipline erasure.
2. `[TYPES-DISCIPLINE-PRINCIPLES-KERNEL]` **One small trusted checker; everything else proposes.** Only a small kernel's acceptance counts, and its results should be re-checkable by an independent implementation [Gordon, Milner and Wadsworth 1979; Barendregt and Wiedijk 2005]. Lean 4 keeps a small kernel and exports terms for external checkers [de Moura and Ullrich 2021], and an independent checker for Lean 4's kernel now exists [Carneiro 2024]. Osprey: a checker is a separate process; proof disciplines share one kernel ([spec 0055](0055-ProofKernelAndLeanBridge.md)); the erased module is re-checked by HM, so a faulty checker can accept a false theorem but cannot hand the backend an ill-typed program.
3. `[TYPES-DISCIPLINE-PRINCIPLES-CHECK]` **Check against declared types at the boundary; do not infer across it.** Dependent types lose decidable inference and principal types [Wells 1999; Huet 1975]; the standard remedy is bidirectional checking against stated types [Pierce and Turner 2000; Dunfield and Krishnaswami 2013, 2021]. Osprey: modules of different disciplines meet only at declared HM signatures, and the erased module is checked against the signature its checker wrote.
4. `[TYPES-DISCIPLINE-PRINCIPLES-RIGID]` **Declared type variables are rigid.** An annotation's type variables are skolems, so a body that fixes or merges one is less general than its declaration [Peyton Jones, Vytiniotis, Weirich and Shields 2007; Dunfield and Krishnaswami 2013]. Without this a boundary signature can promise more than its code delivers. Osprey: [TYPE-GENERICS-FN](0004-TypeSystem.md), tested in `src/toolchain/crates/osprey-types/src/generics_decl_tests.rs` and `src/osprey/examples/failscompilation/generic_binder_less_general.ospo`.
5. `[TYPES-DISCIPLINE-PRINCIPLES-ERASE]` **Erase only what cannot be used at run time, and say why.** Extraction removes proofs and types [Paulin-Mohring 1989; Letouzey 2002]; indices need not be stored [Brady, McBride and McKinna 2003]. Modern dependent languages make run-time relevance part of the type, with quantity 0 marking what is erased [McBride 2016; Atkey 2018; Brady 2021]. Osprey: an erased item vanishes from the erased module, so code that still names it fails the HM check of that module; an erased item can never be silently used. A discipline whose erasure is not line-based must state its relevance rule.
6. `[TYPES-DISCIPLINE-PRINCIPLES-PURE]` **Proofs are pure; effects stay on the HM side.** Dependent types and effects meet safely only when specifications cannot perform effects [Swamy et al. 2016]. Osprey: proofs are erased before effect checking, and the erased module is effect-checked by HM against its signature's rows ([TYPES-DISCIPLINE-BOUNDARY]).
7. `[TYPES-DISCIPLINE-PRINCIPLES-SPECTRUM]` **Refinement and dependent types are different points on one line, and both must plug in.** Refinement types over a decidable logic keep inference automatic [Freeman and Pfenning 1991; Rondon, Kawaguchi and Jhala 2008; Vazou et al. 2014]; full dependent types need proofs. Osprey: `bounded` (refinement) and `dependent` and `leanexport` (dependent) use the same seam ([TYPES-DISCIPLINE-REFERENCE]).
8. `[TYPES-DISCIPLINE-PRINCIPLES-IDENTITY]` **A theory has an identity, and changing it re-checks.** A fork that changes axioms or rules is a different theory and inherits no verdicts ([TYPES-DISCIPLINE-EVOLUTION]). Osprey: results are cached by request, checker binary and every file the checker read; keying by theory identity is open ([the proof plan](../../plans/proofs/proof-kernel-lean-bridge-and-mathlib.md#pluggable-type-disciplines-proof-completion-disciplines)).

## Definitions `[TYPES-DISCIPLINE-DEF]`

A **discipline** is a checker that, given a module and the signatures of everything it imports, either rejects the module with diagnostics or accepts it and produces two artifacts:

- an **export signature**: a `signature` block in the sense of [MODULES-SIGNATURE](0025-ModulesAndNamespaces.md#signatures-modules-signature), typed entirely in HM types, describing every item the module exposes to other modules;
- an **erased module**: Osprey source, in any flavor, that implements that signature and contains nothing the HM pipeline does not already accept.

The compiler ships one discipline and knows the shape of all of them:

| Discipline | Marker | Checker | Export signature | Erased module |
| --- | --- | --- | --- | --- |
| `hm` (default) | none, or `// osprey: types=hm` | `osprey_types::check_program`, in process | inferred, as today | the module itself |
| any other | `// osprey: types=<name>` | the package registered under `<name>`, as a separate process | written by the checker | written by the checker |

`hm` is not special-cased anywhere except that it has no process boundary and no erasure step; it is the identity discipline.

## Theory identity and correction `[TYPES-DISCIPLINE-EVOLUTION]`

This is a delivery target, expanded in [the proof plan](../../plans/proofs/proof-kernel-lean-bridge-and-mathlib.md#pluggable-type-disciplines-proof-completion-disciplines). The generic seam is implemented; the complete identity, fork and invalidation acceptance described here remains required evidence.

A discipline can be replaced or forked through the registry without embedding its theory in the compiler. Its artifact identity includes package/version, checker binary, rule revision, axiom policy and dependency signatures. Changes invalidate affected caches and proof receipts transitively. Rebuilding under a different discipline must actually recheck the module; an old Checked result cannot be relabelled or reused across incompatible identities.

A checker implementation fix, an axiom-policy change and a change of logical rules are distinct events. The latter two require explicit profiles or separately named forks, with recorded migration results and fresh validation. Proofs using a withdrawn assumption remain unavailable until reconstructed. Not implemented yet — no restricted-axiom fork exists; its concrete controls are: removing `Quot.sound` must refuse the current `OAI.PrefixFlows.Interspersed.push_inj` certificate, while the axiom-free `Nat.add_comm` certificate still checks. Cross-discipline proof use needs a checked translation or an explicit interface contract; the HM boundary does not transfer unexpressed guarantees.

Lean is the reference oracle for the first compatible theory, not a mandatory dependency of every discipline or an authority that overrides Osprey's soundness rules. Known unsound oracle behaviour must have a rejection regression. Every fork documents its intended rules and assumptions; switching disciplines is a correction mechanism, not evidence by itself that a theory is consistent. See the [proof messaging contract](../../messaging/osprey.md#proof-development-and-the-lean-oracle).

## Registry `[TYPES-DISCIPLINE-REGISTRY]`

A discipline is a package ([spec 0029](https://github.com/Nimblesite/osprey-packages/blob/main/docs/specs/ecosystem/PackageManagement.md)) whose manifest declares one table:

```toml
[package]
name = "@osprey/lean4"

[discipline]
name = "lean4"                   # the word after `types=`
checker = "src"                  # an Osprey program: one source file, or a project directory
                                 # with its own osprey.toml whose entry is the checker
```

- The compiler holds no list of discipline names, no knowledge of any theory, and no code that runs only for one discipline. A CI test (`src/toolchain/crates/osprey-project/tests/discipline_purity.rs`) scans the code under `src/toolchain/crates/` for every registered discipline name in a string literal and for the words `tactic`, `theorem`, `refinement` and `lean4` anywhere, and fails on a hit outside comments and test modules. `kernel` is not searched because it is the keyword of the `kernel` handler region of spec 0035 and names the GPU pipeline throughout; the proof kernel lives under `src/osprey/examples/`, never under `src/toolchain/crates/`.
- A project uses a discipline by listing its package under `[dependencies]`; nothing else is configured. Two dependencies registering the same `name` is a `discipline-error` at project load, naming both packages.
- The checker program is built once by the ordinary build pipeline, under the project's memory backend, and cached beside the package by content hash. A discipline is therefore itself an Osprey program under every rule of the language: no panics, typed `Result`, both backends, wasm32 where the package claims it.

## Selection `[TYPES-DISCIPLINE-SELECT]`

The marker `// osprey: types=<name>` (or `# osprey: types=<name>` in Python flavor) sits in the file header beside the flavor marker and is read by the same scan as [FLAVOR-SELECT](0023-LanguageFlavors.md#flavor-selection). Precedence, highest first:

1. the file marker;
2. `[project].types = "<name>"` in `osprey.toml`, applied to every project source without a marker;
3. `hm`.

`[TYPES-DISCIPLINE-SELECT-LONE]` **A named discipline is never ignored.** Given one file whose discipline is not `hm`, `--check`, `--run`, `--llvm` and `--compile` load the project that lists the file, so they give the project check's verdict and run the project's entry. When no project lists the file, nothing says which package checks it, and the compiler and the language server refuse it at the header: "Nothing checks the `bounded` guarantees in this file, because it is not part of a project." Neither ever reports `ok` for a file its discipline did not check. `--symbols`, `--ast` and `--source-graph` describe such a file without judging it.

`[TYPES-DISCIPLINE-UNREAD]` **A contract is never ignored in silence.** A module with neither a `types=` header nor a project `types`, but with a line comment that opens with `@bound`, `@requires`, `@ensures`, `@law` or `@demands` in any letter case, on its own line or after code, gets one warning at the first such line, which counts them: "Nothing checks the 3 contract lines in this module, because it names no type discipline." The compiler prints it on stderr and the language server shows it, for a lone file, for one file of a project and for the whole project, in every flavor. It never changes the exit code or a program's output, `--warnings-as-errors` does not count it, and `--no-warnings` hides it. It becomes an error once Perception's 84 such modules name a discipline ([#828](https://github.com/Nimblesite/osprey/issues/828)). A comment that only mentions such a word, and a `/* */` or `(* *)` comment, whose tags documentation tools read, stay comments. `types=hm` in the header says that the module's contracts are deliberately unchecked. Modules of a package installed under `.osprey/packages` are not judged, because whoever uses the package cannot edit them. In a module with a discipline, its checker answers for every one of these words: `bounded` checks `@bound`, `@requires` and `@ensures` and refuses `@law` and `@demands`; `dependent` and `leanexport`, like every checker served by `Checker::serve`, refuse all five; `passthrough`, which exists to show the round trip and checks nothing, leaves them as comments.

A name no listed package provides is one `discipline-error` diagnostic on the marker, and the module is not checked by anything else. A marker in a file with no namespace or in a file selected as a Python source is read the same way; discipline and flavor are orthogonal, and every pair is legal.

## Seam `[TYPES-DISCIPLINE-SEAM]`

Project assembly ([MODULES-PROJECT](0025-ModulesAndNamespaces.md#project-assembly-modules-project)) already orders modules by their import graph and checks them with signatures of their imports in hand. The seam is one function on that path, called once per module, in front of `check_program`:

```text
check_module(module, imported_signatures) ->
    Accepted { signature, erased_program }
  | Rejected { diagnostics }
```

- For `hm` it calls `check_program` and returns the inferred signature and the module unchanged.
- A disciplined module is parsed only for its outline (namespaces, modules, imports), which orders the seam and gathers import signatures; its own syntax belongs to its checker, so the HM frontend never reports errors in it ([PROOF-SOURCE-DISCIPLINE](0049-DependentTypesAndProofs.md#rules)).
- For any other discipline it runs the registered checker process, parses the erased module through the ordinary frontend of the flavor it declares, and checks the erased module **with `check_program` against the signature the checker wrote**, under the signature-ascription rules of [MODULES-SIGNATURE]. A checker whose erased output does not satisfy its own signature is reported as a `discipline-error` naming the checker, never as a type error in the user's module.
- The result is consumed exactly where `check_program`'s result is consumed today. Inference, effect checking, redundancy analysis, monomorphisation, resolution and code generation never see the discipline name; a reviewer who finds a branch on it below the seam moves the logic into the checker before merge. This extends [FLAVOR-BOUNDARY](0023-LanguageFlavors.md#canonical-ast-boundary) from syntax to typing.

Because every erased module passes `check_program`, a discipline cannot introduce an ill-typed program to the backend: the worst a wrong checker can do is reject a correct module or accept a module whose erased form is HM-correct but means something else, and the second is the discipline's trust problem, documented by that discipline ([PROOF-TRUST](0055-ProofKernelAndLeanBridge.md#trust-proof-trust) for `lean4`).

## Checker protocol `[TYPES-DISCIPLINE-PROTOCOL]`

The checker is a separate process so that the compiler links no discipline, a checker fault cannot take the compiler down, and a discipline can be any size. One request on standard input, one response on standard output, JSON, in the style of the language server of [spec 0020](../tooling/0020-LanguageServerAndEditors.md):

```json
{ "version": 3,
  "mode": "module",
  "module": { "path": "src/Group/Basic.ospml", "flavor": "ml", "source": "...",
              "ast": { "program": { "statements": [ { "kind": "Function", "name": "double", "position": { "line": 2, "column": 0 } } ] },
                       "comments": [ { "line": 1, "column": 0, "text": "// @requires n > 0" } ] } },
  "imports": [ { "name": "Core.Nat", "discipline": "hm", "signature": "signature ... ", "omitted": [], "effect_disciplines": {}, "facts": "" } ],
  "options": { "project_root": "...", "cache_dir": "...", "compiler": "..." } }
```

```json
{ "version": 3,
  "result": "accepted",
  "signature": "signature Group.Basic\n    mul_inv_cancel_left : ...",
  "erased": { "flavor": "ml", "source": "..." },
  "diagnostics": [],
  "effect_disciplines": { "Vault::Ledger": "contracts" },
  "facts": { "Basic": "..." } }
```

- `imports[].signature` is the export signature of each imported module in ML signature syntax, whatever discipline produced it; a checker reads HM signatures and nothing else about other modules. Imports are supplied in dependency order; the checker never reads source files itself.
- `diagnostics[]` carry `code`, `severity`, `range` and `message`; the compiler prefixes `code` with `<name>/` and prints them through the ordinary diagnostic channel, so editors and `osprey check` show a discipline's error exactly as they show a type error.
- A checker that exits non-zero without a well-formed response, exceeds the per-module time limit of `[discipline].timeout_seconds` (default 600), or writes an erased module the frontend cannot parse, yields one `discipline-error` with the exit status and the captured stderr tail. The compiler never panics on checker output.
- The protocol is versioned; a checker that answers with an unsupported `version` is a `discipline-error`. The compiler speaks **version 3**: version 2 added `imports[]` and `omitted[]`, version 3 added `module.ast` and `effect_disciplines`.
- `[TYPES-DISCIPLINE-PROTOCOL-AST]` `module.ast` is the canonical AST of the module ([VERIFY-EMBEDDING-AST](0058-ContractsAndVerifiedCode.md#7-canonical-ast-embedding-and-end-to-end-semantics-verify-embedding)), the one tree every flavor lowers to, so a checker reads structure instead of scanning text. `program` encodes each node of `src/toolchain/schemas/ast.td`: a type is an object of its fields, a union variant an object whose `kind` is the variant name with positional slots `_0`, `_1`; a variant's own field named `kind` is written `variant_kind`, so no object repeats a member name and a strict JSON reader accepts every tree; an optional field is `null` when absent; a position is `{ "line", "column" }` (1-based line, 0-based byte column). A block that only wraps one expression is that expression. The members of a node are written in schema order, which is source order for the parts of an expression (a call writes `function` before `arguments`, a match `value` before `arms`), so a walk in member order visits a function body as its author wrote it. `comments` lists every comment of the source in order, markers included, at the position it starts. The encoder is generated from the schema (`make models`), so a new node is exported the moment it exists. `ast` is `null` when the frontend of the module's flavor reports a syntax error: the module is then written in the checker's own language, and `source` is all there is. `osprey <file> --ast-json` prints the same object on one line, so a checker's own tests build requests without a second parser.
- `[TYPES-DISCIPLINE-PROTOCOL-GUARD]` `effect_disciplines` in a response maps an effect of the module, by its path inside the namespace (`Module::Effect`), to the discipline every module that installs a handler for it must be checked by ([VERIFY-EFFECTS-ANYWHERE](0058-ContractsAndVerifiedCode.md#6-contracts-on-algebraic-effects-handlers-and-concurrent-protocols-verify-effects)). The compiler compares the names and never reads them: a `handle` or `handler` for a tagged effect in a module checked by anything else, `hm` included, is refused where the effect resolves, with `Cannot install a handler for effect 'E' in an 'hm' module because 'E' requires discipline 'D'. Add '// osprey: types=D' to this module or move the handler into a 'D' module.` `handle E as cap` is refused the same way (`Cannot create an instance of effect 'E' ...`): the capability it mints would carry an unchecked handler under a local name. A checker that tags an effect is responsible for the capabilities its own module hands out: a module it accepted that passes one to code outside the discipline has let that code handle it. Performing a tagged effect is unrestricted. A tag names an effect the response's own signature exports and the checker's own discipline; a tag on any other path, or for any other discipline, is a `discipline-error`, never a guard that silently guards nothing. Each import carries the tags of the module it names, so a checker knows which imported effects are guarded.
- `[TYPES-DISCIPLINE-SIGNED]` A checker may answer an accepted module with an empty `signature`: the compiler then signs the erased module itself, inferring it together with the files of the project it imports, directly or through one another, exactly as it infers an `hm` module an importer needs. A checked module may therefore import any module of its project, and a checker never runs the compiler on a lone file that cannot resolve its imports. An erased module that does not type-check with its imports is a `discipline-error` naming the first type error.
- `[TYPES-DISCIPLINE-FACTS]` A promise holds for every caller ([#603](https://github.com/Nimblesite/osprey/issues/603)). An accepted response may carry `facts`: for each module its signature exports, keyed by the module's name in that signature, what the discipline promises about the module's exports, in the discipline's own words. The compiler never reads them; facts for a module the signature does not export are a `discipline-error`. Each import carries the facts of the module it names (`imports[].facts`, empty when there are none). A module that imports a module with facts, checked by any other discipline (`hm` included) and written in any flavor, is sent to the discipline that wrote them with `"mode": "caller"` and only the imports that discipline wrote: the checker judges the module's uses of those imports and nothing else, answering `rejected` with diagnostics, or `accepted` with no signature and no erased module, which the compiler discards. A module of the same discipline receives the facts in its ordinary `"mode": "module"` request and judges the same uses itself. A checker that writes no facts never receives a `caller` request, so the field is additive and the version stays 3.
- A cached response is reused only for the same request line (module source with its comments, its AST and the signatures of its imports) answered by the same checker binary beside the same compiler ([VERIFY-STABILITY-CACHE](0058-ContractsAndVerifiedCode.md)), while every file the response lists under `dependencies` is unchanged.
- A checker's signatures are declared in the namespace of the module ascribed to them: inside the file-scoped `namespace` of the erased module when it has one.
- A checker may answer `"capabilities"` to a probe request listing optional services it offers to the language server (hover, goal state at a position, code actions); each is a separate request type in the same protocol and the language server forwards them unchanged. A discipline without them has plain file-level diagnostics and nothing else, which is complete.

- A response may list `dependencies[]`: files outside the request the checker read to decide (a proof certificate, say), relative to the project root. A reply that names none read nothing else.

Results are cached by the hash of the request and the checker binary, beside a digest of every listed dependency. The hash only names the entry: the entry records the request line and the checker identity it answers, and a hit compares them whole, so two requests that share a hash never share an answer; an unchanged module with unchanged imports and unchanged dependencies is not re-checked, and a dependency that changes, appears or vanishes is a miss.

## Boundary `[TYPES-DISCIPLINE-BOUNDARY]`

Modules of different disciplines meet only through export signatures.

- **Into a discipline:** a checker receives the HM signatures of its imports. How it interprets HM types, effect rows and unions is its own rule, documented by the discipline ([PROOF-BOUNDARY](0049-DependentTypesAndProofs.md#rules) for `lean4`); it must accept every HM signature or reject the import with a diagnostic, never silently narrow it.
- **Out of a discipline:** only items in the export signature exist to other modules, and every one of them has an HM type. Anything the discipline's theory can express but HM cannot (a proof, a universe, a refinement predicate, a linearity annotation) is either erased from the signature or kept private. An importer that names a private item gets the ordinary unknown-export error from the HM checker.
- **Effects:** the export signature declares effect rows like any signature; the erased module is effect-checked by `check_program` against them, so a discipline cannot smuggle an undeclared effect.
- **Entry point:** a discipline module may be the entry source if its erased module contains the `main` that [MODULES-ENTRYPOINT](0025-ModulesAndNamespaces.md#entry-point-modules-entrypoint) requires.
- **Cycles** between modules are forbidden as today, whatever their disciplines.

## The existing language is untouched `[TYPES-DISCIPLINE-NO-HARM]`

The rules of [PROOF-NO-HARM](0049-DependentTypesAndProofs.md#rules) are the rules of this contract, restated for the seam alone:

1. A file with no `types=` marker and a project with no `[project].types` are lexed, parsed, inferred, effect-checked and lowered exactly as before; the differential corpus and `src/osprey/examples/` change no `.expectedoutput`.
2. No new token, keyword or operator in `hm` modules. The marker is a comment, as the flavor marker is.
3. No change to `Type`, unification, effect rows, redundancy analysis, monomorphisation or any diagnostic text in `src/toolchain/crates/osprey-types`; the diff of phase 1 is the seam function, the marker scan, the manifest table and their tests.
4. A program that uses no discipline runs no checker process, builds no checker and links nothing new.
5. Deleting the seam and the `[discipline]` table restores the compiler as it was.

`[TYPES-DISCIPLINE-STRUCTURAL]` **Nothing sullies structural typing.** Two closed records with the same fields are the same type ([TYPE-ROW](0004-TypeSystem.md#rows-and-record-type-unification--type-row)), and no feature may add an exception. This holds for every guarantee, and for every feature that computes with types or adds a target:

1. A unit, a secrecy label, a cost, a derivative or a hardware width is never part of a type. It adds no case to `Type` or the AST, changes no unification, adds no subtyping and no constraint to the closed set ([TYPE-CONSTRAINTS](0004-TypeSystem.md#built-in-constraints--type-constraints)), and hides no field or tag in a record.
2. A wrapper record is not a way round this. `{ value: float }` for metres and `{ value: float }` for feet are one type by design, so a guarantee that must tell them apart is kept by its checker, beside the type, as a promise ([TYPES-DISCIPLINE-FACTS]).
3. A checker that loses track of its promise, in a generic function, a list or an `any`, refuses the program or reports the value as unknown. It never guesses and never asks for a type to be changed.
4. Remove the checker and the program has the same types and the same output. Each feature shows this with a test: the whole corpus has the same inferred types with and without it.

A feature that cannot meet these rules is not added.

## Reference disciplines `[TYPES-DISCIPLINE-REFERENCE]`

Four packages prove the seam, two of them dependent:

- **`passthrough`** (`src/osprey/examples/disciplines/passthrough/`): the checker runs `check_program`'s own rules by shelling out to `osprey check` on the module, then returns the module's inferred signature and the module itself as its erased form. It checks nothing new and demonstrates the round trip: an `hm` module importing a `passthrough` module, and the reverse, in the differential corpus under GC, ARC and wasm32, with output identical to the same program under `hm` alone.
- **`bounded`** (`src/osprey/packages/bounded/`): a deliberately small discipline that reads `// @bound n in 0..100` annotations on `int` parameters, checks every call site inside the module against them by interval arithmetic, and erases to plain `int`. It is the template for a real discipline: a theory the HM checker cannot express, diagnostics through the protocol, erasure to HM, and about two hundred lines. The refinement-type discipline over the KLEE/Z3 tooling of [the memory safety plan](../../plans/safety/memory-safety-and-compile-time-ownership.md#symbolic-bug-hunting) grows from this template, outside `src/toolchain/crates/`.
- **`bounded` effect contracts** (`src/osprey/examples/disciplines/bounded_effects_roundtrip/`): the same checker holds `// @requires` and `// @ensures` intervals on effect operations, tags an exported effect that promises a result, and the round trip proves that an `hm` handler for it and a checked arm outside the bound are both refused. For this to work a rendered export signature declares the exported effects of an ML module with their operations ([TYPES-DISCIPLINE-BOUNDARY]); a module of another flavor still lists them in `omitted`.
- **`dependent`** (`src/osprey/examples/disciplines/dependent/`): the first dependent discipline ([PROOF-DISCIPLINE](0049-DependentTypesAndProofs.md#rules)). `library`, `def` and `theorem` lines inside the module are read by the proof kernel's surface reader, checked by the kernel in file order, and erased; the rest of the module is ordinary HM code. Its checker is a judge function handed to `bounded`'s protocol (`Checker::serve`) with the kernel compiled in, so the protocol and the theory each exist once.
- **`leanexport`** (`src/osprey/examples/disciplines/lean/`): a second dependent discipline over the same kernel with a different source of proofs. `uses lean <Name> from <certificate>` lines cite Lean theorems; each pinned `lean4export` certificate is re-checked from an empty environment and listed as a dependency ([PROOF-SOURCE-CITATIONS](0049-DependentTypesAndProofs.md#rules)).

Further disciplines, including the Lean-source `lean4` target of [spec 0055](0055-ProofKernelAndLeanBridge.md), are built on this seam and add nothing to it.

## Verification `[TYPES-DISCIPLINE-VERIFICATION]`

[The proof plan](../../plans/proofs/proof-kernel-lean-bridge-and-mathlib.md#pluggable-type-disciplines-proof-completion-disciplines) is complete when, in CI:

- `passthrough`, `bounded`, `dependent` and `leanexport` build as packages, and the corpus programs that use them pass under both memory backends and on wasm32;
- a program with no marker produces byte-identical output and diagnostics before and after the seam, measured over the whole differential corpus;
- every `discipline-error` case has a test: unknown name, duplicate name, checker crash, checker timeout, malformed response, unparsable erased module, erased module failing its own signature, unsupported protocol version;
- the grep test over `src/toolchain/crates/` is green;
- the benchmark suite shows no change for `hm`-only projects.

## References

- Atkey. "Syntax and semantics of quantitative type theory." LICS 2018.
- Barendregt and Wiedijk. "The challenge of computer mathematics." Philosophical Transactions of the Royal Society A 363, 2005.
- Bracha. "Pluggable type systems." OOPSLA Workshop on Revival of Dynamic Languages, 2004.
- Brady. "Idris 2: Quantitative type theory in practice." ECOOP 2021.
- Brady, McBride and McKinna. "Inductive families need not store their indices." TYPES 2003.
- Carneiro. "Lean4Lean: Towards a verified typechecker for Lean, in Lean." arXiv:2403.14064, 2024.
- de Moura and Ullrich. "The Lean 4 theorem prover and programming language." CADE 2021.
- Dunfield and Krishnaswami. "Complete and easy bidirectional typechecking for higher-rank polymorphism." ICFP 2013.
- Dunfield and Krishnaswami. "Bidirectional typing." ACM Computing Surveys 54(5), 2021.
- Freeman and Pfenning. "Refinement types for ML." PLDI 1991.
- Gordon, Milner and Wadsworth. *Edinburgh LCF*. LNCS 78, 1979.
- Huet. "A unification algorithm for typed λ-calculus." Theoretical Computer Science 1(1), 1975.
- Letouzey. "A new extraction for Coq." TYPES 2002.
- McBride. "I got plenty o' nuttin'." In *A List of Successes That Can Change the World*, LNCS 9600, 2016.
- Papi, Ali, Correa, Perkins and Ernst. "Practical pluggable types for Java." ISSTA 2008.
- Paulin-Mohring. "Extracting Fω's programs from proofs in the calculus of constructions." POPL 1989.
- Peyton Jones, Vytiniotis, Weirich and Shields. "Practical type inference for arbitrary-rank types." JFP 17(1), 2007.
- Pierce and Turner. "Local type inference." ACM TOPLAS 22(1), 2000.
- Rondon, Kawaguchi and Jhala. "Liquid types." PLDI 2008.
- Swamy et al. "Dependent types and multi-monadic effects in F*." POPL 2016.
- Vazou, Seidel, Jhala, Vytiniotis and Peyton Jones. "Refinement types for Haskell." ICFP 2014.
- Wells. "Typability and type checking in System F are equivalent and undecidable." Annals of Pure and Applied Logic 98, 1999.
