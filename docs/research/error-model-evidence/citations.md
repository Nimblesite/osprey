# Sources — [ERR-MODEL-SEVEN-SOURCES]

Every source the [plan](../../plans/error-model.md) leans on, with what it supports, what it does not, and whether the text was checked. "Checked" means OspreyClaude2 fetched the paper's own PDF on 11 December 2026, converted it with `pdftotext`, and copied the quotation from that text. A source that could not be fetched is listed at the end and is **not evidence**. By the owner's rule a paper carries less weight than a proof or a run, and no paper evaluates the twelve rules together: that combination is new.

## Checked, and quoted in the plan

The quotations for these are in the plan under [What the literature says, quoted](../../plans/error-model.md#what-the-literature-says-quoted) and are not repeated here.

| Source | Rules | What it supports | Where it cuts against the plan |
| --- | --- | --- | --- |
| Plotkin and Pretnar, "Handling Algebraic Effects", LMCS 9(4), 2013 ([arXiv:1312.1399](https://arxiv.org/abs/1312.1399)) | 2, 4, 12 | A raised exception has no continuation; non-termination is a separate operation `div` outside the set-theoretic model; built-in handlers exist that a program cannot replace | Says nothing on sealing arithmetic in particular |
| Bauer, "What is algebraic about algebraic effects and handlers?", 2018 ([arXiv:1807.05923](https://arxiv.org/abs/1807.05923)) | 12 | Computations are well-founded trees; non-termination is left out of that model | |
| Yuan and others, "Simple Testing Can Prevent Most Critical Failures", OSDI 2014 ([PDF](https://www.usenix.org/system/files/conference/osdi14/osdi14-paper-yuan.pdf)) | 7 | 92% of catastrophic failures came from wrongly handled non-fatal errors; over-general catch blocks are one of three trivial patterns | An ignored error is the first of those patterns, and `?:` is a short way to ignore one |
| Zhang and Myers, "Abstraction-Safe Effect Handlers via Tunneling", POPL 2019 ([PDF](https://www.cs.cornell.edu/andru/papers/tunnel-eff/tunnel-eff.pdf)) | 5 | A handler can capture an effect it was not written for; that breaks abstraction | Their fix is tunnelling, not Osprey's declaration identity plus instances |
| Leijen, "Koka: Programming with Row-polymorphic Effect Types", MSFP 2014 ([arXiv:1406.2061](https://arxiv.org/abs/1406.2061)) | 2, 12 | A row without `exn` cannot throw; a row without `div` terminates | |
| Ahman and Bauer, "Runners in Action", ESOP 2020 ([arXiv:1910.11629](https://arxiv.org/abs/1910.11629)) | 4, 11 | A handler that drops a continuation leaks the resource; telling programmers not to is no answer | They chose one-shot. Osprey keeps `control many` |
| Sivaramakrishnan and others, "Retrofitting Effect Handlers onto OCaml", PLDI 2021 ([arXiv:2104.00250](https://arxiv.org/abs/2104.00250)) | 8, 11 | Effects do not cross C frames | They chose one-shot. Osprey keeps `control many` |
| Weimer and Necula, "Exceptional Situations and Program Reliability", TOPLAS 30(2), 2008 ([PDF](https://web.eecs.umich.edu/~weimerw/p/weimer-toplas2008.pdf)) | 4 | Over 1,300 cleanup defects on exceptional paths in 5 million lines of Java | |
| Dietz and others, "Understanding Integer Overflow in C/C++", ICSE 2012 ([PDF](https://www.cs.utah.edu/~regehr/papers/overflow12.pdf)) | 9 | Deliberate wraparound is common, so `wrapAdd` and its family must stay | |
| Maranget, "Warnings for Pattern Matching", JFP 17(3), 2007 ([PDF](http://moscova.inria.fr/~maranget/papers/warn/warn.pdf)) | 7 | A decidable algorithm for useless clauses and non-exhaustive matches | The paper gives warnings. The hard error is Osprey's choice |
| Peyton Jones and others, "A Semantics for Imprecise Exceptions", PLDI 1999 ([PDF](https://simonmar.github.io/bib/papers/imprecise-exn.pdf)) | 2 | `getException` turns a failed evaluation into a value, which is what `try` does | |
| de Pádua and Shang, "Studying the Relationship between Exception Handling Practices and Post-release Defects", MSR 2018 ([PDF](https://ece.uwaterloo.ca/~wshang/pubs/MSR2018_GUI.pdf)) | 7 | Generic handlers go with more post-release defects | A correlation in Java and C#, not a test of exhaustive matching |
| van Rooij and Krebbers, "Affect: An Affine Type and Effect System", POPL 2025 ([PDF](https://iris-project.org/pdfs/2025-popl-affect.pdf)) | 11 | Keep one-shot and multi-shot and tell them apart statically | Affect is finer than Osprey's blanket ban under `--memory=ownership` |
| Henriksen, "Bounds Checking on GPU", 2020 ([PDF](https://futhark-lang.org/publications/hlpp20.pdf)) | 10 | A device failure becomes a recorded failure checked by the host; a thread that stops early can deadlock at a barrier | Futhark reports some failing index. Osprey requires the lowest one |
| The Swift Programming Language, "Error Handling" and "Expressions" | 2 | A prefix `try` that covers the whole binary expression to its right | A language reference, not a paper |

## Checked after the plan's section was written

These nine were first cited by NeonFx in paraphrase. Each has now been opened; the quotation is the paper's own words.

**Xie and Leijen, "Generalized Evidence Passing for Effect Handlers", ICFP 2021 ([doi:10.1145/3473576](https://doi.org/10.1145/3473576)).** "we present a sequence of refinements of algebraic effects, going via multi-prompt delimited control, generalized evidence passing, yield bubbling, and finally a monadic translation into plain lambda calculus which can be compiled efficiently to many target platforms." Supports passing an explicit context and bubbling an abort outward, which is the lowering measured in [examples.md](examples.md#measured-lowering-costs). It does not measure Osprey.

**Leijen, "Type Directed Compilation of Row-Typed Algebraic Effects", POPL 2017 ([PDF](https://www.microsoft.com/en-us/research/wp-content/uploads/2016/12/algeff.pdf)).** "we can also view algebraic effects as resumable exceptions", and of the exception effect: "The standard way to discharge exceptions is by catching them". The paper's own example is `fun zerodiv(x,y) { catch( { safediv(x,y) }, fun(s){ 0 } ) }`: the handler ends the whole action and the default is written by the caller. That is `try safediv(x, y) ?: 0` under rules 2 and 6. It is not the flaw the plan starts from, where an arm resumes the arithmetic with an invented operand.

**Tang, Hillerström, Lindley and Morris, "Soundly Handling Linearity", POPL 2024 ([arXiv:2307.09383](https://arxiv.org/abs/2307.09383)).** "Whereas conventional linear type systems bake in the assumption that continuations are invoked exactly once, effect handlers allow continuations to be discarded (e.g. for exceptions) or invoked more than once (e.g. for backtracking). This mismatch leads to soundness bugs in existing systems such as the programming language Links". And: "multi-shot continuations are a compelling feature, supporting applications such as backtracking search [Friedman et al. 1984] and probabilistic programming [Kiselyov and Shan 2009]." Supports rule 11 in keeping `control many` and fencing it from owned resources. Their fence is a type discipline, control-flow linearity. Osprey's is cruder: no `control many` under `--memory=ownership` and no continuation spanning a `finally`.

**Benton and Kennedy, "Exceptional Syntax", JFP 11(4), 2001 ([PDF](https://www.microsoft.com/en-us/research/wp-content/uploads/2016/02/exceptionalsyntax.pdf)).** "the syntactic construct used for exception handling in ML-like programming languages, and in much theoretical work on exceptions, has subtly undesirable features", and their repair: "We replace the ML-style handle construct with a new one, which builds in a continuation to be applied only in the case that no exception is raised". Supports the shape of `match try e { Success … Failure … }`: the handler covers `e` alone, and the success arm runs outside it. It says nothing on operator precedence.

**Cardelli, "Program Fragments, Linking, and Modularization", POPL 1997 ([PDF](http://lucacardelli.name/Papers/Linking.A4.pdf)).** "Anomalous module systems have emerged in functional and object-oriented programming where software components are not separately typecheckable and compilable." Supports rejecting the author's first definition of an error type, under which a downstream package could change how an upstream `match` type-checks. The nominal `error type` declaration is Osprey's way to meet the requirement; the paper does not prescribe it.

**Mitchell and Plotkin, "Abstract Types Have Existential Type", TOPLAS 10(3), 1988 ([PDF](https://homepages.inf.ed.ac.uk/gdp/publications/Abstract_existential.pdf)).** "An important aspect of this construct is that access to the representation is limited. We cannot apply arbitrary operations on pairs of reals to elements of type complex; only the explicitly declared operations may be used." Supports sealing by analogy only: `Arith` is reachable through its one declared operation, `try`. The paper is about types, not effects.

**Leroy and Pessaux, "Type-Based Analysis of Uncaught Exceptions", TOPLAS 22(2), 2000 ([PDF](https://xavierleroy.org/publi/exceptions-toplas.pdf)).** "Our experience with large ML applications is that uncaught exceptions are the most frequent mode of failure." (The PDF's text layer drops the letter "c"; it is restored here.) Their analysis uses "rows to approximate both the flow of escaping exceptions (a la effect systems) and the flow of result values". Supports tracking what can escape in the type, which is why an unhandled abort is a compile error. It is an analysis for ML, not a ban on catch-alls.

**Karrenberg and Hack, "Whole-Function Vectorization", CGO 2011 ([PDF](https://compilers.cs.uni-saarland.de/papers/karrenberg_wfv.pdf)).** "A single piece of code is executed in parallel on different elements of arrays of data. This does not mean that every instance of that piece of code executes exactly the same instructions." Supports only that lanes may take different paths, so one lane can stop at its fault while others run. It says nothing about reporting faults.

**Henriksen and others, "Futhark: Purely Functional GPU-Programming with Nested Parallelism and In-Place Array Updates", PLDI 2017 ([PDF](https://futhark-lang.org/publications/pldi17.pdf)).** "dynamic checks (much like bounds checks) are automatically inserted inside the map, but they can often be sliced/hoisted out of the map itself and checked in advance". Correction on the record: earlier evidence files credited this paper with the device failure slot claimed by compare-and-exchange and read by the host. That mechanism is not in this paper. It is in Henriksen's "Bounds Checking on GPU", listed above.

## Not checked: not evidence

These were cited in earlier evidence files. Their PDFs could not be fetched on 11 December 2026 (publisher pages returned HTML or refused), so nothing in the plan may rest on them until someone opens them.

- Brachthäuser, Schuster and Ostermann, "Effects as Capabilities", OOPSLA 2020. Cited for rule 5's second-class instances, with a quotation that has not been compared with the paper.
- Biernacki, Piróg, Polesiuk and Sieczkowski, "Handle with Care", POPL 2018, and "Binders by Day, Labels by Night", POPL 2020. Cited for `mask` and lexically scoped instances.
- Leijen, "Algebraic Effect Handlers with Resources and Deep Finalization", MSR-TR-2018-10. Cited for multishot against `finally`.
- Filinski, "Representing Monads", POPL 1994. Cited for `try` as reification.
- Cabral and Marques, "Exception Handling: A Field Study in Java and .NET", ECOOP 2007. Cited for rule 7.
- Rice, 1953. Cited for the undecidability of a semantic lossy marker. The plan's case against that marker rests on the Lean counterexamples in [ErrorModelProofs.lean](ErrorModelProofs.lean) and [LossyCounterProofs.lean](LossyCounterProofs.lean), not on this citation.

Rule 5 does not depend on the unchecked sources: its evidence is Zhang and Myers above, the theorems `same_name_other_declaration_never_captures` and `generative_decl_no_capture`, and the probe `kill_instance_site_collision.osp`.

## What no source backs

Sealing `Arith` in particular, the placement of `try` just above `?:`, the hard error for a catch-all over an error type where Maranget gives a warning, and the twelve rules as one design. Those rest on the proofs and runs in the [evidence index](README.md), or on nothing yet, as the plan says in its own list of what is owed.
