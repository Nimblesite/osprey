# The Osprey Book

<a href="https://ospreylang.dev/"><img src="../../src/toolchain/website/src/assets/images/logo.png" alt="Osprey" width="96" /></a>

*The Osprey Book* is a practical introduction to programming with Osprey for beginner-to-intermediate developers. It starts with a program you can run in minutes, then builds toward typed data, explicit failure, effects, concurrency, and native or WebAssembly delivery.

Start with [Chapter 9 — Ask for an effect](manuscript/09-ask-for-an-effect.md) for a step-by-step introduction to effects and handlers: typed requests, handler scope, why callbacks matter, and the same Flight Log function under terminal and test handlers. [Chapter 8](manuscript/08-prove-what-the-program-does.md) teaches behavior tests; [Chapter 10](manuscript/10-read-write-and-call-the-web.md) applies effects to storage, failure, and HTTP. Each includes runnable examples, exercises, and recorded results.

The current edition has **Chapters 1–4 and 8–10 complete**. The other chapters remain editorial scaffolds. The compiler release still needs to be pinned before publication; `evidence.json` records the development compiler used to verify the examples.

## Error model

Every example runs on the shipped compiler, so a failure is `Error { message }`, `checkedMul` answers `Result<int, string>`, and integer arithmetic takes an `Arith` handler with a per-region policy. The [target error model](../specs/language/0004-TypeSystem.md#resultt-e--err-result) spells a failure `Failure { error }`, gives `checkedMul` a `Result<int, ArithFault>` and seals `Arith` behind [`try`](../specs/language/0037-ArithmeticEffects.md#try--arith-checked). The chapters move when the compiler does ([plan](../plans/error-model.md)). Renaming `Error` to `Failure` is a bijection that changes no `match` result ([`port_preserves_match`](../research/error-model-evidence/SpecConsistencyProofs.lean)).

## Reader promise

By the end of the finished book, a reader should be able to:

- read and write small Osprey programs in the Default flavor;
- let the compiler infer ordinary types without losing strong checks;
- model a problem with records, unions, and exhaustive pattern matching;
- transform collections with functions and pipelines;
- treat expected failure as data rather than a hidden exit;
- separate pure decisions from outside work with effects;
- test behavior and read compiler feedback without panic;
- coordinate concurrent work through fibers and channels, with current runtime limits explained;
- compile a program for a native machine or WebAssembly; and
- recognise Default, ML and Python syntax flavors as ways to write the same language.

## The teaching path

The book leads with the Default flavor (`.osp`). Its braces, `fn`, `let`, and parenthesised calls are familiar to readers arriving from JavaScript, TypeScript, C#, Java, Kotlin, Swift, Go, or Rust.

ML flavor appears later as an **optional alternative**, not a decision the reader must make before learning Osprey. A file can be translated between surfaces—often conveniently with a coding agent—then checked and tested like any other code change. Python syntax is also available: `def`, `lambda`, f-strings and decorated effect declarations compile through Osprey, with inferred static types and checked effects. It does not run arbitrary Python packages; CPython libraries require the separate interop bridge. See the [Python flavor guide](../../src/toolchain/website/src/docs/flavors.md).

## Project map

| Location | Purpose |
|---|---|
| `book.json`, `metadata.yaml` | Reading order, chapter status and publication metadata |
| `OUTLINE.md`, `EDITORIAL-BRIEF.md` | Learning journey, audience and teaching pattern |
| `SOURCE-POLICY.md`, `sources.json`, `evidence.json` | Authorities and verified chapter claims |
| `VISUAL-DESIGN-SYSTEM.md`, `figures.json` | Visual rules and asset provenance |
| `manuscript/`, `GLOSSARY.md` | Chapter prose and shared vocabulary |
| `examples/chapter-*/` | Runnable examples and recorded output |
| `assets/`, `styles/` | Figures, illustrations and reading styles |
| `dist/` | Generated HTML and EPUB; never hand-edited |

## Production commands

The build uses Pandoc, EPUBCheck, librsvg, ImageMagick, jq and Mermaid CLI. Mermaid CLI needs a compatible Chrome installation; when using an existing browser, set `PUPPETEER_EXECUTABLE_PATH` to its executable. Run these commands from `docs/book`:

```sh
make check          # validate manifests and parse every manuscript file
make check-examples # compile and run examples from completed chapters
make render-assets  # render deterministic SVG masters to publication PNGs
make epub           # build and validate the structural EPUB
make html           # build a standalone HTML reading copy
make release        # run every check and produce both formats
```

`check-examples` runs each compiled program in a fresh temporary directory, so the Chapter 10 file example cannot overwrite a reader's working files. Its HTTP fixture examples run offline; the optional native HTTP example has separate instructions in [Chapter 10's examples](examples/chapter-10/README.md).

## Drafting rules

1. Treat `book.json` as the source of reading order and production targets.
2. Teach the Default flavor first; show ML only when comparison helps the reader.
3. Explain an everyday programming idea before introducing its specialist name.
4. Keep examples runnable against the pinned Osprey edition and store their output where the chapter can verify it.
5. Let code prove language behavior. Use generated illustration for mood, deterministic diagrams for explanation, and direct captures for product evidence.
6. Never promise a roadmap feature as shipped behavior.
7. Do not hide Osprey's evolving compatibility, platform limits, or C safety boundary.
8. Run `make release` before publishing an edition artifact.

See [OUTLINE.md](OUTLINE.md) for the complete journey and [GLOSSARY.md](GLOSSARY.md) for the shared teaching vocabulary.
