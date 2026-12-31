# Overwatch (`@osprey/overwatch`)

> 🛑 **BROKEN. Don't trust its results.** Overwatch flags clean functions. In this repository it raised seven false alarms, and four of them stand: `Mcp.run`, `refused`, `describe_reason` and `attach` ([#958](https://github.com/Nimblesite/osprey/issues/958)). It is out of CI until that is fixed.

**Overwatch finds code that only works for its own tests.** It asks an embedding model what every function and every test means, picks the tests that are near enough to each function, notes what the source gives away, and asks a judge about every function. **Without a judge it reports nothing**, and lists the functions that deserve a look.

It only detects and reports. It never changes the code it checks, and a person decides what to do about a report.

```
$ overwatch scan .
# Overwatch report

- **Folder:** `.`
- **Files:** 2, 2 of them read anew
- **Functions:** 2, and 2 tests
- **Where they ended:** 0 reported, 1 undecided, 0 cleared by the judge, 0 without a test, 1 waiting for a judge, 0 left alone by their author
- **Judge:** none, so nobody decides

Nothing is reported, but nobody has decided about 2 of the functions. Any of them may still be overfitted.

Nobody has decided about these functions. The source gives a reason to look at them, and proves nothing:

- `src/shop.py:1` `slug`: `slug` has an answer of its own for `Hello, big wide World`, `Crème brûlée (2 pcs)`, and its nearest tests pass in every one of these. All other texts come back as they are, or tidied. These may be real exceptions, or learned from the tests.
```

How it decides, how accurate it has to be and what it does not find: [spec](../../../../docs/specs/tooling/Overwatch.md). What is being built: [plan](../../../../docs/plans/tooling/overwatch.md). The languages it reads: [`src/classify.ospml`](src/classify.ospml).

## What the source shows by itself

Hints, and no verdict. A function gets one when

- it has an answer of its own for every text that its nearest tests pass in, no other file holds these texts, and it answers all other texts too, or
- it answers with a constant on a branch that does not ask about its input, and one of its nearest tests expects that constant.

```ts
export function greetingFor(name: string): string {
  if (name === "Dr. Ada Park") return "Good evening, Doctor.";
  if (name === "Capt. Lee Wong") return "Welcome aboard, Captain.";
  return "Hello, " + name + "!";
}
```

That is overfitted if everybody should be greeted alike. A function that knows that the plural of `ox` is `oxen` has the same shape and is right. No source says which of the two it is, so Overwatch lists the function and leaves the verdict to a judge or to you. What a text looks like and what anything is called plays no part. The conditions: [the rules](../../../../docs/specs/tooling/Overwatch.md#the-rules-overwatch-facts-overwatch-evidence).

## Use it

The embedding model runs on your machine. Install [Ollama](https://ollama.com) and run `ollama pull embeddinggemma:300m-qat-q4_0` once.

```bash
osprey src/osprey/packages/overwatch --compile --memory=arc -o target/overwatch
target/overwatch scan .                             # a report for people
target/overwatch scan . --json report.json          # one for tools
target/overwatch scan . --fail-on undecided         # exit 1 when a function is reported or undecided
target/overwatch knobs                              # every number that can be turned, and what it does
target/overwatch --help                             # every option
```

The model reads every function and every test once, so the first scan of a large folder takes long. After that only what changed is read. `overwatch index` does this step alone, and `--part K/N` shares it among several machines.

Overwatch keeps its index, the vectors and the judge's verdicts in the folder `.overwatch` of the scanned folder, or in the one that `--keep` names. That folder tells git to leave it alone.

To have one function left alone, write why above it: `// overwatch:ignore this table is the file format`.

## In CI

```yaml
- uses: actions/checkout@v4
  with:
    fetch-depth: 0
- uses: ./src/osprey/packages/overwatch
  with:
    binary: target/overwatch
    embedder: "true"         # starts the embedding model on a Linux runner
    fail-on: undecided       # the default. `overwatch --help` lists the other levels
```

In a pull request it reads the whole repository and reports on what the changed files have a part in. It changes no file of the checkout. What it keeps stands in a folder outside of the checkout, because vectors or verdicts that a pull request brings along could hide a function. A cache step can carry that folder from run to run. [`action.yml`](action.yml) lists the inputs and outputs. By hand: `OVERWATCH_BIN=target/overwatch scripts/ci-gate.sh`.

## With AI agents and editors

- **MCP:** `overwatch mcp <folder>` gives an agent the tools `overwatch_scan` and `overwatch_inspect_symbol`, among others.
- **LSP:** `overwatch lsp <folder>` shows what is listed in any editor that speaks the protocol.
- **VS Code:** the [extension](../../../toolchain/overwatch-vscode/README.md) has both, and a dashboard.
- **Desktop:** the same dashboard as an app, with the launcher of [Osprey Native](https://ospreynative.dev/). It was tried on Linux only.

```sh
cd src/osprey/packages/overwatch/ui
osprey-native run -- --bin /path/to/overwatch --root /path/to/your/code
```

## The judge

A language model that you name decides about every function that has a test near enough. No judge is named until you name one, because it is sent source code. Without one, a scan lists the functions that the source gives a hint about as undecided, and calls none of the others clean.

A small model on your own machine is not good enough: `gemma4:e4b` called two of four clean functions of this repository overfitted ([measured](../../../../docs/plans/tooling/overwatch.md#a-local-judge)). A strong one has not been measured for the question it is asked now. An [earlier measurement](../../../../docs/plans/tooling/overwatch.md#measured-before-the-structure) was made with Claude Opus 5.6 and another question.

To ask Claude, use Anthropic's [OpenAI-compatible address](https://platform.claude.com/docs/en/cli-sdks-libraries/libraries/openai-sdk). Overwatch has not been run against it yet.

```toml
[judge]
provider = "openai-compat"
url = "https://api.anthropic.com/v1"
model = "claude-opus-5-6"
api_key_env = "ANTHROPIC_API_KEY"
```

Write this into a file that you name with `--config`: a repository's own settings may not send source code to another machine.

## Work on it

- 🧠 Vectors come from an embedding model. ❌ Count or hash words ([OVERWATCH-EMBED](../../../../docs/specs/tooling/Overwatch.md#embed-overwatch-embed))
- ❌ Look for a function's tests by name, calls or callers, even as a fallback. Delete code that does ([OVERWATCH-NO-NAME-LOOKUP](../../../../docs/specs/tooling/Overwatch.md#never-by-name-overwatch-no-name-lookup))
- 📏 At most one false report for every ten correct ones, counted on real repositories, never on code written to test it ([OVERWATCH-ACCURACY](../../../../docs/specs/tooling/Overwatch.md#2-how-accurate-it-has-to-be-overwatch-accuracy))
- 🚧 While it is broken, ❌ tell it to ignore a function of this repository

| Folder | Holds |
| --- | --- |
| `src/`, `cli/` | The engine and the program |
| `fixtures/` | [Fixtures](fixtures/README.md): small workspaces with what must be listed in each, what must not, and what must be read. They are Overwatch's own tests and say nothing about how accurate it is |
| `tests/` | The tests, which run every fixture |
| `ui/`, `ext/` | The dashboard, and the controller of the VS Code extension |
| `scripts/` | The CI gate, and the embedding model for a machine without one |

`make _overwatch` builds the program and runs all suites under both memory managers, `make _overwatch-scan` scans this repository, and `make _test_overwatch_proofs` checks the explanatory theorems about [`src/score_math.lean`](src/score_math.lean).
