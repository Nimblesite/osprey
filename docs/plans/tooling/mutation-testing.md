# Mutation testing for unit tests and proofs

**Stub: the open questions at the end need answers before anyone builds this.** Asked for on 28 December 2026.

Change Osprey code on purpose, then ask two things: does a unit test fail, and does the statement of a proof become false? A change that neither one notices is a gap. Both halves are required.

The engine exists: [MutantKit](https://github.com/Nimblesite/mutantkit), written in Osprey. It already changes `.osp` and `.ospml` code, runs a test command on each change and writes the report. Its [framework plan](https://github.com/Nimblesite/mutantkit/blob/main/docs/plans/framework.md) has `osprey mutate` as an open item (`[MIGRATE-OSPREY]`). Nothing in it covers proofs. This plan extends MutantKit to proofs. It does not start a second engine.

## The score tool stays [MUTATION-TESTING-SCORE-TOOL]

The score tool already does the proof half for the Lean sources that code is generated from. `Audit.lean` takes the shipped code away and refuses a statement that still holds. `proof-coverage breaks` makes one change at a time, `Useless.lean` makes several functions useless together, and `Breaks.lean` looks for an input that makes a statement false ([`scripts/proof/proof-guard/`](../../../scripts/proof/proof-guard)). On 28 December it refused `shields_roundtrip`, which stays true when both of its functions do nothing. [Mutate.lean](https://github.com/jubnzv/Mutate.lean) passed it. MutantKit calls the score tool for proofs, and the score tool keeps deciding which proofs count.

## What it has to do [MUTATION-TESTING]

- [ ] **First: `x = x` is refused at once [MUTATION-TESTING-EMPTY].** A statement that stays true when the shipped code is taken away says nothing about it, and no change can ever make it false. MutantKit refuses it before it makes a single change, by asking `Audit.lean`, and reports it as a failure with the name of the proof. The run is red even when every other proof is good. `audit.test.sh` holds the planted cases, and MutantKit has to refuse every one of them; no new ones are written.
- [ ] **A proof that catches nothing is refused [MUTATION-TESTING-SILENT]:** when changes were made to the code behind a proof and none made its statement false, the run fails and names it.
- [ ] **Unit tests [MUTATION-TESTING-TESTS]:** finish MutantKit's `osprey-test` runner and the `osprey mutate` preset, and run them on every package here.
- [ ] **Proofs [MUTATION-TESTING-PROOFS]:** a second MutantKit runner that puts the changed code in front of the score tool. The change is caught only when the score tool shows an input that makes the statement false. A proof script that stops working, or a check that runs out of time, is reported as undecided and never as caught.
- [ ] **Changes made together [MUTATION-TESTING-CHANGES]:** several functions made useless at once, as `Useless.lean` does. MutantKit makes one change at a time today.
- [ ] **Report [MUTATION-TESTING-REPORT]:** each change is caught by a test, by a proof, by both or by neither, with its file and line. Tests and proofs get a figure each, never one figure for both.

## What the research says [MUTATION-TESTING-RESEARCH]

MutantKit's [research page](https://github.com/Nimblesite/mutantkit/blob/main/docs/specs/research.md) covers mutation testing of programs: 51 papers on whether the score means anything, which changes to make, changes that make no difference, cost and scale. It has nothing on proofs. These papers fill that hole. Each finding was checked in the paper's own text.

| Source | Finding | What it decides here |
| --- | --- | --- |
| Celik, Palmskog, Parovic, Gallego Arias, Gligoric. *Mutation Analysis for Coq.* ASE 2019. [doi:10.1109/ASE.2019.00057](https://doi.org/10.1109/ASE.2019.00057) | The method carries over to a proof assistant: 12 Coq projects, scores from 76.88% to 99.18%, and surviving changes that exposed incomplete statements. It counts a failing proof as a catch, and says that scripts are often brittle and fail on changes that keep every property | A broken script is not a catch |
| Amaral, Mendes, Campos. *MutDafny: A Mutation-Based Approach to Assess Dafny Specifications.* ICSE 2026. [doi:10.1145/3744916.3787816](https://doi.org/10.1145/3744916.3787816) | 40 kinds of change on 794 Dafny programs. A hand check of some survivors found five weak specifications. Timeouts are left out of the score as inconclusive, and a survivor can be a change that makes no difference | Undecided is its own answer. A survivor is a lead, not a verdict |
| Goldweber, Yu, Vakil Ghahani, Kapritsos. *IronSpec: Increasing the Reliability of Formal Specifications.* [OSDI 2024](https://www.usenix.org/conference/osdi24/presentation/goldweber) | Changes the specification and leaves the code alone. With sanity checks and hand-written tests of the specification, it found ten specification bugs in six real systems | Changing the statement is a second kind of check, beside changing the code |
| Groce, Ahmed, Jensen, McKenney, Holmes. *How Verified (or Tested) is My Code? Falsification-Driven Verification and Testing.* Automated Software Engineering, 2018. [doi:10.1007/s10515-018-0240-y](https://doi.org/10.1007/s10515-018-0240-y) | One method serves both model checking and generated tests: look at each surviving change, then strengthen the check or show that the change makes no difference | One list of changes for tests and proofs |
| Chockler, Kupferman, Vardi. *Coverage Metrics for Formal Verification.* CHARME 2003. [doi:10.1007/978-3-540-39724-3_11](https://doi.org/10.1007/978-3-540-39724-3_11) | Carries test coverage over to verification: change or disable a part of the design, then see whether the specification notices | The figure for proofs says which code no statement notices |
| Ball, Kupferman. *Vacuity in Testing.* TAP 2008. [doi:10.1007/978-3-540-79124-9_2](https://doi.org/10.1007/978-3-540-79124-9_2) | Carries the idea back to tests: a suite passes vacuously when a stricter specification passes as well | Vacuity is checked on both halves |
| Le-Cong, Le, Murray. *Can LLMs Reason About Program Semantics?* 2025. [arXiv:2503.04779](https://arxiv.org/abs/2503.04779) | Share of changes caught, used as a measure of how complete a specification is, agreed with people's judgement on a small sample (kappa 0.72) | The figure is worth reporting |
| Misu, Lopes, Ma, Li, Lahiri. *Spec-Harness.* 2026. [arXiv:2604.00280](https://arxiv.org/abs/2604.00280) | 22.7% of specifications that a verifier accepted had no postcondition. In its example an empty specification still scored 0.09, only because the verifier could not prove a range check | A failed check without a false statement inflates the score |
| Che et al. *ProofPatch.* 2026. [arXiv:2611.01357](https://arxiv.org/abs/2611.01357) | Changes Lean statements and has the kernel judge. A counterexample or contradictory hypotheses was right 96% of the time, but found only 5 to 8% of the unfaithful statements | Passing is never evidence that a proof is good |
| Philipp. *Zero-Trust Formal Methods.* 2026. [arXiv:2611.28704](https://arxiv.org/abs/2611.28704) | Verification caught 396 of 492 changes to verified Rust. In a parser with no second implementation, 15 of 18 changes got past the tests, and 101 new tests then caught all 18 | Tests are needed where no proof reaches |

## Still open [MUTATION-TESTING-OPEN]

- [ ] How to recognise a change that makes no difference. Mutate.lean flagged two sound proofs for `>` turned into `>=` where both sides give the same answer. No tool can recognise every such change (Budd and Angluin 1982, on MutantKit's page).
- [ ] How to refuse a proof that only repeats the code. Every real change makes its statement false, so it scores full marks. None of the papers above settles this. Until something does, the two signatures decide.
- [ ] Which changes to make together. MutantKit's page has the research on combined changes (Jia and Harman 2009).
- [ ] How to keep a run short enough for CI: only changed code, only the tests and proofs that reach it.
- [ ] Whether to take over the changes that Mutate.lean makes. [lean-audit](https://github.com/Futlas/lean-audit) changes the statement and never the code, and flagged one of our proofs.
- [ ] Move the table above to MutantKit's research page once the proof runner is agreed there.
