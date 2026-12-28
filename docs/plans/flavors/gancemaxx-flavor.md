# Gancemaxx flavor

**Status: specified, nothing built. Lowest priority ([backlog map](../README.md#parked)).** The [spec](../../specs/language/0060-GancemaxxFlavorSyntax.md) says what the flavor does. No compiler work starts without the user's go-ahead. "Gancemaxx" is a codename.

**Open issues:** none. [#916](https://github.com/Nimblesite/osprey/issues/916), which it waited for, is fixed on `feat/overwatch-and-proof-kernel`.

## Who it is for

Mainly agents, and nice for humans. An ordinary LLM should read a gancemaxx program with no guide and write one after a short guide. A mark or rule that fails that test changes or goes.

One small cold-read test was run on 26 December 2026: Claude Haiku and Claude Sonnet, one run each, one program with telling names. Both gave all eight output lines correctly; Haiku was least sure of `✅`. No compiler checked what they wrote. Not tested: `on`, the two uses of `?`, `.(x = y)`, `*` exports, calls that wait with `_`, and what the marks cost in tokens (G0.5, G0.6).

Known drawback: `▸`, `→` and `🎭` are not on a keyboard. Each has a typed spelling, and the formatter writes the mark.

## What it is for

A flavor that takes more out of the code than ML does, without touching ML: marks and emoji where they are clear, currying that is easy to turn on and off at a call, no needless brackets, emoji names for functions, implicit effects, matching in place, and no `main`.

Eight programs were written both ways. Seven are taken from the Osprey repositories. The shop program at the top of the spec needs 155 words and symbols where its ML version needs 361.

## What was kept, changed and dropped

| Idea | Outcome | Why |
| --- | --- | --- |
| Match in place | Kept | Asked for |
| No effect names | Kept, with a long name for clashes | 424 of the 554 effects in the repositories have one operation |
| Leading dot for the item | Kept, and a space before the dot now matters | `kind .opened` and `kind.opened` could not be told apart otherwise |
| Field types left out | Kept, except on exported types | Inference gives each field a type parameter, which says nothing to a reader of an interface |
| `Σ` | Kept, for `int` only | Its zero has to be known before types are |
| `🛟` catches a failed result and an arithmetic fault | Changed: faults need `try` | Which one is meant depends on the type, and no rule of the flavor may |
| `pairs ▸ add` takes each pair apart | Dropped | It needs the type of the list. `xs ▸ add 1` follows the ordinary stage rule |
| A filter and a choice mixed freely | Dropped | `a ? b ? c : d` had two readings |
| Answers of one `🎭` list may ask each other | Dropped | Each operation is its own handler, so the order written would change the result |

## What has been checked

- The shop program, lowered to ML by hand, prints the expected lines on Osprey 0.51.2 under GC and ARC. So do the empty cart, the sold-out cart and the overflowing total. Without `try` the compiler refuses the total.
- Full, partial, hole, together and one-at-a-time calls, and the moment a waiting function's effects run, were lowered by hand and gave the expected answers under GC and ARC.
- A script listed every string a small grammar of expressions and lines allows, about 168,000 of 8 to 10 tokens. None had two readings under the final rules. The grammar left out strings, types, `on` and `🎭` lists of several answers, and the script was a throwaway: G1 replaces it. [FLAVOR-GANCE-MATCH-TEST] came later and was not in it.

None of this is a proof, and all of it is about hand-written ML, not about a frontend.

## Before it can be built

- [ ] G0.1 The user's go-ahead.
- [ ] G0.2 [Effect functions](../safety/algebraic-effects-and-structured-concurrency.md) ([EFFECTS-FN](../../specs/language/0017-AlgebraicEffects.md#effect-functions-effects-fn)) and [implicit effects](../../specs/language/0017-AlgebraicEffects.md#implicit-effects-effects-implicit). Every `⚡` and `🎭` lowers to one of them. An operation declared nowhere takes its effect name from the operation, so [EFFECTS-IMPLICIT] has to allow the two to be the same.
- [x] G0.3 [#916](https://github.com/Nimblesite/osprey/issues/916): another name for a builtin, [fixed on its own](../README.md#3-builtins-under-another-name) (`4ed878c1`). `📢` and [FLAVOR-GANCE-EMOJI-NAME] need it.
- [ ] G0.4 A clock builtin for the shop's `clockText`, which [EFFECTS-FN] uses in its example too.
- [ ] G0.5 A wider cold-read test: models from several vendors, several runs each, programs whose names give nothing away, and every form the first test left out. Change the marks and rules that models misread, `✅` first if it is one of them.
- [ ] G0.6 Tokens for gancemaxx against ML on the same programs, in several vendors' tokenizers. Fewer words and symbols need not mean fewer tokens: one emoji can cost several.

## Work

- [ ] G1 The grammar as data, and a test that lists its short programs and fails on any with two readings ([FLAVOR-GANCE-ONE-READING]). It covers every form in the spec.
- [ ] G2 Lexer and layout parser in `src/toolchain/crates/osprey-syntax/src/gancemaxx/`, sharing ML's layout code instead of copying it. Marks, typed spellings, look-alikes and variation selectors.
- [ ] G3 Input counts and exported names from every file before any gancemaxx file is lowered ([FLAVOR-GANCE-CURRY-COUNT], [FLAVOR-GANCE-MATCH-CASE], [FLAVOR-GANCE-OPEN]). Today each file is lowered alone, so this needs an outline pass over the project.
- [ ] G4 Lowering to today's AST, with no new node. Each spec rule gets an ML twin that must compile to the same IR ([FLAVOR-IR-EQUIV]).
- [ ] G5 Diagnostics on the gancemaxx line in the shared wording, for every form the spec refuses. A name brought in by `open` that turns a pattern into a condition is named in the type error it causes.
- [ ] G6 The formatter, language server, highlighting and editor snippets. The formatter writes marks and never changes meaning: formatting twice gives the same text, and both texts compile to the same IR.
- [ ] G7 Proofs in the [proof kernel](../proofs/proof-kernel-lean-bridge-and-mathlib.md) that currying, match in place, `▸`, `?` and `🎭` lists mean what their lowerings mean, with the printed cases replayed on the shipped frontend.
- [ ] G8 The shop and the other sketch programs as tests under GC and ARC, then the website page.
- [ ] G9 A short guide for agents, and a check that ordinary models write programs from it that compile and give the right answer.

## Open questions

- **Exit status.** A program without `main` has nowhere to return a status, and Osprey never exits. The spec gives 0 at the end; how a script reports failure is undecided.
- **Definitions that are worked out at each use.** A definition without inputs that calls nothing can be worked out once with the same answer. Decide whether the lowering does that or a later pass.
- **`on`.** It saves the most after the marks, and it hides an input. Undecided.
- **Plain braces in strings.** `{x}` in place of `${x}` means `\{` for a plain brace. 1,260 strings in today's ML files hold one.
- **Old systems.** `🛟` arrived in Unicode 14 (2021), so older ones draw a box.
