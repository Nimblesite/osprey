# Package registry selection in the editor

The VS Code extension defaults `osprey.packages.registry` to `http://127.0.0.1:8787`. Tapping a package's Manage Packages icon in the Osprey Debug module explorer therefore asks to start a local registry, instead of opening the official one. This plan makes the official registry the default, then builds the override levels and stacked registries of [EDITOR-PACKAGE-REGISTRY](../specs/tooling/EditorIntegration.md#package-registry-selection-editor-package-registry).

Tick an item only when its real-editor E2E test passes (`OSPREY_TEST_GREP='package registry setting' npm test` in `src/toolchain/vscode-extension`). Expand `test/suite/package-workspace-folders.test.ts` and `test/suite/local-registry.test.ts`; add no new test file.

## 1. The official default (the bug) [EDITOR-PACKAGE-REGISTRY-DEFAULT]

- [ ] Failing test first: an untouched setting's `defaultValue` and a cleared setting's resolved registry are both `https://packages-api.ospreylang.dev`. A cleared setting opens Manage Packages with no local-registry prompt. Written in `package-workspace-folders.test.ts`; not yet run red.
- [ ] `package.json`: the `osprey.packages.registry` default becomes `https://packages-api.ospreylang.dev`, matching `osprey-pkg`'s `defaultRegistry`.
- [ ] `client/src/local-registry.ts`: `registryFor` falls back to the official origin. The local origin stays only as the remedy that the Start Local Registry command names.
- [ ] `local-registry.test.ts`: the start prompt appears only for a loopback origin the user configured, never for the default.
- [ ] One constant for the official origin, shared by the setting test, the resolver and the docs page (`src/toolchain/website/src/docs/packages-in-vscode.md`), so they cannot drift.

## 2. Override levels [EDITOR-PACKAGE-REGISTRY-OVERRIDE]

- [ ] The resolver returns the origin and the level that chose it (`workspaceFolderValue`, `workspaceValue`, `globalValue`, default), from `inspect`.
- [ ] Tests: each level wins over the one below it. In the two-project fixture, a folder override changes only that project.
- [ ] An invalid value at each level is refused with a message naming the level. There is no fallback.
- [ ] The Manage Packages header shows the registry and its level.

## 3. Stacked registries [EDITOR-PACKAGE-REGISTRY-STACK]

- [ ] Declare the `osprey.packages.registries` entry type (`{ origin, scopes }`) in typeDiagram and generate the TypeScript from it.
- [ ] Routing: each scope goes to the first entry that lists it, else the `"*"` entry, else the official registry, unless `osprey.packages.official` is `false`.
- [ ] A miss is an error that names the registry. Nothing falls through to another entry. Test this with two loopback registries that hold the same package name.
- [ ] A duplicate scope at one level is reported against both entries.
- [ ] Publishing asks for one explicit origin.

## 4. Editor and CLI agree [EDITOR-PACKAGE-REGISTRY-CLI]

- [ ] Every `osprey-pkg` call the extension makes passes `--registry` with the resolved origin for its scope. Test: the spawned arguments for add, update, audit and fetch.
- [ ] Lock-file origin pinning and the `osprey.toml` `[registries]` table are specified and built in [osprey-packages](https://github.com/Nimblesite/osprey-packages), first on its `main` ([REPO-SPLIT]). Then the extension reads the same table, and a test shows the editor and `osprey-pkg lock` resolve the same origin for every scope.
