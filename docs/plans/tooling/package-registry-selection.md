# Package registry selection in the editor

**Open issues:** [#1027](https://github.com/Nimblesite/osprey/issues/1027) an installed `osprey-pkg` is not found · [#479](https://github.com/Nimblesite/osprey/issues/479) package manager panel unusable in Perception · [#601](https://github.com/Nimblesite/osprey/issues/601) the package manager button always fails in the released extension

The official registry (`https://packages-api.ospreylang.dev`) is the default of `osprey.packages.registry` ([EDITOR-PACKAGE-REGISTRY-DEFAULT], shipped), and each setting level overrides the one below it. What remains is showing the chosen registry, stacking registries by scope and making every `osprey-pkg` call use the resolved origin.

Tick an item only when its real-editor E2E test passes (`OSPREY_TEST_GREP='package registry setting' npm test` in `src/toolchain/vscode-extension`). Expand `test/suite/package-workspace-folders.test.ts` and `test/suite/local-registry.test.ts`; add no new test file.

## 0. The installed client is found [EDITOR-PACKAGE-CLIENT-FOUND]

- [x] [#1027](https://github.com/Nimblesite/osprey/issues/1027): after the setting, the bundled file and PATH, every `osprey-pkg` call looks in Homebrew's and Scoop's folders, through one lookup shared with `lldb-dap` in `debug-config.ts`. Test: with PATH `/usr/bin:/bin:/usr/sbin:/sbin` and the client only in a Homebrew folder, Dependencies lists the packages; the setting and PATH still win; with no client the message names the places searched (`baa729bcd`).

## 1. Override levels [EDITOR-PACKAGE-REGISTRY-OVERRIDE]

- [ ] The Manage Packages header shows the registry's level beside its origin. The origin is shown today; the header is drawn by the registry editor in [osprey-packages](https://github.com/Nimblesite/osprey-packages) (`src/manager/web/editor`), so that app takes the level as its third launch argument first, then the extension passes it ([REPO-SPLIT]).

## 2. Stacked registries [EDITOR-PACKAGE-REGISTRY-STACK]

- [ ] Declare the `osprey.packages.registries` entry type (`{ origin, scopes }`) in typeDiagram and generate the TypeScript from it.
- [ ] Routing: each scope goes to the first entry that lists it, else the `"*"` entry, else the official registry, unless `osprey.packages.official` is `false`.
- [ ] A miss is an error that names the registry. Nothing falls through to another entry. Test this with two loopback registries that hold the same package name.
- [ ] A duplicate scope at one level is reported against both entries.
- [ ] Publishing asks for one explicit origin.

## 3. Editor and CLI agree [EDITOR-PACKAGE-REGISTRY-CLI]

- [ ] Every `osprey-pkg` call the extension makes passes `--registry` with the resolved origin for its scope. Test: the spawned arguments for add, update, audit and fetch.
- [ ] Lock-file origin pinning and the `osprey.toml` `[registries]` table are specified and built in [osprey-packages](https://github.com/Nimblesite/osprey-packages), first on its `main` ([REPO-SPLIT]). Then the extension reads the same table, and a test shows the editor and `osprey-pkg lock` resolve the same origin for every scope.
