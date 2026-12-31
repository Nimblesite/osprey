# Clojure flavor

Goal: ordinary Clojure programs, as Clojure programmers write them, compile to native code and answer what Clojure answers. The flavor has its own syntax tree and lowers to the AST that exists.

Contracts: [spec 0061](../../specs/language/0061-ClojureFlavorSyntax.md), [Language Flavors](../../specs/language/0023-LanguageFlavors.md) and [`any`](../language/any-type-matching.md).

## Rules

- **The AST does not change for it.** What cannot be done without a change is refused, and written here with the reason.
- **Clojure writes the expected output.** Never record one from Osprey. Command: `clojure -M FILE.clj > FILE.expectedoutput`, with Clojure 1.12.0 and UTF-8.
- **Right, or refused.** A form that would answer something else than Clojure is refused by name.
- **An item needs its running program** in `src/osprey/examples/clojure` or its lines in `clojure_flavor/conformance.clj`.

## Done, not released

- [x] Literals, functions of several arities, destructuring, `recur`, closures, exceptions, the macros and the library functions of the spec, each with lines in `clojure_flavor/conformance.clj`. (Fixed in the commit that ticks this line.)
- [x] Four programs run and print what Clojure prints, under garbage collection and reference counting, without a warning: `life.clj`, `describe.clj`, `ledger.clj`, `calc.clj`. (Fixed in the commit that ticks this line.)
- [x] What is missing is refused by name, and an uncaught error ends the program with Clojure's class for it: `clojure_flavor/refusals.rs`. (Fixed in the commit that ticks this line.)
- [x] A recursive walk over nested `any` data type-checks at once. The effect checker followed every way down and took minutes; an arm whose type writes all its functions' rows is charged by the rows (`effect_rows_tests/erased_arms.rs`; `describe.clj` no longer builds in time without it). (Fixed in the commit that ticks this line.)
- [x] `any-type = "deny"` refuses a Clojure file with one error that says why, where it gave one for each function and nine inside the compiler's own code at its first form (`lint_contracts.rs`). (Fixed in the commit that ticks this line.)
- [x] A macro uses Clojure's own functions even where the program defines one of the same name, `(:refer-clojure :exclude [name])` is read, and `assert` ends its message with the test (`clojure_flavor/own_names.clj`). (Fixed in the commit that ticks this line.)

## Open

- [ ] Editor, in this order, because each is wrong until the one before it is right:
  - [x] the outline (`--symbols`) lists the program's own functions and values by the names it wrote, and nothing of the runtime (`osprey-lsp/src/analysis/tests.rs`). (Fixed in the commit that ticks this line.)
  - [ ] hover, completion and go-to-definition read a Clojure name whole (`some?`, `update-in`), and answer from Clojure's library. Osprey's own `map` is not Clojure's;
  - [x] the VS Code extension and the language server claim a `.clj` file that has the marker (`flavor-documents.ts`, `server/scope/files.rs`): it gets its errors and its outline. Until the line above is done, a question about a name gets no answer, never one about Osprey's function of that name (`a_clojure_file_gets_no_answer_about_osprey_names`). VS Code colours the file by itself. (Fixed in the commit that ticks this line.)
  - [x] `osprey fmt` leaves a `.clj` file as it is (`osprey-fmt`, `a_flavor_with_its_own_formatter_keeps_its_layout`). (Fixed in the commit that ticks this line.)
- [ ] `osprey FILE.clj --signature` fails: a top-level value cannot be captured by a project declaration.
- [ ] Clojure files in a project: `clojure_sources` in `osprey.toml`, and one file using another's `ns`.
- [x] Text counted in UTF-16 units, as Clojure counts it, and never cut in the middle of a character [FLAVOR-CLOJURE-TEXT] (`conformance.clj`, `half_of_a_character_is_refused_and_a_sequence_keeps_it_whole`). (Fixed in the commit that ticks this line.)
- [ ] Upper and lower case of letters outside `a` to `z`.

## Refused today

Each is a decision about meaning, not only work:

- [ ] Lazy and endless sequences: `iterate`, `cycle`, `(range)`, `(repeat x)`, `lazy-seq`, transducers.
- [ ] `atom`, `swap!`, `reset!`: need a cell that `any` can hold.
- [ ] Records, protocols and multimethods.
- [ ] `defmacro`.
- [ ] Regular expressions and `format`.
- [ ] Ratios, big numbers, sorted maps and sets.
- [ ] `print` and `pr`: Osprey's `print` always ends the line.
- [ ] `--memory=ownership`: Clojure code shares its values, and that mode refuses a value with a second owner (`[MEM-OWNERSHIP-STATIC]`).
- [ ] Java classes and methods. There is no JVM: these stay refused.
