# Overwatch (`@osprey/overwatch`)

**Overwatch finds code that only works for its own tests.** It reads what a function decides on and what its tests pass in, and reports a function that knows nothing else.

```
$ overwatch scan .
…
- **Functions:** 1, and 1 tests
- **Findings:** 1

| Severity | Function | Why | Tests |
| --- | --- | --- | --- |
| Suspect | `src/shop.py:1` `slug` | Every text `slug` decides on is one its own tests pass in: `Hello, big wide World`, `Crème brûlée (2 pcs)`. Work the answer out from the input, and test it with texts the code does not name. | `tests/test_shop.py:3` `test_slug` |
```

It also reports a function that has another answer while its tests run, when they expect that one.

A function that refuses every text it does not know may hold a real list. Overwatch lists it as undecided and fails no gate for it.

How it decides, what it misses and how it was measured: [spec](../../../../docs/specs/tooling/Overwatch.md). What is next: [plan](../../../../docs/plans/tooling/overwatch.md). The languages it reads: [`src/classify.ospml`](src/classify.ospml).

## Use it

```bash
osprey src/osprey/packages/overwatch --compile --memory=arc -o target/overwatch
target/overwatch scan .                             # a report for people
target/overwatch scan . --json report.json          # one for tools
target/overwatch scan . --fail-on review            # exit 1 when anything is found
target/overwatch --help                             # every option
```

A scan needs no network, key or compiler. To leave one function alone, write why above it: `// overwatch:ignore this table is the file format`.

## In CI

```yaml
- uses: actions/checkout@v4
  with:
    fetch-depth: 0
- uses: ./src/osprey/packages/overwatch
  with:
    binary: target/overwatch
    fail-on: review          # overfitted | suspect | review | none
```

In a pull request it reads the whole repository and reports on what the changed files have a part in. [`action.yml`](action.yml) lists the inputs. By hand: `OVERWATCH_BIN=target/overwatch scripts/ci-gate.sh`.

## With AI agents and editors

- **MCP:** `overwatch mcp <folder>` gives an agent the tools `overwatch_scan` and `overwatch_inspect_symbol`, among others.
- **LSP:** `overwatch lsp <folder>` shows findings in any editor that speaks the protocol.
- **VS Code:** the [extension](../../../toolchain/overwatch-vscode/README.md) has both, and a dashboard.
- **Desktop:** the same dashboard as an app, with the launcher of [Osprey Native](https://ospreynative.dev/). It was tried on Linux only.

```sh
cd src/osprey/packages/overwatch/ui
osprey-native run -- --bin /path/to/overwatch --root /path/to/your/code
```

## The judge

A language model can review what the rules report (`--judge auto`), or also read every other function beside the tests that run it (`--judge always`). It is off until you turn it on, because it sends source code to the provider you choose. How often it is right was [measured for Claude Opus 5.6](../../../../docs/plans/tooling/overwatch.md#measured-before-the-structure) only, not for the default models.

To ask Claude, use Anthropic's [OpenAI-compatible address](https://platform.claude.com/docs/en/cli-sdks-libraries/libraries/openai-sdk). Overwatch has not been run against it yet.

```toml
[judge]
mode = "always"
provider = "openai-compat"
url = "https://api.anthropic.com/v1"
model = "claude-opus-5-6"
api_key_env = "ANTHROPIC_API_KEY"
```

Write this into a file that you name with `--config`: a repository's own settings may not send source code to another machine.

## Work on it

| Folder | Holds |
| --- | --- |
| `src/`, `cli/` | The engine and the program |
| `corpus/` | [Fixtures](corpus/README.md): what must be found, what must not, and what must be read |
| `tests/` | The tests, which run every fixture |
| `ui/`, `ext/` | The dashboard, and the controller of the VS Code extension |

`make _overwatch` builds the program and runs all suites under both memory managers, `make _overwatch-scan` scans this repository, and `make _test_overwatch_proofs` checks the proofs about [`src/score_math.lean`](src/score_math.lean).
