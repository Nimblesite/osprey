# Fixtures

Each file is a small workspace, with what a scan has to say about it. The tests in [`../tests`](../tests) run all of them ([OVERWATCH-CORPUS], [OVERWATCH-READING]).

| Folder | Holds |
| --- | --- |
| `rules/` | One file for each rule, and one for inputs that a function tidies first, with the limits on both sides |
| `others/` | What becomes of a text that a function does not know, in every language ([OVERWATCH-OTHERS]) |
| `languages/` | An overfit, a list that may be real, and an honest function in more languages |
| `planted/` | Overfitted functions and clean look-alikes |
| `real/` | Functions from this repository's history, before and after they were fixed |
| `false-flags/` | False alarms of earlier versions, one case for each kind. A new one goes here first |
| `reading/` | Tricky source files, with everything that must be read from them |
| `callers/` | Functions with the tests that run them ([OVERWATCH-CALLERS], [OVERWATCH-NAMED]) |

## Format

The first line says what the workspace is about. Claims follow, then the files.

```
A function that decides on one text.

flag NeedsReview src/one.py seconds_of
    exactly the text of its test is answered with a constant
clean src/one.py hours_of
    decides on a name too

=== src/one.py
def seconds_of(clock):
    …
=== tests/test_one.py
    …
```

- `flag SEVERITY path function`: must be reported, with this severity.
- `undecided path function`: must be listed as one that the source does not tell enough about, and must not be reported.
- `clean path function`: is not overfitted and must not be listed at all.
- `miss path function`: is overfitted, and the rules do not see it. The test fails when that changes, so the claim gets corrected.
- `test path name`: must be read as a test.

The scan must list the flagged and the undecided functions and nothing else, and every function that a claim names must be found. In `reading/`, the head of a file lists everything that must be read from it: each function and test with its lines, the texts it decides on, and what the tests hand over. In `callers/`, it lists the tests that run each function, in their order, and the lines of its file that each function or test names.
