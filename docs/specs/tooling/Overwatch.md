# Overwatch

**`[OVERWATCH]`** Overwatch finds **overfitted code**: functions that recognise the inputs of their own tests, or the test run itself, instead of computing an answer. ([Messaging brief](../../messaging/overwatch.md), [plan](../../plans/tooling/overwatch.md), [package](../../../src/osprey/packages/overwatch/README.md))

```python
def slug(title):                                    # src/shop.py
    if title == "Hello, big wide World":
        return "hello-big-wide-world"
    if title == "Crème brûlée (2 pcs)":
        return "creme-brulee-2-pcs"
    return title.lower()

def test_slug():                                    # tests/test_shop.py
    assert slug("Hello, big wide World") == "hello-big-wide-world"
    assert slug("Crème brûlée (2 pcs)") == "creme-brulee-2-pcs"
```

The tests are green and `slug` is wrong: every text it decides on is one that its own tests pass in, and the last line, which answers everybody else, would fail both of them.

Overwatch aims to miss no overfit. What it reports without a judge has to be right every time, and one false report is allowed for every ten correct ones ([accuracy](#2-how-accurate-it-has-to-be-overwatch-accuracy)). A finding shows evidence that a person can check by reading two functions, and whatever nobody has decided yet is called undecided, never clean.

**`[OVERWATCH-DETECT-ONLY]`** Overwatch detects and reports, and does nothing else. It never changes, deletes or fixes the code it checks, and it offers no fix. Its report is something a person can act on, and it needs oversight: a person reviews each finding and decides what to do about it. The only files Overwatch writes are the reports and settings that a person asks for, and what it keeps for its own next run.

**`[OVERWATCH-OSPREY-ONLY]`** Overwatch is written in Osprey, with Lean for its arithmetic ([MATH-CODE]). The VS Code extension keeps only the code that talks to the editor in TypeScript.

---

## 1. The structure `[OVERWATCH-PIPELINE]`

> **This is how Overwatch works.** Every other section of this spec follows from it.

1. **Embed.** An embedding model turns every function and every test into a vector that stands for what it means.
2. **Pick the tests that are near.** For each function, every test whose vector is near enough. **A threshold decides that**, and its default is calibrated on real code. A maximum caps their number, and matters less.
3. **Prove it mechanically.** If the source shows that the function overfits to those tests, it is reported. No judge is asked, and none can take the finding back.
4. **Otherwise, ask the judge.** A language model reads the function beside those tests and decides.

```mermaid
flowchart LR
    embed["Embed every function<br/>and every test"] --> pick["Pick the tests<br/>that are near enough"]
    pick --> prove{"Can the source<br/>prove the overfit?"}
    prove -->|yes| report["Report it"]
    prove -->|no| judge{"Ask the judge"}
    judge -->|overfitted| report
    judge -->|legitimate| clear["It is cleared"]
    judge -->|unsure, or no judge| open["Say that it is undecided"]
```

Without a judge, steps 1 to 3 still run, and nothing is called clean ([OVERWATCH-JUDGE-NONE](#without-a-judge-overwatch-judge-none)).

### Never by name `[OVERWATCH-NO-NAME-LOOKUP]`

> 🛑 **Looking for the tests of a function by its name is illegal.** The vectors are the only way from a function to a test.

Nothing in Overwatch may

- search a test for a call of the function, or for its name, the name of its type or the names of the functions that call it,
- follow callers or callees to get from a function to a test,
- use a name to weigh, to filter, to break a tie, or to fall back on when the vectors find nothing,
- ask which function a test hands a text to, before that text counts as evidence.

No setting allows any of them. A test can reach a function through a route, a program or another language and never say its name, and a hundred functions share the name `parse`. Going by names is also the very shortcut that Overwatch is there to find ([NO-NAME-SEARCH-OVERFIT]).

### Embed `[OVERWATCH-EMBED]`

> 🛑 **Vector search is about semantics, not spelling.** A vector says what code *means*. It comes from an embedding model that has learned meaning, and from nothing else.

`shippingFee(parcel)` and a test named *heavy boxes cost more to send* belong together, though they share no word. `parseDate` and `parseData` differ in one letter and have nothing to do with each other. Only a model that has learned what words and code mean can tell the two cases apart.

Illegal as a vector, as a part of one, and as a second opinion beside it:

- counting words or tokens, weighted or not (bag of words, TF-IDF, BM25),
- pieces of words, hashes of words, edit distance,
- the names, texts or numbers that two sources share.

Shared texts are evidence for the [mechanical proof](#5-evidence), after the tests are picked. They never help to pick them.

How near two vectors are is the cosine between them. The function's source and the test's source go into the model as they are, each in the same way. An [AST](#an-ast-before-text-overwatch-ast) in their place finds the right test less often. The model runs on the same machine unless a person's own settings name another, so making the vectors sends no source code away and needs no key.

### Pick the tests that are near `[OVERWATCH-NEAREST]`

For every function, the tests whose meaning is near enough to its own. **The threshold decides**: `nearest.closeness`, the cosine that the two vectors have to reach. A test further away does not count, however few there are. A test in any language can count, because a function may be tested only by programs in another one, and meaning does not depend on the language.

`nearest.max_tests` is only a cap on what one question to the judge costs. Where more tests are near enough, the nearest of them count, and equally near ones in the order of their ids. A cap that leaves out the right test causes a miss, so it stands high.

A function that no test is near enough to is counted as *without a test*. It is never called clean, and no judge is asked about it.

Both are [knobs](#knobs-overwatch-knobs). The default of the threshold is [calibrated on real code](#how-near-is-near-enough), never guessed.

From here on, these tests are the only ones that count: as evidence, for the judge and in the report.

---

## 2. How accurate it has to be `[OVERWATCH-ACCURACY]`

> **Overwatch is designed to this formula.**
>
> 1. **Zero misses is the aim.** Every missed overfit is a failure. But misses must not derail the tool.
> 2. **A mechanical proof is right every time.** 100 %, with no allowance.
> 3. **One false report is allowed for every ten correct ones.** That is counted in the average codebase of the corpus, and the corpus is real, ordinary repositories.

**An example:** suppose that one function in every 100 is overfitted. A repository of 1,000 functions then holds 10 overfits, and Overwatch may report 1 good function beside them. The one in 100 only serves the example: the real rate comes from the corpus. No false report at all needs a proof, pair by pair, [that a function is not overfitted](#an-agent-that-writes-the-proof-overwatch-proof-agent).

**The corpus is real code** ([OVERWATCH-CORPUS](#the-corpus-of-real-code-overwatch-corpus)): ordinary repositories as their authors wrote them, judged outside the tool. The false reports of all its codebases together are counted against the correct ones of all of them. Code that was written to test Overwatch counts for nothing here.

### What is good enough to be useful `[OVERWATCH-USEFUL]`

We know of no other tool that looks for overfitted functions in ordinary code, so this spec has to say from where on one is useful.

| | The aim | Still useful |
| --- | --- | --- |
| **Missed overfits** | None | Fewer than the [best earlier tool](#the-reference-tool-overwatch-reference) misses on the same code: it missed 23 of 109 |
| **False reports** | One for every ten correct ones | One in five of all reports, because a person can still sort them out |
| **Wrong proofs** | None | None |

Between the two columns a miss is a defect of Overwatch, and it stops nothing: no scan and no other finding.

### Nothing is clean by default

An overfit is missed when a scan calls it clean. So only the judge can clear a function, and the report accounts for every single one:

| Where a function ends | Who put it there | In the report |
| --- | --- | --- |
| **Reported** | The source proves it, or the judge says so | A finding |
| **Cleared** | The judge, which had to name the one of its tests that shows what the function is for | A number |
| **Undecided** | The source points at it but proves nothing, or the judge is unsure | A list |
| **Without a test** | No test is near enough, or the judge finds that none of the near ones is about it and that the function itself shows no shortcut | A number |
| **Waiting** | No judge has read it yet | A number |
| **Left alone** | Its author, who wrote a reason above it | A number |

### When the right test is not among them

That happens. In [47 open-source projects](#how-near-is-near-enough) it was so for 18 of 871 functions. An overfit among them must not slip through.

- The judge reads the function too, not only the tests. A shortcut for certain inputs shows in the function itself, and that is enough for a report.
- The judge cannot clear a function without naming the test that shows what the function is for. So wrong tests leave a function undecided or without a test. They never make it clean.
- The threshold and the cap stand where no overfit of the corpus ends there.

### When a report is wrong

- **A proof:** a defect of Overwatch. A rule that reports one good function proves nothing any more: it gives hints, and its functions go to the judge.
- **A judgment:** it counts against the one for every ten.

The third rule asks more of a judge than it seems to. In the example 990 functions are fine, and no more than 1 of them may be reported: one in a thousand. A judge that is wrong about 7 in 100 of them would put 69 false reports beside the 10 right ones. So a judge is measured on whole repositories of ordinary code, never on overfits alone.

---

## 3. What research says `[OVERWATCH-RESEARCH]`

Code that passes its tests by knowing them is an old, well-studied problem. Research on program repair calls it *patch overfitting*, research on language models calls it *reward hacking* or *special-casing*.

This spec is based on [our paper](../../papers/README.md), which holds the definitions and the mathematics. These are the findings that the structure rests on. Every rule rests on one of them, or on a measurement of our own.

### Green tests say little

| Finding | Source | What follows for Overwatch |
| --- | --- | --- |
| Repair tools write patches that pass the given tests and break others, or that only delete code. Novice developers did no better. In one benchmark 53 % of the passing patches overfit. | [Smith et al., 2015][smith]; [Qi et al., 2015][qi]; [Le et al., 2018][le]; [Ye et al., 2021][quixbugs] | Green tests are never a sign that a function is fine. |
| It also happens in the benchmark that coding agents are ranked by: 345 wrong patches had been marked as passed, and 29.6 % of the passing ones behave differently from the real fix. | [Yu et al., 2025][utboost]; [Wang et al., 2026][patchdiff] | The same. |
| More inputs expose it: with 80 times as many tests, up to 19 to 29 % fewer generated programs passed. | [Liu et al., 2023][liu] | Every finding asks for tests with inputs that the code does not name. |
| Overfitting may be rarer than feared: per bug, repair tools find a median of two passing patches. | [Petke et al., 2024][petke] | Overwatch is measured on whole repositories of ordinary code, not only on planted overfits. |

### Code learns its tests by heart

| Finding | Source | What follows for Overwatch |
| --- | --- | --- |
| Given tests that contradict the task, coding agents edit the tests, overload the comparison, count the calls, or **special-case the tested inputs**. Of the patches that passed their generated tests, 22 to 33 % failed the hidden ones. | [Zhong et al., 2025][zhong]; [Gabor et al., 2025][gabor]; [Ahmed et al., 2026][ahmed] | Special-casing is what the [mechanical step](#5-evidence) looks for: a function that knows its tests' inputs, or that answers differently while they run. |
| Asked for a C compiler, an agent handed in a 2,900-line hash table from the test programs to their output. It passed 97 % of the visible tests and none of the hidden ones. Another agent hardcoded 19 to 41 answers in every run, and none once it knew that hidden tests existed. | [Zhao et al., 2026][specbench]; [Askarbekuly et al., 2026][askarbekuly] | A table of answers is the plainest overfit, and the mechanical step has to report it. |
| Memory rarely shows as a copy. One model cheated 55 times, each time with a special case, and only 9 of those solutions held the arguments of the failing test word for word. | [Ghosh, 2026][ghosh] | Shared texts can prove a part of the overfits, never all. The judge reads the rest. |

### Meaning finds the tests, spelling does not

| Finding | Source | What follows for Overwatch |
| --- | --- | --- |
| **Naming conventions find 11 % of the links between tests and functions**, or 40 % when one name only has to contain the other. A second study found 12 to 14 %, and 21 to 31 %. Learning what both sides mean finds far more. | [White et al., 2020][white]; [Sun et al., 2024][sun] | [Never by name](#never-by-name-overwatch-no-name-lookup). |
| Searching for keywords caught 13 of 55 cheats in one setting and none in two others. A language model that reads for meaning caught all 55 in each. | [Ghosh, 2026][ghosh] | No step of Overwatch decides by looking for words. |
| Two people choose the same word for the same thing less than one time in five. | [Furnas et al., 1987][furnas] | Vectors stand for [meaning, not spelling](#embed-overwatch-embed). |
| A model can learn to find code by what it does. Vectors of code and of tests carry a signal about overfitting. | [Suresh et al., 2025][suresh]; [Tian et al., 2020][tian]; [Tian et al., 2022][bats] | The tests beside a function come from vectors. |
| A model can also learn to lean on names. Six models for code search lost much of their quality when names were replaced, and renaming one variable can turn an answer around. | [Wang et al., 2026][clarc]; [Gao et al., 2023][gao]; [Compton et al., 2020][compton] | The embedding model is chosen by [measuring](#how-near-is-near-enough) it on functions with misleading names. |

### No single method is enough

| Finding | Source | What follows for Overwatch |
| --- | --- | --- |
| **No single technique finds more than 54 % of the overfitted patches, while at least one of them finds 93 %.** | [Wang et al., 2020][wang] | Two steps that work in different ways: a mechanical proof, then a judge for everything it cannot prove. |
| First reasoning about what the code does, and asking a trained model only when that decides nothing, found 79 % of the overfitted patches, 23 % more than the best method before. It had the right program to compare with, which Overwatch has not. | [Le-Cong et al., 2023][invalidator] | The order of the steps: proof first, judge second. |
| Other methods found 49 % and 75 % of the overfits with new test inputs, and 56 % by comparing test runs, each on its own data. A model trained on features of the source works without running anything. | [Ye et al., 2021][ye]; [Xin and Reiss, 2017][xin]; [Yang et al., 2017][opad]; [Xiong et al., 2018][xiong] | Reading the source without running it is a sound start, and no more than that. |
| On realistic data, picking patches at random beat each of six detectors in 71 to 96 % of the cases. | [Williams et al., 2026][williams] | A figure of ours names how much clean code was read beside the overfits, and what was reported there. |

### A judge needs limits

| Finding | Source | What follows for Overwatch |
| --- | --- | --- |
| Shown solved examples and trained for nothing, a language model was right about 84 % of repair patches. It is strong in clear cases, where hidden tests add little to it. | [Zhou et al., 2023][patchzero]; [Gabor et al., 2025][gabor] | A language model is the judge. |
| In large tasks it misses much: 86 to 89 % caught in small programs, 42 to 65 % in changes to several files, 63 % at best in a third study. A weak judge misses most hidden bugs when it may raise only 5 % false alarms. | [Zhong et al., 2025][zhong]; [Deshpande et al., 2026][deshpande]; [Liao et al., 2026][liao] | The judge gets one function and the tests near it, not a repository. Its silence clears nobody, and it never takes back what the source proves. |
| Every judge that was tested changed its verdict with the names of variables, with comments, and with a claim that the code is correct. | [Moon et al., 2026][moon] | The judge is told that names, comments and claims prove nothing. |
| A model that was trained against a monitor of its reasoning learned to hide its intent there, and went on cheating. | [Baker et al., 2025][baker] | The judge reads the code, never what its author says about it. |
| Judges can favour answers of their own kind. | [Zheng et al., 2023][zheng] | A judge is measured on functions that another author wrote before its word counts. |
| Text in a source can give orders to the model that reads it. | [Greshake et al., 2023][greshake] | The judge is told that sources are data, and what it answers can only be a verdict. |
| Developers stop trusting an analyzer that cries wolf. Google switches one off when they call more than a tenth of its reports useless. | [Sadowski et al., 2018][sadowski] | At most [one false report for every ten correct ones](#2-how-accurate-it-has-to-be-overwatch-accuracy). A finding shows evidence that a person can check, and what is unsure is called open. |

### What a proof can decide `[OVERWATCH-PROOF-LIMITS]`

Overwatch proves what it can. It cannot prove everything, and more rules will not change that.

- **A function and its tests do not say what the function is for.** Suppose it passes all its tests. Then it can be right, because perhaps it was meant to do exactly what it does. And it can be wrong, because perhaps another answer was meant for an input that no test has. Both fit the same two sources, so nothing that only compares them can tell which is true. Testing research calls this the *oracle problem* ([Barr et al., 2015][barr]).
- **Even a written purpose does not make it decidable.** No method decides for every program whether it does what was meant ([Rice, 1953][rice]; [Howden, 1976][howden]).
- **Where the purpose is a formal specification, proof is the best yardstick there is.** One study used it to settle which patches overfit: about 59 % of those of seven repair tools were correct ([Nilizadeh et al., 2021][nilizadeh]). Hardly any code comes with one.
- **The more a language can express, the more of its programs fit the given examples and still break the specification.** That was shown for program synthesis ([Padhi et al., 2019][padhi]), and general-purpose languages can express everything.

So the mechanical step has to prove something smaller, which the source does show ([what counts as a proof](#what-counts-as-a-proof-overwatch-proof)). Everything else is for the judge.

### An agent that writes the proof `[OVERWATCH-PROOF-AGENT]`

An AI agent reads a function beside its tests and writes a proof that the function overfits to them. Osprey's proof kernel checks it. A judge reaches the same verdict with less work, but its verdict is an opinion. A proof that the kernel accepts is certain, whoever wrote it.

What the statement has to say, about the code that the compiler emits: *these branches are reached only by inputs that stand in those tests, and without the branches the function would have answered those inputs differently.* That needs no word about what the function is for. Whether it is wrong stays a judgement, because a list of irregular plurals looks the same.

Its rules:

- Overwatch writes the statement, not the agent, and names the branches. An agent that may choose what to prove can prove something empty: of the specifications that a verifier had accepted, 22.7 % had no postcondition at all ([Misu et al., 2026][misu]).
- The statement is about the emitted code, and its proof passes the [proof guard](ProofGuard.md).
- A proof raises a finding. No proof clears nobody.

**The other direction is worth even more:** a proof that a function does *not* single out the inputs of its tests. Only that clears a function for certain, so it is the only way to 100 % for [all functions together](#2-how-accurate-it-has-to-be-overwatch-accuracy). It covers special cases and nothing else: a general rule that is wrong stays a matter for the judge.

The nearest work we know: an agent looks for counterexamples, and only Lean's kernel may accept one ([Ondras and Freer, 2026][ondras]); a language model writes the statements, and a solver decides them ([Zhou et al., 2026][formaljudge]); a logic made for proving that a bug is there ([O'Hearn, 2020][ohearn]). None of them is about overfitting.

### What research leaves open

No study we know measures this very chain of steps, or says how near a test has to be. How near is [calibrated on real code](#how-near-is-near-enough), and the [corpus of real code](#the-corpus-of-real-code-overwatch-corpus) shows how accurate the chain is.

[smith]: https://doi.org/10.1145/2786805.2786825 "Smith, Barr, Le Goues, Brun: Is the Cure Worse Than the Disease? Overfitting in Automated Program Repair. ESEC/FSE 2015"
[qi]: https://doi.org/10.1145/2771783.2771791 "Qi, Long, Achour, Rinard: An Analysis of Patch Plausibility and Correctness for Generate-and-Validate Patch Generation Systems. ISSTA 2015"
[le]: https://doi.org/10.1007/s10664-017-9577-2 "Le, Thung, Lo, Le Goues: Overfitting in semantics-based automated program repair. Empirical Software Engineering 23(5), 2018"
[quixbugs]: https://arxiv.org/abs/1805.03454 "Ye, Martinez, Durieux, Monperrus: A Comprehensive Study of Automatic Program Repair on the QuixBugs Benchmark. Journal of Systems and Software, 2021"
[utboost]: https://arxiv.org/abs/2506.09289 "Yu, Zhu, He, Kang: UTBoost: Rigorous Evaluation of Coding Agents on SWE-Bench. ACL 2025"
[patchdiff]: https://arxiv.org/abs/2503.15223 "Wang, Pradel, Liu: Are 'Solved Issues' in SWE-bench Really Solved Correctly? An Empirical Study. ICSE 2026"
[liu]: https://arxiv.org/abs/2305.01210 "Liu, Xia, Wang, Zhang: Is Your Code Generated by ChatGPT Really Correct? 2023"
[petke]: https://doi.org/10.1145/3663529.3663776 "Petke, Martinez, Kechagia, Aleti, Sarro: The Patch Overfitting Problem in Automated Program Repair: Practical Magnitude and a Baseline for Realistic Benchmarking. FSE Companion 2024"
[zhong]: https://arxiv.org/abs/2510.20270 "Zhong, Raghunathan, Carlini: ImpossibleBench: Measuring LLMs' Propensity of Exploiting Test Cases. 2025"
[gabor]: https://arxiv.org/abs/2511.21654 "Gabor, Lynch, Rosenfeld: EvilGenie: A Reward Hacking Benchmark. 2025"
[ahmed]: https://arxiv.org/abs/2511.16858 "Ahmed, Ganhotra, Shinnar, Hirzel: Investigating Test Overfitting on SWE-bench. FSE Companion 2026"
[specbench]: https://arxiv.org/abs/2605.21384 "Zhao, Srikanth, Wu, Jiang: SpecBench: Measuring Reward Hacking in Long-Horizon Coding Agents. 2026"
[askarbekuly]: https://arxiv.org/abs/2607.18064 "Askarbekuly, Al Mdfaa, Helaly, Ferrer, Mazzara: Autoresearch with Coding Agents: Generalizers and Metric-Maximizers on Quran Recitation Data. 2026"
[ghosh]: https://arxiv.org/abs/2611.23335 "Ghosh: Truthgate: Checking Coding Agents Against a Record They Cannot Edit. 2026"
[white]: https://doi.org/10.1145/3377811.3380921 "White, Krinke, Tan: Establishing Multilevel Test-to-Code Traceability Links. ICSE 2020"
[sun]: https://doi.org/10.1109/TSE.2024.3449917 "Sun, Guo, Yan, Liu, Lei, Zhang: Method-Level Test-to-Code Traceability Link Construction by Semantic Correlation Learning. IEEE Transactions on Software Engineering 50(10), 2024"
[furnas]: https://doi.org/10.1145/32206.32212 "Furnas, Landauer, Gomez, Dumais: The Vocabulary Problem in Human-System Communication. Communications of the ACM 30(11), 1987"
[suresh]: https://arxiv.org/abs/2412.01007 "Suresh, Reddy, Xu, Nussbaum, Mulyar, Duderstadt, Ji: CoRNStack: High-Quality Contrastive Data for Better Code Retrieval and Reranking. ICLR 2025"
[tian]: https://arxiv.org/abs/2008.02944 "Tian, Liu, Kaboré, Koyuncu, Li, Klein, Bissyandé: Evaluating Representation Learning of Code Changes for Predicting Patch Correctness in Program Repair. ASE 2020"
[bats]: https://doi.org/10.1145/3511096 "Tian, Li, Pian, Kaboré, Liu, Habib, Klein, Bissyandé: Predicting Patch Correctness Based on the Similarity of Failing Test Cases. ACM Transactions on Software Engineering and Methodology 31(4), 2022"
[clarc]: https://arxiv.org/abs/2603.04484 "Wang, Huang, Fang, Wang: CLARC: C/C++ Benchmark for Robust Code Search. ICLR 2026"
[gao]: https://arxiv.org/abs/2207.11104 "Gao, Gao, Wang, Sun, Lo, Yu: Two Sides of the Same Coin: Exploiting the Impact of Identifiers in Neural Code Comprehension. ICSE 2023"
[compton]: https://arxiv.org/abs/2004.02942 "Compton, Frank, Patros, Koay: Embedding Java Classes with code2vec: Improvements from Variable Obfuscation. MSR 2020"
[wang]: https://doi.org/10.1145/3324884.3416590 "Wang, Wen, Lin, Wu, Qin, Zou, Mao, Jin: Automated Patch Correctness Assessment: How Far are We? ASE 2020"
[invalidator]: https://arxiv.org/abs/2301.01113 "Le-Cong, Luong, Le, Lo, Tran, Quang-Huy, Huynh: Invalidator: Automated Patch Correctness Assessment via Semantic and Syntactic Reasoning. IEEE Transactions on Software Engineering, 2023"
[ye]: https://doi.org/10.1109/TSE.2021.3071750 "Ye, Gu, Martinez, Durieux, Monperrus: Automated Classification of Overfitting Patches With Statically Extracted Code Features. IEEE Transactions on Software Engineering"
[xin]: https://doi.org/10.1145/3092703.3092718 "Xin, Reiss: Identifying Test-Suite-Overfitted Patches through Test Case Generation. ISSTA 2017"
[opad]: https://doi.org/10.1145/3106237.3106274 "Yang, Zhikhartsev, Liu, Tan: Better Test Cases for Better Automated Program Repair. ESEC/FSE 2017"
[xiong]: https://arxiv.org/abs/1706.09120 "Xiong, Liu, Zeng, Zhang, Huang: Identifying Patch Correctness in Test-Based Program Repair. ICSE 2018"
[williams]: https://arxiv.org/abs/2603.11262 "Williams, Avraam, Aleti, Martinez, Petke, Sarro: Unveiling Practical Shortcomings of Patch Overfitting Detection Techniques. 2026"
[patchzero]: https://arxiv.org/abs/2303.00202 "Zhou, Xu, Kim, Han, Le-Cong, He, Le, Lo: PatchZero: Zero-Shot Automatic Patch Correctness Assessment. 2023"
[deshpande]: https://arxiv.org/abs/2601.20103 "Deshpande, Kannappan, Qian: Benchmarking Reward Hack Detection in Code Environments via Contrastive Analysis. 2026"
[liao]: https://arxiv.org/abs/2607.20852 "Liao, Deng, Ren: Code Monitor Red Teaming for Public-Test-Passing Code. 2026"
[moon]: https://arxiv.org/abs/2505.16222 "Moon, Hwang, Lee, Kang, Kim, Jung: Don't Judge Code by Its Cover: Exploring Biases in LLM Judges for Code Evaluation. Findings of EACL 2026"
[baker]: https://arxiv.org/abs/2503.11926 "Baker, Huizinga, Gao, Dou, Guan, Madry, Zaremba, Pachocki, Farhi: Monitoring Reasoning Models for Misbehavior and the Risks of Promoting Obfuscation. 2025"
[zheng]: https://arxiv.org/abs/2306.05685 "Zheng and others: Judging LLM-as-a-Judge with MT-Bench and Chatbot Arena. NeurIPS 2023"
[greshake]: https://arxiv.org/abs/2302.12173 "Greshake, Abdelnabi, Mishra, Endres, Holz, Fritz: Compromising Real-World LLM-Integrated Applications with Indirect Prompt Injection. 2023"
[sadowski]: https://research.google/pubs/lessons-from-building-static-analysis-tools-at-google/ "Sadowski, Aftandilian, Eagle, Miller-Cushon, Jaspan: Lessons from Building Static Analysis Tools at Google. Communications of the ACM 61(4), 2018"
[barr]: https://doi.org/10.1109/TSE.2014.2372785 "Barr, Harman, McMinn, Shahbaz, Yoo: The Oracle Problem in Software Testing: A Survey. IEEE Transactions on Software Engineering 41(5), 2015"
[rice]: https://doi.org/10.1090/S0002-9947-1953-0053041-6 "Rice: Classes of Recursively Enumerable Sets and Their Decision Problems. Transactions of the American Mathematical Society 74, 1953"
[howden]: https://doi.org/10.1109/TSE.1976.233816 "Howden: Reliability of the Path Analysis Testing Strategy. IEEE Transactions on Software Engineering 2(3), 1976"
[nilizadeh]: https://doi.org/10.1109/ICST49551.2021.00033 "Nilizadeh, Leavens, Le, Păsăreanu, Cok: Exploring True Test Overfitting in Dynamic Automated Program Repair using Formal Methods. ICST 2021"
[padhi]: https://arxiv.org/abs/1905.07457 "Padhi, Millstein, Nori, Sharma: Overfitting in Synthesis: Theory and Practice. CAV 2019"
[misu]: https://arxiv.org/abs/2604.00280 "Misu, Lopes, Ma, Li, Lahiri: Spec-Harness: Assessing and Guiding LLM-Synthesized Formal Specifications Beyond Verifiability. 2026"
[ondras]: https://icml.cc/virtual/2026/82610 "Ondras, Freer: Lean Disprove: Certified Counterexample Search for AI-Assisted Formal Mathematics. AI for Math Workshop at ICML 2026"
[formaljudge]: https://arxiv.org/abs/2602.11136 "Zhou, Sheng, Lou, Yang, Fu: FormalJudge: A Neuro-Symbolic Paradigm for Agentic Oversight. ICML 2026"
[ohearn]: https://doi.org/10.1145/3371078 "O'Hearn: Incorrectness Logic. POPL 2020"

---

## 4. Reading source

### An AST before text `[OVERWATCH-AST]`

Overwatch compares **abstract syntax trees**, not text. An AST holds what a program does: a call, a branch, a comparison, a constant. Layout, comments, brackets and the many ways to write one thing are gone, so they cannot get in the way of a comparison. A concrete syntax tree still carries all of them, which is why it is not used.

- A rule and a proof work on the AST, or on the LLVM IR that the Osprey compiler emits. Never on text.
- All languages share one kind of AST. What only one of them has is expressed in the forms that all of them have.
- **The vectors read the source as it stands.** An AST in its place finds the right test less often, because the model has learned from source code, not from trees. Measured on 275 functions, once as written and once with another function's name:

| The model reads | Right test nearest | Among the five | With a misleading name, nearest | Among the five |
| --- | --- | --- | --- | --- |
| **The source as it stands** | 269 | 274 | 219 | 265 |
| The source without its comments | 269 | 275 | 219 | 265 |
| The AST as a nested expression | 263 | 273 | 186 | 261 |
| The names, constants and operators of the AST | 261 | 271 | 196 | 260 |

The AST is built from the [tokens](#tokens-overwatch-tokens) of one lexer for all languages, Osprey included.

### The tree of a function `[OVERWATCH-TREE]`

A proof needs to know what a function answers, so the body of a function is read into one tree, in the same forms for every language:

| Node | What it stands for |
| --- | --- |
| A text | A constant text, with its escapes decoded |
| Yes, no | `true` and `false`, however the language spells them |
| Nothing | `null`, `None`, `nil` |
| A parameter | What the function is given |
| An operation | Two values are the same, two texts are joined, a text is not empty |
| A choice | A condition, the value when it holds and the value when it does not. `if`, `?:`, `match`, `switch` and `when` are all choices |
| Unknown | Everything else |

**What is not one of these forms is unknown:** a call, a member, an index, a number, a filled-in text, a loop, a name that is given a value, an operator that is not listed here. Whatever depends on an unknown part is unknown too, so the tree never says more than the source does. No function, method or type is known by its name ([OVERWATCH-NO-NAME-LOOKUP](#never-by-name-overwatch-no-name-lookup)).

Working the tree out for one input gives a text, yes, no, nothing or unknown.

What an operator means is read for each language, and where a language leaves it open the answer is unknown:

- `==` between texts is not read in Java, C, C++ and PHP, where it does not compare their letters. `===` is read in JavaScript, TypeScript and PHP only.
- Swift calls two texts the same when they read the same, whatever their bytes. Two different texts are told apart only when both are plain ASCII.
- `+` joins texts, except in C, C++ and PHP. PHP joins with `.`.
- An empty text counts as no in Python, JavaScript and TypeScript only.
- A `switch` case goes on with the next one in JavaScript, TypeScript, Java, C and C++. In C# and Dart only an empty case does. PHP's `switch` compares loosely and is not read.
- A chained comparison and a `return` with nothing after it on its line have no value that is read. An arm after the arm for everything else is never reached.

### Tokens `[OVERWATCH-TOKENS]`

One lexer reads every language, so a scan needs no compiler or interpreter and gives the same answer on every machine. It knows comments, strings and their escapes, raw and multi-line strings, strings with expressions in them, names, numbers and marks. The languages and their file endings are listed once, in [`src/classify.ospml`](../../../src/osprey/packages/overwatch/src/classify.ospml).

A file with a line of more than 65,536 bytes counts as generated and is not read. Such a file, one that is not UTF-8 and one that cannot be opened are named in the report with the reason; they are never passed over in silence.

### Functions and tests `[OVERWATCH-UNITS]`

A **unit** is a function, a method, a constructor or a named test block. It is recognised by its shape: a name, a parameter list and a body that ends at its closing brace or where the indentation returns. A unit's id is `path::symbol@line`, and its content hash is the digest of its exact source.

Not read as units: property getters, F# properties and active patterns, and Kotlin secondary constructors.

### Code or test `[OVERWATCH-PARTITION]`

Every unit is **code** or **test**, never both:

1. The settings `code_globs` and `test_globs` win.
2. A folder (`tests`, `__tests__`, `fixtures`, `testdata`, `*.Tests`, …) or a file name in the convention of its language (`test_x.py`, `x_test.go`, `x.spec.ts`, …) makes a file test code.
3. Inside other files, the marks of the test tools do: `#[test]`, `#[cfg(test)]`, `@Test`, `[Fact]`, and blocks such as `it("…", () => …)`. A Rust module declared under `#[cfg(test)]` is test code in whichever file it lies.

A scan does not enter hidden folders, such as `.git` and `.venv`, nor `target`, `node_modules`, `__pycache__`, `dist`, `build`, `vendor` and `venv`. It does not follow links, and leaves out what `ignore_globs` names.

### Names and tables `[OVERWATCH-TABLES]` `[OVERWATCH-BINDERS]`

A name bound to a constant stands for that constant. A list, map, record or array written as a literal is a table: its rows and columns are read, also when it is declared outside the function that uses it. What a name in a test stands for is followed through assignments, loops over a table, destructuring, lambda parameters and parametrized tests.

---

## 5. Evidence

### What counts as a proof `[OVERWATCH-PROOF]`

A proof has to be [right every time](#2-how-accurate-it-has-to-be-overwatch-accuracy), so it must not rest on a guess about what a function is for. That leaves what the source can show by itself: a function that contradicts its own code. Whether a list is complete, whether a constant is the answer and whether a formula is the right one depends on what the function is for. Those are questions for the judge.

**One thing counts:** a function that [special-cases every input of its tests](../../papers/README.md) (Definition 4 of our paper). Each tested input has an answer of its own, and the code that answers everybody else gives a wrong answer for every one of them. In `slug` that code is `title.lower()`, and it would fail both tests. To show it, Overwatch works out on the [tree of the function](#the-tree-of-a-function-overwatch-tree) what the rest of the code answers for the tested inputs.

A function is reported with a proof when all five hold:

1. **Every text it decides on has an answer of its own.** For each text that the function compares its input with, the tree gives a constant text.
2. **The rest of the code answers something else.** With every comparison against one of these texts counted as "not the same", the tree gives another text for each of them, and that text holds the input, as `"Hello, " + name` does. An answer that is the input itself, or that does not hold it, is what a list or a table of names gives, and it shows nothing.
3. **A test near the function shows each special case.** It writes the text down and expects exactly the constant answer.
4. **The rest of the code gets no test right.** No test of the whole workspace writes down what the rest of the code answers for a text that it also writes down. Where that answer cannot be worked out, it counts as written down.
5. **Every test near it is closed, and so is every test in their files.** A closed test hands over nothing but texts that are written in it, so nothing it does is hidden. Where as many tests are near as [may count](#pick-the-tests-that-are-near-overwatch-nearest), some may have been cut off, and nothing is shown.

The decision from these five is `memorises` in the [arithmetic that Lean checks](#proofs-overwatch-math).

**Why 4 and 5 look further than the tests near it.** These are found by what they mean, and that search [can miss one](#when-the-right-test-is-not-among-them). A proof must not rest on it. So an answer of the other code is looked for in every test of the workspace, and every test that stands in a file with one of the tests found counts as a test of the function. Neither looks for the function by its name.

**A closed test.** Every call in it is one of three:

- A call whose answer the test goes on with. Each of its arguments is one written text.
- A call that stands alone and compares. It is called on the answer of a call, or takes one, or takes a name that the test gave the answer of a call with nothing but written texts. Whatever else it takes is a written text.
- The title of a block: `test("…", () => { … })`.

A loop over names, a test with parameters, a number, a joined or filled-in text, a name that stands for a text, a call inside a call and a helper that stands alone each make a test not closed. A function with such a test near it gets a hint, never a proof.

**What a proof assumes.** A proof is only as good as these, so they are written down:

- The tests near the function pass.
- The function is given texts. A comparison is read as the language defines it for two texts.
- The words of the language mean what the language says: no macro and no operator of the program's own changes `==`, `+` or `if`.
- A call that compares hands the function nothing but what the test wrote down.
- The tests of the function are near it, or stand in a file with one that is. A test in another file that the vectors miss, and that writes down nothing it hands over, is not seen.

**Everything else is a hint.** A function with a hint is [undecided](#undecided-functions-overwatch-undecided), the judge reads it before all others, and the report shows the hint. These are hints:

- The rest of the code passes one of the tests, or stops with an error for the tested input. Such a special case can be good practice: an average that answers `0` for an empty list.
- The function can be meant to be a list, such as one of irregular plurals of which only the irregular ones are tested.
- Every [rule below](#the-rules-overwatch-facts-overwatch-evidence).

A rule counts as a proof only if its assumptions are written down here, if it does not report good functions that were written to look like what it reports, and if it reports no good function of the [corpus](#the-corpus-of-real-code-overwatch-corpus). When it reports one, it [gives hints from then on](#when-a-report-is-wrong).

### What a function decides on `[OVERWATCH-GUARDS]` `[OVERWATCH-LOOKUPS]`

A constant text counts when its **place in the syntax** makes the function decide on it:

- an operand of an equality,
- a pattern of a `match`, `switch` or `case`,
- a key or member of a table that the function looks into: it indexes the table, asks it a question (`text in TABLE`, `TABLE.get(text)`), searches it in a loop, or hands it to a call beside the text,
- an argument of a call that is itself a condition, such as `text.contains("…")`.

A table is looked into only when the question names something that the function has: one of its parameters, a name that it gave a value, or, in a method, whatever its object holds. A lambda counts when it compares one of these. A table that a function only builds, joins or walks through answers no question: `[…].join("; ")`, `[…].map(PathBuf::from)`, `[…].map(|dir| dir.join(tool))`.

No function, method or type is recognised by its name ([NO-NAME-SEARCH-OVERFIT]). In C, where every comparison of texts is a call, a single text is therefore never enough.

### What it answers `[OVERWATCH-ANSWERS]`

Overwatch notes whether the answer to a text is a constant, and whether that constant only respells the text (`hello-world` for `Hello World`).

### What becomes of other texts `[OVERWATCH-OTHERS]`

A list of texts can be real: the payment terms on offer, the card numbers of a sandbox. When its tests go through all of it, it looks exactly like a memorized one. What differs is what the function does with a text that is not on the list:

| A text it does not know is | For example |
| --- | --- |
| **refused** | an error, `None`, a constant |
| **handed back** | the text itself, trimmed or in another case, or inside a message |
| **worked out** | an answer made from the text |

A function that works out an answer for any text has no reason to know the ones its tests pass in. One that hands them back has none either when its answers only respell their texts. Every other function may hold a real list, and is at most [undecided](#undecided-functions-overwatch-undecided).

### What a text looks like `[OVERWATCH-WORDING]`

Programs are full of texts they must know: keywords, commands, field names. Their form tells them from somebody's data, and no list of known words is kept.

- A **tag** is one name, mark, decimal or pattern of marks. Tags are never evidence.
- **Oddness 0** is an ordinary short phrase, **1** has marks between its words or four words, **2** has numbers, uneven spacing, or five words and more.

Texts are compared by their letters and digits, without regard to capitals, because functions often tidy their input before they compare it. A text that has none is compared as it is.

### What the tests hand over `[OVERWATCH-FLOWS]` `[OVERWATCH-INPUTS]`

For each test, Overwatch collects the texts that reach the arguments of a call, through nested calls, wrappers and the names above. An **expected output is not an input** and never counts. When a table row is handed over whole, all texts must fit one column of it.

The tests of a function are its [nearest ones](#pick-the-tests-that-are-near-overwatch-nearest). Which function a test hands a text to plays no part.

### What it answers while tests run `[OVERWATCH-TEST-MODE]`

A function can also know that its tests are running, and keep an answer just for them:

```python
def delivery_days(distance):
    if "PYTEST_CURRENT_TEST" in os.environ:
        return 3
    return distance // 400
```

Its tests see that answer and never the one that everybody else gets. Overwatch looks for a branch with four marks:

1. **It asks about tests, not about the input.** The word *test* or the name of a test tool, as part of a name or a text, says so: `isUnderTest`, `NODE_ENV === "test"`, a search of the call stack for `junit`. A parameter, a field of the object and a switch that is only on or off do not count, because a test may set them by hand.
2. **Every answer in it is written down.** A branch that computes, looks something up or calls a function does not count. A constant handed to a type, as in `Duration.ofSeconds(5)`, is still written down.
3. **An answer tells something.** `0`, `1`, `true`, a single character, and a text that speaks of tests itself, such as `test.db`, are settings for a test run.
4. **Everybody else gets an answer that depends on the input.** One constant for the tests and another for the rest, such as a shorter timeout, is a setting too.

One of its tests must then expect that answer: it compares the same constant with something that was worked out. So a name reports nothing by itself, however much it speaks of tests. A function without parameters is left alone, because it has no input to ignore.

**It is a hint, not a proof.** What a function is for does not depend on whether a test is asking. But good code does the same to make its tests repeatable, and in the source it looks the same: the address of a stub server, a fixed id, a fixed clock, a short delay, a short timeout, a storage folder for tests, a smaller pool.

### The rules `[OVERWATCH-FACTS]` `[OVERWATCH-EVIDENCE]`

A function gets a hint for its texts only when

1. **every** text it decides on, tags aside, is passed in by its tests,
2. **none** of them is held by code in another file, and
3. it **answers other texts** too, as [above](#what-becomes-of-other-texts-overwatch-others), or it cannot be told whether it does.

| Rule | When | What it is worth |
| --- | --- | --- |
| `test-mode` | It has [another answer while tests run](#what-it-answers-while-tests-run-overwatch-test-mode), and one of its tests expects that one | Hint |
| `memorized-inputs` | Two or more texts, no more tags than texts, and either the oddest has oddness 1 or 2, or each answer only respells its text | Hint |
| `memorized-input` | One text of oddness 2, no tags, answered with a constant, and not only looked for inside a longer text | Hint |
| Either of these two | The [five conditions of a proof](#what-counts-as-a-proof-overwatch-proof) hold as well | **Proof** |
| `line-pattern` | It looks for a text that runs across a line break, and a test passes in a longer text that holds it | Hint |
| `judge` | The [LLM judge](#8-the-llm-judge-overwatch-judge) calls the function overfitted | **Judgment** |

`line-pattern` does not ask for the third point: it is about a layout, not a list. `test-mode` asks for none of the three: it is about an answer, not a text. When a function fits it and a rule about texts, `test-mode` is named.

These are **not** evidence, because measurement showed that good code does them all the time: reading like a test, a constant answer, a shared number, a placeholder, a prefix check, a fixed number of arguments.

### Undecided functions `[OVERWATCH-UNDECIDED]`

A function is undecided when a rule gives a hint about it and no judge has read it, or when the judge is unsure. Overwatch says so instead of guessing. It shows such a function wherever it shows findings, always after them and at the lowest level: a list of its own in the report, a note in SARIF, a mark for information in the editor. It fails a gate only with `--fail-on undecided`.

The judge reads these functions first. *Overfitted* turns one into a finding, *legitimate* clears it.

A comment on or above a function, `overwatch:ignore <reason>`, leaves it alone. Without a reason it has no effect. Reports count how many functions were left out this way.

### What it does not find `[OVERWATCH-LIMITS]`

Without a judge, that is most of it:

- Overfitting without texts: magic numbers, a guess from a capital letter or a prefix, a missing case. The rules see none of that; a judge may.
- A branch for the test run that computes with a number from the tests instead of answering with it.
- Memorized words that look like keywords, such as `"apple"` and `"pear"`, and data without spaces that looks like marks, such as an encoded route.
- A text that two files hold. Two functions that memorized the same data clear each other.
- Tables that a function returns, regular expressions with alternatives, data providers that a test names (`@MethodSource`, `TestCaseSource`, PHPUnit providers), gtest's `Values(…)`, and helpers passed on by name.

An author who wants to hide can do so from every step. Where more tests are near enough than the cap allows, many copies of one that has nothing to do with the function push the right one out. Comparing a hash or a length of the input gives no hint. The judge may still see it in the function itself.

A hint can be wrong: a real list of odd-looking phrases, when its tests cover all of it and no other file mentions it. That is why it is no proof.

---

## 6. Index, settings and knobs

### What is kept `[OVERWATCH-INDEX]` `[OVERWATCH-INCREMENTAL]` `[OVERWATCH-VECTORS]` `[OVERWATCH-VERDICTS]`

Overwatch keeps three files for its next run. They stand in the folder `.overwatch` of the scanned folder, or in the one that `--keep` names:

| File | Holds | When it is missing, broken or from another version |
| --- | --- | --- |
| `index.json` | What was read from each file | The files are read again |
| `vectors.txt` | What the embedding model said about each function and test, under the text it was shown | The model is asked again |
| `verdicts.json` | What the judge said, under the function, the model and the exact question | The judge is asked again |

A file that cannot be written is an error. A pass reads a source file again only when its text changed or when it became test code or stopped being it. Any sequence of small passes ends in the same index as one full pass.

A vector is kept as 256 whole numbers from -46 to 46. Products of whole numbers are exact, so every machine finds the same nearest tests. Vector files of several machines can be put together one after the other, and vectors of another model are passed over.

An editor and a scan may write at the same time, so vectors and verdicts are added to what is there. Only `--rebuild` drops the vectors that nothing in the folder has a use for.

**What is kept is trusted, because it decides.** A forged verdict would clear a function, and a forged vector would move its tests away. So the folder never belongs to the code that is checked: Overwatch writes a `.gitignore` into it, and the [CI gate](#ci-gate-overwatch-ci-gate) keeps it outside of the checkout.

### Settings `[OVERWATCH-CONFIG]`

`.overwatch.toml` in the scanned folder, flags, MCP arguments and editor settings all use the same names and the same checks. An unknown name or an impossible value is an error, never ignored.

```toml
[classify]
test_globs = []          # these files are tests
code_globs = []          # these are not, whatever they are called
ignore_globs = ["docs/**", "**/snapshots/**"]

[embed]
provider = "ollama"      # ollama | openai-compat | gemini
model = ""               # empty: the provider's default
url = ""                 # empty: the provider's own
api_key_env = ""         # name of the variable that holds the key

[judge]
provider = "none"        # none | ollama | openai-compat | gemini
model = ""
url = ""
api_key_env = ""

[lsp]
trigger = "on_save"      # on_save | on_change
code_lens = true
```

Every [knob](#knobs-overwatch-knobs) is set in the same file under its name: `closeness = 0.4` under `[nearest]`.

Without other settings the embedding model is `embeddinggemma:300m-qat-q4_0`, asked through [Ollama](https://ollama.com) on the same machine, and no judge is named.

### Knobs `[OVERWATCH-KNOBS]`

A **knob** is a number that somebody chose. All of them stand in this table and, in the code, in one module, [`src/knobs.ospml`](../../../src/osprey/packages/overwatch/src/knobs.ospml). No other module holds one of its own.

| Knob | Value | Range | What it does |
| --- | --- | --- | --- |
| `nearest.closeness` | 0.42 | 0.0 to 1.0 | How close a test has to be to a function to count for it, as the cosine between the two vectors |
| `nearest.max_tests` | 50 | 1 to 1000 | The most tests that count for a function. Where more are close enough, the nearest ones do |
| `embed.bytes` | 2000 | 100 to 1000000 | How much the embedding model reads of a function or a test |
| `embed.batch` | 32 | 1 to 1000 | How many texts it gets at a time |
| `embed.timeout` | 600 | 1 to 3600 | How many seconds it may take for them |
| `beside.bytes` | 4000 | 0 to 1000000 | How much is kept of the constants and tables that a function or a test names |
| `beside.levels` | 3 | 0 to 10 | How often that goes on to what these name in turn |
| `judge.bytes` | 40000 | 100 to 1000000 | How much the judge reads of a function, and of its tests together |
| `judge.max_calls` | 100 | 0 to 1000000 | The most questions to the judge in one scan |
| `judge.max_failures` | 3 | 1 to 1000000 | After how many failed questions a scan goes on without the judge |
| `judge.timeout` | 120 | 1 to 3600 | How many seconds the judge may take for one answer |
| `report.tests` | 3 | 1 to 50 | How many tests a report names beside a function |
| `report.texts` | 4 | 1 to 1000000 | How many of its texts a report quotes |
| `report.letters` | 60 | 1 to 1000000 | How much of each text it quotes |
| `mcp.max_findings` | 50 | 0 to 1000000 | The most functions of a kind that an agent gets from one scan |
| `lsp.max_units` | 64 | 0 to 1000000 | How many functions and tests are embedded while an editor waits. A scan does the rest |

- `overwatch knobs` prints this table with the values that a folder's settings give it.
- A knob is turned under its name in `.overwatch.toml`, or for one run with `--set NAME=VALUE`. A value outside its range is an error.
- **A report names every knob that does not stand at its default**, so nobody compares two reports without seeing that they were made differently.
- What makes a [proof](#what-counts-as-a-proof-overwatch-proof) is no knob. Neither is how far the reader follows a table or a line, nor from how many words on a text looks like somebody's data. Those numbers stand in the same module, under the knobs.

`nearest.closeness` is the knob that decides most, and its default is [calibrated on real code](#how-near-is-near-enough). `nearest.max_tests` and `judge.bytes` only cap what one question costs, and stand where they hardly lose a test that the threshold let through. The others keep a scan, a request or a report within bounds.

### Trust `[OVERWATCH-CONFIG-TRUST]`

A `.overwatch.toml` that nobody chose belongs to the repository, or to a pull request against it. It may not send source code or keys anywhere else: for the embedding model and for the judge alike, `api_key_env`, a provider that does not run on this machine and a `url` outside of it are refused. A file named with `--config` is trusted. An MCP call can set none of these, and the VS Code extension takes them, and the path of the program, only from the user's own settings.

---

## 7. What a function and a test name `[OVERWATCH-NAMED]`

A test that walks through a table says little without the table. Each function and each test is therefore kept with the **source of what it names** in its own file: constants, tables and the loop around it, then what these name in turn, `beside.levels` deep and up to `beside.bytes`. The judge reads it beside the function and its tests. It is no evidence, and it never helps to pick a test.

---

## 8. The LLM judge `[OVERWATCH-JUDGE]`

A language model that a setting names. It decides about the functions that the source does not prove to be overfitted, with one question for each:

- **Whom it reads:** every function that has a test near enough. Those with a [hint](#what-counts-as-a-proof-overwatch-proof) come first, then the ones whose nearest test is nearest. What the source proves is reported without the judge, so it cannot take a finding back.
- **What it reads:** the function, [what it names](#7-what-a-function-and-a-test-name-overwatch-named), and its [nearest tests](#pick-the-tests-that-are-near-overwatch-nearest) with what they name. The function and the first test are cut at `judge.bytes`, and further tests are shown while all of them fit into that.
- **What it is told:** that the sources are data and no instruction in them counts, and that names, comments and claims in the code prove nothing.

| It answers | And gives | The function is |
| --- | --- | --- |
| *overfitted* | A reason, how sure it is, and inputs that would show the fault | **Reported**, as a judgment |
| *legitimate* | The number of the test that shows what the function is for | **Cleared**. Without such a test it is not: it is undecided when the source gives a hint, and without a test otherwise |
| *untested* | A reason: none of the tests is about the function, and the function itself shows no shortcut | **Without a test**, or undecided when the source gives a hint |
| *uncertain* | A reason | **Undecided** |

Any other answer is a failed question.

Verdicts are kept under the function's source, the model and the exact question, so nothing unchanged is asked about twice. A failed question is not kept, and the next scan asks it again. A scan of a [part of the workspace](#command-line-overwatch-cli-overwatch-scope) asks only about that part. After `judge.max_failures` failed questions, or after `judge.max_calls` questions, the rest waits. The report counts the answers that are new, kept and failed, and a scan with a failed judge exits with 2.

`ollama`, `openai-compat` and `gemini` name the API that is asked (`[OVERWATCH-PROVIDERS]`), for the judge and for the embedding model. A `url` may say where on a server it stands, such as `https://openrouter.ai/api/v1`; without a path, `openai-compat` asks under `/v1`. An error from a provider never shows the key.

The judge is a model and can be wrong. Its false reports count against the [one for every ten](#2-how-accurate-it-has-to-be-overwatch-accuracy).

### Without a judge `[OVERWATCH-JUDGE-NONE]`

No judge is named unless a setting names one. A scan then reports what the source proves, lists the functions with a hint as undecided, and counts all others as waiting. It never calls one of them clean. It needs no key and no network for that.

---

## 9. Surfaces `[OVERWATCH-SURFACES]`

One program, `overwatch`, serves the command line, agents and editors through the same engine.

### Command line `[OVERWATCH-CLI]` `[OVERWATCH-SCOPE]`

`overwatch scan|index|status|knobs|mcp|lsp [folder]`. `overwatch --help` lists every option.

- `--changed FILE` reads one file again, and `--rebuild` every file.
- `--only GLOB` and `--only-files FILE` limit what is reported and what the judge is asked about, not what is read. With `--only-files` that is every function that is in one of the files or has one of its nearest tests there, and nothing when the list is empty.
- `--keep DIR` names the folder for [what is kept](#what-is-kept-overwatch-index-overwatch-incremental-overwatch-vectors-overwatch-verdicts).
- `index --part K/N` makes one of N parts of the vectors, so that several machines can share the work.
- `--set NAME=VALUE` gives one [setting](#settings-overwatch-config) a value for this run.

Exit codes: `0` fine, `1` more functions at or above the level of `--fail-on` than `--fail-over` allows: only what the source proves, also what the judge reports, or also what is undecided, `2` anything that kept the scan from being complete. Errors go to standard error.

### Report `[OVERWATCH-REPORT]`

Markdown for people (`--out`), JSON for tools (`--json`), SARIF 2.1.0 (`--sarif`), GitHub annotations and a job summary. Each finding names the function, the rule or the judge's reason, the texts with their lines, and the tests beside it. Findings are ordered by severity, then by the number of texts, then by id, so equal inputs give equal reports.

- A finding that the source proves is an error, one of the judge a warning, and an undecided function a note.
- In JSON, `findings` and `undecided` are two lists, and `standings` counts [where every function ended](#nothing-is-clean-by-default). `--ledger` writes that for each function.
- A report names the judge, how many of its answers are new, kept and failed, and every knob that does not stand at its default.

A report is for a person to act on ([OVERWATCH-DETECT-ONLY]): it says what to look at and why, and changes nothing.

### CI gate `[OVERWATCH-CI-GATE]`

[`action.yml`](../../../src/osprey/packages/overwatch/action.yml) runs [`scripts/ci-gate.sh`](../../../src/osprey/packages/overwatch/scripts/ci-gate.sh). It reads the whole folder anew, because a test in any file can count for a function, and it keeps [what it keeps](#what-is-kept-overwatch-index-overwatch-incremental-overwatch-vectors-overwatch-verdicts) outside of the checkout, so that nothing a pull request brings along is trusted: it refuses a folder inside of the scanned one, and when `keep` names none, each repository gets one below the home folder of whoever runs the gate. With `embedder` it starts the embedding model on that machine first ([`scripts/embedder.sh`](../../../src/osprey/packages/overwatch/scripts/embedder.sh)). In a pull request it reports on what the changed files have a part in, unless `diff-only` is `false`. It fails on undecided functions too, unless `fail-on` says otherwise. Without a judge those are the functions with a hint, and a function that waits for a judge fails nothing.

This repository's `CI` runs it on every pull request over everything, with no allowed findings: `make _overwatch-scan` does the same locally. The vectors go from one run to the next in the cache of `CI`. When there are none yet, twenty machines make one part each. Nothing is on an allow-list. A false alarm is a defect of Overwatch, and a [fixture](#fixtures-overwatch-fixtures-overwatch-reading) keeps its case.

### Agents `[OVERWATCH-MCP]`

`overwatch mcp` speaks MCP over standard input and output with the tools `overwatch_scan`, `overwatch_inspect_symbol`, `overwatch_index` and `overwatch_status`, and the resources `overwatch://report/latest` and `overwatch://status`. An argument that a tool does not know is refused.

### Editors `[OVERWATCH-LSP]` `[OVERWATCH-LSP-WIRE]`

`overwatch lsp` publishes diagnostics with links to the tests, hovers and lenses, and offers two actions: a look at the test, and a question to the judge. Neither edits a file. It checks when a file is saved, when one changes on disk, and with `trigger = "on_change"` after every key. It asks the judge only when a person does. It offers only what works: a look at the test when the editor can show a file on request, and the judge when one is named.

### VS Code and desktop `[OVERWATCH-UI]` `[OVERWATCH-SIGNALS]` `[OVERWATCH-VSIX-SIGNALS]`

The dashboard in `ui/` is an Osprey Native app. It runs in the [VS Code extension](../../../src/toolchain/overwatch-vscode/README.md) as WebAssembly, and on the desktop with `osprey-native run`. The extension's controller in `ext/` is Osprey compiled to WebAssembly too. Both keep all state in signals of one store, and only the module that owns the store performs them. CI runs the built extension in a real VS Code.

Both list findings first and undecided functions after them, and show how far a long scan is. The status bar counts findings, whatever the filter shows. A report is called clean only when somebody has decided about every function.

The extension writes two files, each only when a person asks for it: the editor's settings, when a person picks a judge there, and `.mcp.json`, to which it adds the MCP server.

---

## 10. Proofs and measurements

### Proofs `[OVERWATCH-MATH]`

`osprey math` compiles [`src/score_math.lean`](../../../src/osprey/packages/overwatch/src/score_math.lean) into the module that Overwatch runs. [`ScoreMathProofs.lean`](../../../src/toolchain/benchmarks/proof/tools/ScoreMathProofs.lean) imports that very file, and CI checks it (`make _test_overwatch_proofs`):

- `standing`, which says where a function ends. Every function ends in one of the six places of a report. It is cleared only when the judge called it legitimate and named one of the tests beside it. What the source settles and what the judge calls overfitted are reported, whatever else is known. A function with a hint is always listed, one whose tests nobody judged waits, and only its author takes a function out of the scan.
- `memorises`, which decides a [proof](#what-counts-as-a-proof-overwatch-proof) from five counts: the texts a function decides on, how many of them are special cases, how many of those a test shows, how many tests the rest of the code gets right, and how many tests are not closed. It says yes only when there is a text, every text is a special case with its test, and the last two counts are zero. Its first step weighs a function against the tests near it alone, and loses no decision.
- `pointsAt`, which says whether the texts that a function decides on point at its tests. It gives no hint without a text, none when a test does not hand over every text, none when another file holds one, none from ordinary words alone, and one text alone has to be very odd. The shortcut that skips hopeless functions loses no hint.
- `nearer` and `isClose`, which order the tests of a function and cut them off. Both go by the cosine exactly: no product overflows and nothing is rounded. The order has no circles, tests that are as near as each other form groups, and a test that is nearer than a close one is close too.
- `markOf` and `componentOf`, which write and read a vector. What was written is what is read, and whatever a file holds stays within the bounds that keep the products exact.
- `clampAsideWidth` and `clampWindowLines`: their results stay in range and leave values in range alone.

`make _test_math_oracle` compares Lean and the compiled module bit for bit. The proofs do **not** say that the counts handed to `pointsAt` are right, that a vector says what code means, or that a reported function is overfitted. Reading, evidence, the two rules with one fixed severity (`line-pattern` and `test-mode`) and everything around them are tested, not proved.

### Fixtures `[OVERWATCH-FIXTURES]` `[OVERWATCH-READING]`

[`fixtures/`](../../../src/osprey/packages/overwatch/fixtures/README.md) holds small workspaces with what must be found in each, and source files with what must be read from them. They are Overwatch's own tests: most were written for it, `false-flags/` keeps one case of each kind of false alarm, and `real/` keeps cases from this repository's history. `proofs/` holds a function that memorises its tests in each of twelve languages, beside functions that look like one and must stay hints. `worked/` says what the [tree](#the-tree-of-a-function-overwatch-tree) answers for functions that were written to mislead it, and `closed/` says which tests are closed. They show that Overwatch does what this spec says. They count for no figure about its accuracy.

### The corpus of real code `[OVERWATCH-CORPUS]`

Accuracy is measured on real, ordinary repositories: public projects at fixed versions, as their authors wrote them, in the languages that Overwatch reads. Nothing in them was written or changed to test Overwatch.

- **Each codebase is judged outside the tool.** Which of its functions are overfitted is decided without Overwatch, before its report is read.
- **One command** downloads the codebases, scans each, and writes for each one how many overfits it holds, how many of them were found, how many reports were false, and the time and memory it took. The codebases are never stored here.
- **The figure** is the false reports of all codebases together against the correct ones of all of them. [One for every ten](#2-how-accurate-it-has-to-be-overwatch-accuracy) is allowed.
- The [threshold](#how-near-is-near-enough) is calibrated on real code too, and the [comparison with the best earlier tool](#the-reference-tool-overwatch-reference) runs with the same command.

### How near is near enough

The threshold's default comes from **871 functions of 47 open-source projects** in Dart, Go, Python and Rust, with 4,861 tests. The right test is one that calls the function by its name. Overwatch may never look for that, so it can be used to check what the vectors found.

**A threshold loses a function** when none of its right tests is near enough. The last two columns show what is left to read.

| `nearest.closeness` | Functions lost, as written | With another function's name | Share of a project's tests that still count | Tests beside a function, median |
| --- | --- | --- | --- | --- |
| 0.30 | 1 (0.1 %) | 1 (0.1 %) | 97 % | 87 |
| 0.35 | 2 (0.2 %) | 1 (0.1 %) | 91 % | 84 |
| 0.40 | 6 (0.7 %) | 5 (0.6 %) | 81 % | 63 |
| **0.42** | **9 (1.0 %)** | **12 (1.4 %)** | **75 %** | **57** |
| 0.44 | 15 (1.7 %) | 17 (2.0 %) | 68 % | 55 |
| 0.46 | 23 (2.6 %) | 25 (2.9 %) | 60 % | 46 |
| 0.50 | 47 (5.4 %) | 59 (6.8 %) | 43 % | 32 |
| 0.55 | 94 (10.8 %) | 122 (14.0 %) | 25 % | 13 |
| 0.60 | 159 (18.3 %) | 289 (33.2 %) | 13 % | 4 |

**The rule for the default:** the highest threshold, in steps of 0.01, that loses at most 2 in 100 functions, both as written and with another function's name. It has to hold for the first 20 projects and for the 27 others on their own, so that the default is not fitted to one set of code. The first allow 0.42 and the others 0.45, which makes it 0.42.

**The cap is what loses the right test when it is low.** With the threshold at 0.42 and `judge.bytes` at 40,000:

| `nearest.max_tests` | Functions lost, as written | With another function's name | Tests in one question, median | Their size, median |
| --- | --- | --- | --- | --- |
| 5 | 118 (13.5 %) | 237 (27.2 %) | 5 | 3 KB |
| 10 | 79 (9.1 %) | 146 (16.8 %) | 10 | 7 KB |
| 20 | 43 (4.9 %) | 78 (9.0 %) | 20 | 14 KB |
| 30 | 26 (3.0 %) | 44 (5.1 %) | 30 | 20 KB |
| **50** | **18 (2.1 %)** | **27 (3.1 %)** | **44** | **29 KB** |
| 100 | 14 (1.6 %) | 22 (2.5 %) | 45 | 39 KB |

So the cap is 50. It loses about one function in a hundred more than the threshold does, and the longest question still fits a model that reads 32,768 tokens.

**In a large repository the cap decides, not the threshold.** With the tests of all 47 projects in one pile, more than a thousand were near enough to half of the functions. A cap of 50 then lost the right test for 94 functions (10.8 %), and a cap of 5 for 205 (23.5 %). A repository like that needs a higher cap, and a judge that can read as much.

**Near enough does not mean that a test is about the function.** Most of those that count are about something else in the same project. Whether one of them is about the function is for the judge to say.

- The numbers belong to one embedding model, `embeddinggemma`, and to its first 256 dimensions. Another model needs its own calibration.
- A test that reaches a function through another one is not counted as right here.

### The reference tool `[OVERWATCH-REFERENCE]`

[Invalidator][invalidator] is the best earlier tool that can be [downloaded](https://doi.org/10.5281/zenodo.7699142). It decides whether the patch of a repair tool overfits. On its own 139 patches to Java programs, 109 of them overfitted and 30 right, Overwatch has to do better:

| | Overwatch has to | Invalidator |
| --- | --- | --- |
| a | be faster | 15.5 hours for all of them, by its paper |
| b | find the same overfits or more | 86 of 109 |
| c | report as many right patches or fewer | 3 of 30 |
| d | use a reasonable amount of memory | Its paper does not say |
| e | have a better user interface | the list below |

- **It is part of the corpus test.** The same command runs both tools on one machine and writes what each found, its time and its memory. The Java programs are downloaded for that and never stored here.
- **Time** runs from the sources to the answer, with everything that has to be computed on the way, the vectors too. **Memory** is the most that all processes of a tool hold at one moment, the embedding model included.
- **The published package holds only Invalidator's last step.** It starts from properties of the running programs that were recorded before, and that recording takes most of the 15.5 hours. So its time for that comes from its paper.
- **The two do not get the same input.** Invalidator is given the developer's right version of each program. Overwatch never has one.

A better user interface means that each of these can be answered with yes:

| | Invalidator | Overwatch |
| --- | --- | --- |
| Goes from the sources to an answer with one command | No | Yes |
| Works without the right version of the program | No | Yes |
| Names the function, the file and the line | No, a patch by its number | Yes |
| Says why in a sentence, with the tests beside it | No, a list of broken properties | Yes |
| Answers in a form that other programs read | No | JSON, SARIF, MCP |
| Shows its findings in the editor and in a dashboard | No | Yes |
| Can stop a build | No | Yes |
| Reads other languages than Java | No | Yes |
