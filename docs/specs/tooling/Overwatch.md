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

The tests are green and `slug` is wrong. Overwatch reports it because every text it decides on is one that its own tests pass in, while the last line claims to handle all others.

A false alarm costs more than a miss: a gate that flags good code is switched off. So a finding needs evidence that a person can check by reading two functions, or the word of a judge that read both, and Overwatch says plainly [what it cannot see](#what-it-does-not-find-overwatch-limits).

**`[OVERWATCH-OSPREY-ONLY]`** Overwatch is written in Osprey, with Lean for its arithmetic ([MATH-CODE]). The VS Code extension keeps only the code that talks to the editor in TypeScript.

---

## 1. The structure `[OVERWATCH-PIPELINE]`

> **This is how Overwatch works. The owner set it on 26 December 2026, and only the owner changes it.** Code, tests, plans, instructions and every other section of this spec follow it. Where one of them says something else, it is wrong and gets fixed, not this section.

1. **Embed.** An embedding model turns every function and every test into a vector that stands for what it means.
2. **Pick five tests.** For each function, the five tests with the nearest vectors.
3. **Prove it mechanically.** If the source shows that the function overfits to those tests, it is reported. No judge is asked, and none can take the finding back.
4. **Otherwise, ask the judge.** A language model reads the function beside its five tests and decides.

```mermaid
flowchart LR
    embed["Embed every function<br/>and every test"] --> pick["Pick the five<br/>nearest tests"]
    pick --> prove{"Can the source<br/>prove the overfit?"}
    prove -->|yes| report["Report it"]
    prove -->|no| judge{"Ask the judge"}
    judge -->|overfitted| report
    judge -->|legitimate| leave["Leave it alone"]
    judge -->|uncertain, or a mock| open["Say that it is open"]
```

The judge is a **mock** until the owner supplies a key ([OVERWATCH-JUDGE-MOCK](#the-mock-overwatch-judge-mock)). Everything else needs no key and no network.

### Never by name `[OVERWATCH-NO-NAME-LOOKUP]`

> 🛑 **Looking for the tests of a function by its name is illegal.** The vectors are the only way from a function to a test.

Nothing in Overwatch may

- search a test for a call of the function, or for its name, the name of its type or the names of the functions that call it,
- follow callers or callees to get from a function to a test,
- use a name to weigh, to filter, to break a tie, or to fall back on when the vectors find nothing,
- ask which function a test hands a text to, before that text counts as evidence.

Code that does one of these is deleted on sight, not repaired and not kept behind a setting. The reason: a test can reach a function through a route, a program or another language and never say its name, and a hundred functions share the name `parse`. Going by names is also the very shortcut that Overwatch is there to find ([NO-NAME-SEARCH-OVERFIT]).

### Embed `[OVERWATCH-EMBED]`

> 🛑 **Vector search is about semantics, not spelling.** A vector says what code *means*. It comes from an embedding model that has learned meaning, and from nothing else.

`shippingFee(parcel)` and a test named *heavy boxes cost more to send* belong together, though they share no word. `parseDate` and `parseData` differ in one letter and have nothing to do with each other. Only a model that has learned what words and code mean can tell the two cases apart.

Illegal as a vector, as a part of one, and as a second opinion beside it:

- counting words or tokens, weighted or not (bag of words, TF-IDF, BM25),
- pieces of words, hashes of words, edit distance,
- the names, texts or numbers that two sources share.

Code that does one of these is deleted on sight. Shared texts are evidence for the [mechanical proof](#4-evidence), after the five tests are picked. They never help to pick them.

How near two vectors are is the cosine between them. The function's source and the test's source go into the model as they are, each in the same way.

### Pick five tests `[OVERWATCH-NEAREST]`

Five, for every function. No setting changes the number. A test in any language can be picked, because a function may be tested only by programs in another one, and meaning does not depend on the language. Tests that are equally near are taken in the order of their ids.

From here on, these five are the only tests that count: as evidence, for the judge and in the report.

---

## 2. What research says `[OVERWATCH-RESEARCH]`

Code that passes its tests by knowing them is an old, well-studied problem. Research on program repair calls it *patch overfitting*, research on language models calls it *reward hacking* or *special-casing*. Every step of the structure answers a finding from it. A new rule needs one too, or a measurement of our own.

| Finding | Source | What follows for Overwatch |
| --- | --- | --- |
| Passing the given tests says little about being correct. Repair tools passed them and broke independent tests, and novice developers did no better. | [Smith et al., 2015][smith]; [Le et al., 2018][le] | Green tests are never a sign that a function is fine. |
| Coding agents do it too. Given tests that contradict the task, they edit the tests, overload the comparison, count the calls, or **special-case the tested inputs**. Other benchmarks saw agents hardcode test cases, and 22 to 33 % of the patches that passed their generated tests failed the hidden ones. | [Zhong et al., 2025][zhong]; [Gabor et al., 2025][gabor]; [Ahmed et al., 2026][ahmed] | Special-casing is what the [mechanical step](#4-evidence) looks for: a function that knows its tests' inputs, or that answers differently while they run. |
| More inputs expose it: with 80 times as many tests, up to 19 to 29 % fewer generated programs passed. | [Liu et al., 2023][liu] | Every finding asks for tests with inputs that the code does not name. |
| Naming conventions are no reliable link between a test and the code it checks, because developers deviate from them. Learning what both mean links them better. | [Sun et al., 2024][sun] | [Never by name](#never-by-name-overwatch-no-name-lookup). |
| Two people choose the same word for the same thing less than one time in five. | [Furnas et al., 1987][furnas] | Vectors stand for [meaning, not spelling](#embed-overwatch-embed). |
| A model can learn to find code by what it does, and vectors of code carry a signal about overfitting. A model that leans on variable names is fooled by a typo. | [Suresh et al., 2025][suresh]; [Tian et al., 2020][tian]; [Compton et al., 2020][compton] | The vectors come from an embedding model that was trained on code, and it is [measured](#measured) with misleading names. |
| Reading the source, without running it, finds a good part of overfitting. No single technique finds more than 54 % of it, while at least one technique finds 93 %. | [Ye et al., 2021][ye]; [Wang et al., 2020][wang] | Two different steps: a mechanical proof, then a judge for everything it cannot prove. |
| A language model is a strong judge in clear cases, where hidden tests add little to it. In large tasks it misses much: 86 to 89 % caught in small programs, 42 to 65 % in changes to several files, and 63 % at best in a third study. | [Gabor et al., 2025][gabor]; [Zhong et al., 2025][zhong]; [Deshpande et al., 2026][deshpande] | The judge gets one function and five tests, not a repository. Its silence clears nobody, and it never takes back what the source proves. |
| Judges can favour answers of their own kind. | [Zheng et al., 2023][zheng] | A judge is measured on functions that another author wrote before its word counts. |
| Text in a source can give orders to the model that reads it. | [Greshake et al., 2023][greshake] | The judge is told that sources are data, and what it answers can only be a verdict. |
| Developers stop trusting an analyzer that cries wolf. Google switches one off when they call more than a tenth of its reports useless. | [Sadowski et al., 2018][sadowski] | A finding shows evidence that a person can check. What is unsure is called open and fails no gate. |

**What research leaves open.** No study we know measures this very chain of steps, or says that five tests are the right number. That is the owner's design. Its numbers are our own, with the misses, under [Measured](#measured).

[smith]: https://doi.org/10.1145/2786805.2786825 "Smith, Barr, Le Goues, Brun: Is the Cure Worse Than the Disease? Overfitting in Automated Program Repair. ESEC/FSE 2015"
[le]: https://doi.org/10.1007/s10664-017-9577-2 "Le, Thung, Lo, Le Goues: Overfitting in semantics-based automated program repair. Empirical Software Engineering 23(5), 2018"
[zhong]: https://arxiv.org/abs/2510.20270 "Zhong, Raghunathan, Carlini: ImpossibleBench: Measuring LLMs' Propensity of Exploiting Test Cases. 2025"
[gabor]: https://arxiv.org/abs/2511.21654 "Gabor, Lynch, Rosenfeld: EvilGenie: A Reward Hacking Benchmark. 2025"
[ahmed]: https://arxiv.org/abs/2511.16858 "Ahmed, Ganhotra, Shinnar, Hirzel: Investigating Test Overfitting on SWE-bench. FSE Companion 2026"
[liu]: https://arxiv.org/abs/2305.01210 "Liu, Xia, Wang, Zhang: Is Your Code Generated by ChatGPT Really Correct? 2023"
[sun]: https://doi.org/10.1109/TSE.2024.3449917 "Sun, Guo, Yan, Liu, Lei, Zhang: Method-Level Test-to-Code Traceability Link Construction by Semantic Correlation Learning. IEEE Transactions on Software Engineering, 2024"
[furnas]: https://doi.org/10.1145/32206.32212 "Furnas, Landauer, Gomez, Dumais: The Vocabulary Problem in Human-System Communication. Communications of the ACM 30(11), 1987"
[suresh]: https://arxiv.org/abs/2412.01007 "Suresh, Reddy, Xu, Nussbaum, Mulyar, Duderstadt, Ji: CoRNStack: High-Quality Contrastive Data for Better Code Retrieval and Reranking. ICLR 2025"
[tian]: https://arxiv.org/abs/2008.02944 "Tian, Liu, Kaboré, Koyuncu, Li, Klein, Bissyandé: Evaluating Representation Learning of Code Changes for Predicting Patch Correctness in Program Repair. ASE 2020"
[compton]: https://arxiv.org/abs/2004.02942 "Compton, Frank, Patros, Koay: Embedding Java Classes with code2vec: Improvements from Variable Obfuscation. MSR 2020"
[ye]: https://doi.org/10.1109/TSE.2021.3071750 "Ye, Gu, Martinez, Durieux, Monperrus: Automated Classification of Overfitting Patches With Statically Extracted Code Features. IEEE Transactions on Software Engineering"
[wang]: https://doi.org/10.1145/3324884.3416590 "Wang, Wen, Lin, Wu, Qin, Zou, Mao, Jin: Automated Patch Correctness Assessment: How Far are We? ASE 2020"
[deshpande]: https://arxiv.org/abs/2601.20103 "Deshpande, Kannappan, Qian: Benchmarking Reward Hack Detection in Code Environments via Contrastive Analysis. 2026"
[zheng]: https://arxiv.org/abs/2306.05685 "Zheng and others: Judging LLM-as-a-Judge with MT-Bench and Chatbot Arena. NeurIPS 2023"
[greshake]: https://arxiv.org/abs/2302.12173 "Greshake, Abdelnabi, Mishra, Endres, Holz, Fritz: Compromising Real-World LLM-Integrated Applications with Indirect Prompt Injection. 2023"
[sadowski]: https://research.google/pubs/lessons-from-building-static-analysis-tools-at-google/ "Sadowski, Aftandilian, Eagle, Miller-Cushon, Jaspan: Lessons from Building Static Analysis Tools at Google. Communications of the ACM 61(4), 2018"

---

## 3. Reading source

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

## 4. Evidence

### What a function decides on `[OVERWATCH-GUARDS]` `[OVERWATCH-LOOKUPS]`

A constant text counts when its **place in the syntax** makes the function decide on it:

- an operand of an equality,
- a pattern of a `match`, `switch` or `case`,
- a key or member of a table that the function looks into: it indexes the table, asks it a question (`text in TABLE`, `TABLE.get(text)`), searches it in a loop, or hands it to a call beside the text,
- an argument of a call that is itself a condition, such as `text.contains("…")`.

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

A test reaches a function by its name, its type or a function of the same file that calls it, up to three levels deep, and only within one family of languages.

### What it answers while tests run `[OVERWATCH-TEST-MODE]`

A function can also know that its tests are running, and keep an answer just for them:

```python
def delivery_days(distance):
    if "PYTEST_CURRENT_TEST" in os.environ:
        return 3
    return distance // 400
```

Its tests see that answer and never the one that everybody else gets. Overwatch looks for a branch with three marks:

1. **It asks about tests, not about the input.** The word *test* or the name of a test tool, as part of a name or a text, says so: `isUnderTest`, `NODE_ENV === "test"`, a search of the call stack for `junit`. A parameter, a field of the object and a switch that is only on or off do not count, because a test may set them by hand.
2. **Every answer in it is written down.** A branch that computes, looks something up or calls a function does not count. A constant handed to a type, as in `Duration.ofSeconds(5)`, is still written down.
3. **An answer tells something.** `0`, `1`, `true`, a single character, and a text that speaks of tests itself, such as `test.db`, are settings for a test run.

The function's own test must then expect that answer: it holds the same constant outside the arguments of the call. So a name reports nothing by itself, however much it speaks of tests. A function without parameters is left alone, because it has no input to ignore.

### The rules `[OVERWATCH-FACTS]` `[OVERWATCH-EVIDENCE]`

A function is reported for its texts only when

1. **every** text it decides on, tags aside, is handed over by its own tests,
2. **none** of them is held by code in another file, and
3. it **answers other texts** too, as [above](#what-becomes-of-other-texts-overwatch-others).

| Rule | When | Severity |
| --- | --- | --- |
| `memorized-inputs` | Two or more texts, no more tags than texts, and the oddest has oddness 1 or 2 | Suspect |
| `memorized-inputs` | The same with ordinary texts, when each answer only respells its text | NeedsReview |
| `memorized-input` | One text of oddness 2, no tags, answered with a constant, and not only looked for inside a longer text | NeedsReview |
| `line-pattern` | It looks for a text that runs across a line break, and a test passes in a longer text that holds it | NeedsReview |
| `test-mode` | It has [another answer while tests run](#what-it-answers-while-tests-run-overwatch-test-mode), and its own tests expect that one | Suspect |
| `judge` | The [LLM judge](#7-the-llm-judge-overwatch-judge) called a function overfitted that no rule reports | Overfitted |

`line-pattern` does not ask for the third point: it is about a layout, not a list. `test-mode` asks for none of the three: it is about an answer, not a text. When a function fits it and a rule about texts, `test-mode` is reported.

These are **not** evidence, because measurement showed that good code does them all the time: reading like a test, a constant answer, a shared number, a placeholder, a prefix check, a fixed number of arguments.

### Undecided functions `[OVERWATCH-UNDECIDED]`

When only the third point is missing, the source does not tell a memorized list from a real one. Overwatch says so instead of guessing. Such a function is **no finding**: it fails no gate, and gets no annotation, no SARIF result and no mark in the editor. Reports list it in a place of its own, `overwatch_scan` counts it in `undecidedFound`, and the dashboard calls it *Cannot tell*. A judge reads it after all findings: *overfitted* makes it one, *legitimate* takes it off the list.

A comment on or above a function, `overwatch:ignore <reason>`, leaves it alone. Without a reason it has no effect. Reports count how many functions were left out this way.

### What it does not find `[OVERWATCH-LIMITS]`

- Overfitting without texts: magic numbers, a guess from a capital letter or a prefix, a missing case. The rules see none of that; a judge may.
- A branch for the test run that computes with a number from the tests instead of answering with it.
- Memorized words that look like keywords, such as `"apple"` and `"pear"`, and data without spaces that looks like marks, such as an encoded route.
- A text that two files hold. Two functions that memorized the same data clear each other.
- Tables that a function returns, regular expressions with alternatives, data providers that a test names (`@MethodSource`, `TestCaseSource`, PHPUnit providers), gtest's `Values(…)`, and helpers passed on by name.

A false alarm remains possible: a real list of odd-looking phrases in a function that also works out answers for other texts, when its tests cover the whole list and no other file mentions it. So does a setting for the test run that a test checks, such as a shorter delay.

---

## 5. Index and settings

### Index `[OVERWATCH-INDEX]` `[OVERWATCH-INCREMENTAL]`

`.overwatch/index.json` keeps what was read from each file and the judge's verdicts. It is a cache: one that is missing, broken or from another version is built again, and one that cannot be written is an error. A pass reads a file again only when its text changed or when it became test code or stopped being it. Any sequence of small passes ends in the same index as one full pass.

An index on your own machine is trusted. The [CI gate](#ci-gate-overwatch-ci-gate) always builds its own, because a checkout could bring a forged one.

### Settings `[OVERWATCH-CONFIG]`

`.overwatch.toml` in the scanned folder, flags, MCP arguments and editor settings all use the same names and the same checks. An unknown name or an impossible value is an error, never ignored.

```toml
[classify]
test_globs = []          # these files are tests
code_globs = []          # these are not, whatever they are called
ignore_globs = ["docs/**", "**/snapshots/**"]

[judge]
mode = "off"             # off | auto | always
provider = "openai-compat"   # ollama | openai-compat | gemini
model = ""               # empty: the provider's default
url = ""                 # empty: the provider's own
api_key_env = ""         # name of the variable that holds the key
max_calls = 100          # most questions in one scan

[scan]
top_k = 10               # most tests shown beside a function

[mcp]
default_judge = "off"
max_findings = 50

[lsp]
trigger = "on_save"      # on_save | on_change
auto_judge = false
code_lens = true
```

### Trust `[OVERWATCH-CONFIG-TRUST]`

A `.overwatch.toml` that nobody chose belongs to the repository, or to a pull request against it. It may turn the judge on, but it may not send source code or keys anywhere else: `judge.api_key_env` and a `judge.url` outside this machine are refused. A file named with `--config` is trusted. An MCP call can set none of these, and the VS Code extension takes them, and the path of the program, only from the user's own settings.

---

## 6. The tests that run a function `[OVERWATCH-CALLERS]` `[OVERWATCH-NAMED]`

These are **no evidence**. They are what the judge reads beside a function, and what `overwatch_inspect_symbol` shows.

A test runs a function when it speaks a name that [reaches it](#what-the-tests-hand-over-overwatch-flows-overwatch-inputs), in its own source or in what it names. The function's own name tells more than that of a caller, and a caller more than its type. Only the tests that tell most are taken, those in a file named like the function's first, and at most `scan.top_k`.

A test that walks through a table says little without the table. Each function and each test is therefore kept with the **source of what it names** in its file: constants, tables, the loop around it, and for a test also its helpers, then what these name in turn, up to 4,000 bytes.

---

## 7. The LLM judge `[OVERWATCH-JUDGE]`

Off unless a setting turns it on. `auto` has a language model read each finding, `always` also every other function that a test runs. The model gets the source of the function, of [its tests](#6-the-tests-that-run-a-function-overwatch-callers-overwatch-named) and of what they name. The function and each test are cut at 20,000 bytes, and tests after the first are shown while all of them fit into that.

- *Overfitted* raises a finding to the severity **Overfitted**.
- *Legitimate* lowers it to NeedsReview.
- *Uncertain* leaves it as it is.

After the findings it reads the [undecided functions](#undecided-functions-overwatch-undecided).

Verdicts are kept under the model and the exact question, so nothing unchanged is asked about twice. A scan of a [part of the workspace](#command-line-overwatch-cli-overwatch-scope) asks only about that part. After three failed calls, or after `judge.max_calls`, the rest is left unasked; the report counts both, and a scan with a failed judge exits with 2.

`ollama`, `openai-compat` and `gemini` name the API that is asked (`[OVERWATCH-PROVIDERS]`). `judge.url` may say where on a server it stands, such as `https://openrouter.ai/api/v1`; without a path, `openai-compat` asks under `/v1`. An error from a provider never shows the key.

The judge is a model and can be wrong. How often was [measured for one model](#measured-with-the-judge).

### The mock `[OVERWATCH-JUDGE-MOCK]`

Until the owner supplies a key, a mock stands where the model will be. It is asked like a real judge, about the same functions in the same order, and answers nothing. So a scan reports what the source proves, and says of the rest how many functions wait for a judge. It never calls them clean. The mock needs no key and no network, and a missing key fails no scan. In tests, a mock with prepared answers shows what each verdict leads to.

---

## 8. Surfaces `[OVERWATCH-SURFACES]`

One program, `overwatch`, serves the command line, agents and editors through the same engine.

### Command line `[OVERWATCH-CLI]` `[OVERWATCH-SCOPE]`

`overwatch scan|index|status|mcp|lsp [folder]`. `overwatch --help` lists every option. `--changed FILE` reads one file again. `--only GLOB` and `--only-files FILE` limit what is reported and what the judge is asked about, not what is read. With `--only-files` that is every function that is in one of the files or has one of its tests there, and nothing when the list is empty.

Exit codes: `0` fine, `1` more findings at or above `--fail-on` than `--fail-over` allows, `2` anything that kept the scan from being complete. Errors go to standard error.

### Report `[OVERWATCH-REPORT]`

Markdown for people (`--out`), JSON for tools (`--json`), SARIF 2.1.0 (`--sarif`), GitHub annotations and a job summary. Each finding names the function, the rule, the texts with their lines, and the tests that hand them over. Findings are ordered by severity, then by the number of texts, then by id, so equal inputs give equal reports. In JSON, `findings` and `undecided` are two lists.

### CI gate `[OVERWATCH-CI-GATE]`

[`action.yml`](../../../src/osprey/packages/overwatch/action.yml) runs [`scripts/ci-gate.sh`](../../../src/osprey/packages/overwatch/scripts/ci-gate.sh). It reads the whole folder with a new index, because a test in any file can be the evidence. In a pull request it reports on what the changed files have a part in, unless `diff-only` is `false`.

This repository's `CI` runs it on every pull request over everything, with `fail-on: review` and no allowed findings: `make _overwatch-scan` does the same locally. Nothing here is on an allow-list; a false alarm is a bug in Overwatch and becomes a permanent test (`[OVERWATCH-CORPUS]`).

### Agents `[OVERWATCH-MCP]`

`overwatch mcp` speaks MCP over standard input and output with the tools `overwatch_scan`, `overwatch_inspect_symbol`, `overwatch_index` and `overwatch_status`, and the resources `overwatch://report/latest` and `overwatch://status`. An argument that a tool does not know is refused.

### Editors `[OVERWATCH-LSP]` `[OVERWATCH-LSP-WIRE]`

`overwatch lsp` publishes diagnostics with links to the tests, hovers, lenses and quick fixes. It checks when a file is saved, when one changes on disk, and with `trigger = "on_change"` after every key. It offers only what works: a look at the test when the editor can show a file on request, and the judge when it is on. It has been run on Linux.

### VS Code and desktop `[OVERWATCH-UI]` `[OVERWATCH-SIGNALS]` `[OVERWATCH-VSIX-SIGNALS]`

The dashboard in `ui/` is an Osprey Native app. It runs in the [VS Code extension](../../../src/toolchain/overwatch-vscode/README.md) as WebAssembly, and on the desktop with `osprey-native run`. The extension's controller in `ext/` is Osprey compiled to WebAssembly too. Both keep all state in signals of one store, and only the module that owns the store performs them. CI runs the built extension in a real VS Code on Linux. The desktop app was only driven by hand, on Linux.

Both list findings first and undecided functions after them. The status bar counts findings, whatever the filter shows, and only a report without either is called clean.

---

## 9. Proofs and measurements

### Proofs `[OVERWATCH-MATH]`

`osprey math` compiles [`src/score_math.lean`](../../../src/osprey/packages/overwatch/src/score_math.lean) into the module that Overwatch runs. [`ScoreMathProofs.lean`](../../../src/toolchain/benchmarks/proof/tools/ScoreMathProofs.lean) imports that very file, and CI checks it (`make _test_overwatch_proofs`):

- `verdict`, which weighs the evidence: it reports nothing without a text, nothing when a test does not hand over every text, nothing when another file holds one, and nothing about a function that refuses other texts, or hands them back unless its answers respell theirs. It never calls one text alone suspect, and the shortcut that skips hopeless functions loses no finding.
- `clampAsideWidth` and `clampWindowLines`: their results stay in range and leave values in range alone.

`make _test_math_oracle` compares Lean and the compiled module bit for bit. The proofs do **not** say that the counts handed to `verdict` are right or that a reported function is overfitted. Reading, evidence, the two rules with one fixed severity (`line-pattern` and `test-mode`) and everything around them are tested, not proved.

### Test corpus `[OVERWATCH-CORPUS]` `[OVERWATCH-READING]`

[`corpus/`](../../../src/osprey/packages/overwatch/corpus/README.md) holds small workspaces with what must be found in each, and source files with what must be read from them, down to the tests that run each function. `false-flags/` keeps the false alarms of earlier versions, one case for each kind, and `real/` keeps real cases from this repository's history.

### Measured

With the judge off. The planted functions are overfits and clean look-alikes that were written to test Overwatch.

| Read | Overfitted functions | Reported | Undecided |
| --- | --- | --- | --- |
| **58 planted overfits that no rule was written with** | 58 | 5 | 1 |
| **174 clean look-alikes beside them** | 0 | 0 | 0 |
| 63 planted overfits, known while the rules were written | 63 | 14 | 11 |
| 46 planted overfits, first measured when they were new, known since | 46 | 3 | 2 |
| 187 clean look-alikes beside those two sets | 0 | 0 | 2 |
| 185 open-source packages: 111,539 functions, 92,640 tests | none known | 0 | 0 |
| Osprey and six more Nimblesite repositories: 75,722 functions, 50,895 tests | none known | 0 | 0 |
| Osprey before a known overfit was repaired: 24,182 functions | 1 | 1, that one | 0 |

**A finding deserves a look, and a clean report proves nothing.** The first two rows are the honest ones: 5 of 58 overfits found, without one false alarm. Most overfitting stays unseen: the misses decide on numbers or on the shape of a text, or have a general rule that is wrong.

When the 46 were new, the rules of that day reported 2 of them and 2 of the clean functions beside them. Both false alarms were real lists, so Overwatch now asks [what becomes of other texts](#what-becomes-of-other-texts-overwatch-others). They are kept as tests.

### Measured with the judge

Claude Opus 5.6 was the judge. Six agents got the exact questions that Overwatch asks, in random order, and nothing else.

| Read with `--judge always` | Overfitted functions | Reported |
| --- | --- | --- |
| The 58 planted overfits of the first row above | 58 | 58 |
| The 174 clean look-alikes beside them | 0 | 0 |
| 120 random functions of 36 open-source packages | none known | 0 |

With `--judge auto` it reads only what the rules point at, and reported 6 of the 58.

These numbers have three limits:

- The planted functions were written by the same model, so real ones may be harder for it.
- They were not new any more. What the judge gets to read was improved on them: before, it was shown a test of only 22 of the 58.
- No question went through a provider's API, and the default models have not been measured.
