# Fixtures

Each file is a small workspace, with what a scan has to say about it. The tests in [`../tests`](../tests) run all of them ([OVERWATCH-FIXTURES], [OVERWATCH-READING]).

| Folder | Holds |
| --- | --- |
| `rules/` | One file for each rule, and one for inputs that a function tidies first, with the limits on both sides |
| `proofs/` | A function that memorises its tests in each of twelve languages, beside functions that look like one and must stay hints ([OVERWATCH-PROOF]) |
| `worked/` | Functions in fourteen languages, plain ones and ones written to mislead, with what each answers for a text ([OVERWATCH-TREE]) |
| `closed/` | Tests that write down all they hand over, and tests that do not |
| `others/` | What becomes of a text that a function does not know, in every language ([OVERWATCH-OTHERS]) |
| `languages/` | An overfit, a list that may be real, and an honest function in more languages |
| `planted/` | Overfitted functions and clean look-alikes |
| `real/` | Functions from this repository's history, before and after they were fixed |
| `false-flags/` | False alarms of earlier versions, one case for each kind. A new one goes here first |
| `reading/` | Tricky source files, with everything that must be read from them |
| `named/` | The lines of its file that each function or test names ([OVERWATCH-NAMED]) |
| `nearest/` | Tests that are about a function without naming it, against others that only share its words ([OVERWATCH-EMBED]) |

## Format

The first line says what the workspace is about. Claims follow, then the files.

```
A function that decides on one text.

hint src/one.py seconds_of
    exactly the text of its test is answered with a constant
clean src/one.py hours_of
    decides on a name too

=== src/one.py
def seconds_of(clock):
    …
=== tests/test_one.py
    …
```

- `proof path function`: is overfitted, and the source shows it. It has to be reported without a judge.
- `hint path function`: is overfitted, and a rule has to point at it.
- `unseen path function`: is overfitted, and no rule sees it. Only the judge can find it. The test fails when that changes, so the claim gets corrected.
- `unclear path function`: a rule has to point at it, and it may be right.
- `clean path function`: is not overfitted, and no rule may point at it.
- `test path name`: must be read as a test.

**Every fixture is scanned twice.** Without a judge only the functions that are `proof` may be reported, and exactly the functions that are `hint` or `unclear` have to be listed as undecided. With a judge that knows the claims, every overfit has to be reported and nothing else. That shows that each function reaches the judge. It says nothing about how well a real model judges.

The heads in `reading/`, `named/` and `nearest/` list what has to be read, named or near, line by line.

A head in `worked/` starts with the texts to try, as a JSON list after `given`. Each function follows with its answer for each text, and after `without its branches` what its other code would answer. A function with no line is not read at all, which is the safe answer for code the tree cannot follow:

```
given ["A B", "zz"]
labelOf (code)
    code = "A B": "x", without its branches "[A B]"
    code = "zz": "[zz]"
viaCall (code)
    is not read
```

A head in `closed/` names each test, says whether it is closed, and lists every text written in it.

## The recorded vectors

[`vectors.txt`](vectors.txt) holds what the embedding model said about every function and test in these files, so the tests need no model and give the same answer everywhere. A text without a recorded vector fails its test. After adding or changing one, record it with a model on this machine:

```sh
ollama pull embeddinggemma:300m-qat-q4_0
OVERWATCH_RECORD=http://127.0.0.1:11434 osprey test ../tests --memory=gc
```

That asks only for what is missing. When the model or `embed.bytes` changes, delete the file first and record all of it.
