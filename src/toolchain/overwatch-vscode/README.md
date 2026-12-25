# Overwatch for VS Code

**Overwatch finds code that only works for its own tests.** It reads what a function decides on and what its tests pass in, and reports a function that knows nothing else.

- **In the editor:** each finding on its line, with the reason and a link to the test that shows it.
- **Findings view:** every finding of the folder, and after them the functions that Overwatch cannot tell about. Click one to open it.
- **Dashboard** (`Overwatch: Open Dashboard`): each function beside its test, with the texts they share.
- **Brief for an AI agent:** copy a finding with all it takes to fix it.
- **MCP server** (`Overwatch: Add MCP Server to This Folder`): agents can scan before they hand work back.

It checks when you save, and when a file changes on disk. A scan stays on your machine.

`Overwatch: Choose Judge` turns on a language model that reviews findings. That sends the source of the function and of its tests to the provider you choose.

[How it decides and what it misses](../../../docs/specs/tooling/Overwatch.md) · [Languages](../../osprey/packages/overwatch/src/classify.ospml)

## Build and test

```bash
cd src/toolchain/overwatch-vscode
npm ci
OSPREY=/path/to/osprey npm run build     # a released compiler, which brings the WebAssembly runtime
npm test                                 # with a stand-in for the editor, then in a real VS Code, which needs a display
npm run package                          # target/overwatch-<platform>.vsix, with the program for this machine
```

The dashboard and the controller are Osprey compiled to WebAssembly ([`ui/`](../../osprey/packages/overwatch/ui), [`ext/`](../../osprey/packages/overwatch/ext)). The TypeScript here only talks to VS Code.
