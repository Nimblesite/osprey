# Overwatch for VS Code

**Overwatch finds code that only works for its own tests.** It sets each function beside the tests nearest to it in meaning, and a judge reads them.

## Before you start

An embedding model compares functions and tests by what they mean. Overwatch has no other way to do that, so it needs one. It runs on your machine:

1. Install [Ollama](https://ollama.com).
2. Run `ollama pull embeddinggemma:300m-qat-q4_0` (239 MB).

The first scan of a folder embeds every function and test. That takes about a minute for 600 of them on four cores, and the status bar says how far it is. Later scans embed only what changed.

## What you get

- **In the editor:** each function that a judge calls overfitted, or that a rule points at, on its line, with the reason and a link to its nearest test.
- **Findings view:** the reported functions first, then those that nobody has decided about. Click one to open it.
- **Dashboard** (`Overwatch: Open Dashboard`): each function beside its nearest tests, with the texts they share.
- **Brief for an AI agent:** copy a function with all it takes to repair it.
- **MCP server** (`Overwatch: Add MCP Server to This Folder`): agents can scan before they hand work back.

It checks when you save, and when a file changes on disk.

## The judge

`Overwatch: Choose Judge` picks the language model that reads each function beside its nearest tests. Until you pick one, nobody decides, so **nothing is reported and nothing is called clean**: a function that a rule points at is listed as undecided, and all others wait.

With Ollama as the judge, everything stays on your machine. OpenAI and Google Gemini get the source of each function and of its nearest tests.

[How it decides and what it misses](../../../docs/specs/tooling/Overwatch.md) · [Languages](../../osprey/packages/overwatch/src/classify.ospml)

## Build and test

```bash
cd src/toolchain/overwatch-vscode
npm ci
OSPREY=/path/to/osprey npm run build     # a released compiler, which brings the WebAssembly runtime
npm test                                 # with a stand-in for the editor, then in a real VS Code, which needs a display
npm run package                          # target/overwatch-<platform>.vsix, with the program for this machine
```

The tests need no embedding model: they use texts whose vectors are recorded in [`fixtures/vectors.txt`](../../osprey/packages/overwatch/fixtures/vectors.txt).

The dashboard and the controller are Osprey compiled to WebAssembly ([`ui/`](../../osprey/packages/overwatch/ui), [`ext/`](../../osprey/packages/overwatch/ext)). The TypeScript here only talks to VS Code.
