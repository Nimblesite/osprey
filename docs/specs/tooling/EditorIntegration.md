🚨 **[INVARIANT: WHAT MAKES A PROOF REAL](ProofGuard.md#-invariant-what-makes-a-proof-real-)** 🚨

# Editor integration and distribution

The corresponding LanguageServerAndEditors contract is [here](0020-LanguageServerAndEditors.md).

## Editor integrations

The VS Code integration is a thin client over `[LSP-TRANSPORT]`.

### VS Code `[EDITOR-VSCODE]`

- Extension id `nimblesite.osprey`; client in
  [`src/toolchain/vscode-extension/client/src/extension.ts`](../../../src/toolchain/vscode-extension/client/src/extension.ts)
  spawns `osprey lsp` over stdio.
- Packaged as a **per-platform VSIX** (`darwin-arm64`, `linux-x64`,
  `win32-x64`). Each VSIX **bundles** a version-matched `osprey` binary + runtime
  libs + a stamped `shipwright.json`, verified present inside the package at build
  time.
- Client resolves the server command in priority order: user setting
  (`osprey.server.compilerPath`) → bundled binary → `PATH` (per the Shipwright
  `sources` list in [`shipwright.json`](../../../.github/shipwright.json)).
- The extension's native DAP integration is specified in
  [Debugger](0021-Debugger.md); it is separate from the LSP request path.
- Marketplace publication uses **OIDC** (no PAT) — see `[EDITOR-VERSIONING]` and
  the [release workflow](../../../.github/workflows/release.yml). Open VSX
  publication uses the same VSIX artifacts and an independent optional-token
  job, so either registry can succeed alone.

#### Replacing the bundled compiler `[EDITOR-VSIX-BUNDLE-REPLACE]`

`make _vsix_bundle` copies the built compiler to a new file and renames it over `bin/<platform>/osprey`. It never writes into the existing file, because an editor may be running that file as its language server: writing into a running program gets every later reader of it killed on macOS ("Code Signature Invalid") and is refused on Linux ("Text file busy"). The running server keeps the file it started from; the next start uses the new one. [`vsix-bundle-replace.test.mjs`](../../../scripts/ci/vsix-bundle-replace.test.mjs) bundles three times over a running program and reads the result back.

#### Workbench in the VSIX `[EDITOR-VSIX-WORKBENCH]`

The proof workbench is an [Osprey Native](https://github.com/Nimblesite/osprey-native) application. Native owns all of it: its Osprey source, lessons, assets, tests, VS Code host manifest and releases. **This repository holds no workbench code.** The extension only bundles it ([plan](../../plans/delivery/packages-and-split-repositories.md)).

- **Suspended ([#561](https://github.com/Nimblesite/osprey/issues/561)).** The locked release predates the new error model and this compiler rejects it, so no VSIX bundles the workbench and **Open Workbench** is withdrawn during the suspension. Restore bundling and **Open Workbench** before closing #561.
- **Deployed, then picked up.** Native deploys `@osprey/workbench` to the package registry; the VSIX picks up one locked release pinned by digest in `scripts/ci/workbench/osprey.lock`, using the `osprey-pkg` and `osprey-native` releases pinned by `SHA256SUMS` in `scripts/ci/workbench-release`, via `scripts/ci/workbench-bundle.sh` ([WORKBENCH-VSIX-DEPLOY]). `osprey-native new <name> --host none` writes the generic native host entry at build time, and the compiler the VSIX ships compiles `workbench.wasm` once on the Linux release leg for every platform VSIX.
- **One native ABI.** `workbench.wasm` and the extension's renderer share the native ABI generated here by construction because the VSIX compiles the locked package with the compiler it ships; `bundle.json` still records the ABI fingerprint and packaging refuses any mismatch.
- **Shipped whole.** Each platform VSIX carries the built bundle at `bin/<platform>/apps/workbench/`: `workbench.wasm`, `workbench/` (lessons, assets, staged proof exports and their licences), `vscode-host.json` and `bundle.json`. Packaging refuses a file that is missing, added, empty, an LFS pointer or not the digest `bundle.json` lists, and a `workbench.wasm` that lacks the native-boundary exports.
- **Opened generically.** The extension opens every application under `bin/<platform>/apps/` in its shared native-app panel host, from the `vscode-host.json` the bundle carries, granting only the [UI-EFFECTS] capabilities that manifest lists: its own assets, its own store and the one document it was launched to open. The only workbench-specific lines here are the `osprey.workbench.open` command and its file menu entries (`.lean`, `.ndjson`, `.jsonl`, `.proof.json`) in `package.json`; packaging refuses a bundled command or declared file pattern `package.json` does not offer.
- **Tested where it lives.** The workbench's own tests, including its VS Code journeys, run in Native's required CI. This repository tests only that the exact bundle ships and opens.

##### Who owns what [WORKBENCH-VSIX-OWNER]

| Osprey Native owns | This repository owns |
|---|---|
| The workbench: Osprey source, lessons, assets, the proof-asset stager | Picking up one pinned, deployed workbench release and staging it into `bin/<platform>/apps/workbench/` |
| Deploying it ([WORKBENCH-VSIX-DEPLOY]) | The packaging gates and their tests: the VSIX carries the exact, complete, verified bundle |
| Every workbench test, including its VS Code journeys | The generic native-app panel host it opens in (`osprey-ui`: session, WASI runner, renderer, panel), shared with the package workspace |
| The VS Code host manifest: command, title, panel, stylesheet, symbols, granted capabilities | One `contributes.commands` entry in `package.json`, because VS Code reads commands only from the manifest |

No file here is workbench code: no Osprey source, lesson, asset, workbench test, or TypeScript that names the workbench. The VSIX takes the workbench only from a deployed release.

##### Deploy [WORKBENCH-VSIX-DEPLOY]

Native deploys the workbench, and the VSIX picks it up at a pinned version, never a moving one. The pin is one file, `scripts/ci/workbench-release`.

1. **Native's release bundle (superseded fallback) [WORKBENCH-VSIX-DEPLOY-RELEASE].** Native v0.6.0 attached `osprey-workbench-any.tar.gz` with cosign-signed `SHA256SUMS` as the initial bridge while the package registry route was being brought up.
2. **Package registry, live now [WORKBENCH-VSIX-DEPLOY-PACKAGE].** `@osprey/workbench` `e1.r1` is published on the official registry from Native's `src/osprey/packages/workbench` on `main` (the workbench sources, the proof kernel's 20 modules under `kernel/` in namespace `proof`, and every runtime asset). `@osprey` releases need no approval. The package ships no native host entry, and this repository holds no Native host code: `scripts/ci/workbench-bundle.sh` takes the entry from Osprey Native's pinned launcher (`osprey-native v0.7.1`, `osprey-native new <name> --host none`, which writes `host/entry.ospml` and `host/slices.ospml`, [NATIVE-KIT-TEMPLATE]). `scripts/ci/workbench/manifest.toml` and `scripts/ci/workbench/osprey.lock` pin `@osprey/workbench` and every transitive dependency by digest; pinned `osprey-pkg v0.9.3` fetches them and `osprey-pkg build --release` compiles them with the compiler the VSIX ships, so `workbench.wasm` is always on the extension's native ABI ([WORKBENCH-VSIX-ABI]). The release builds it once on Linux (`osprey-apps` artifact) and every VSIX leg bundles that build.

###### Native ABI [WORKBENCH-VSIX-ABI]

The extension's renderer and `workbench.wasm` meet at the native ABI generated here from `src/toolchain/schemas/native.td`. With the fallback, packaging refuses a bundle whose ABI digest differs from the extension's. Native builds against ospreylang's last tag, so an ABI change here needs Native to redeploy against it before the next release can bundle the workbench. The registry route avoids that ordering because the VSIX compiles the package itself.

#### Colour theme `[EDITOR-VSCODE-THEME]`

The extension contributes **Osprey Midnight**, a dark colour theme built from the
[design system](../../../src/toolchain/website/design_system.md). The theme uses the
same tokens as the website, defined in
[`variables.css`](../../../src/toolchain/website/src/css/variables.css), so the editor
shows the same palette as the site:

- The editor, panels, widgets and the Settings editor (`settings.*`) use the
  midnight surfaces, the cyan accent and the fine outlines.
- Code uses the `--syntax-*` tokens, which the website's code blocks
  ([`syntax.css`](../../../src/toolchain/website/src/css/syntax.css)) also use.

During `precompile`,
[`sync-theme.mjs`](../../../src/toolchain/vscode-extension/scripts/sync-theme.mjs)
writes the theme to the gitignored `themes/osprey-midnight.json`. The build fails and
names the token if a role it needs is missing. Its test checks that:

- every colour is a token;
- each Settings editor role maps to the right token;
- every scope the Osprey grammars emit has a colour;
- the website's code blocks use the same tokens.

### Zed `[EDITOR-ZED]`

The client in `src/toolchain/zed-extension` launches the same `osprey lsp` stdio server. It registers distinct Osprey, Osprey ML and Osprey Python language IDs; ordinary Python files must retain their existing editor integration. Project membership and syntax-flavor precedence remain server responsibilities [LSP-TRANSPORT]. Default highlighting reuses the canonical Tree-sitter grammar and queries; ML/Python grammar support must be verified independently rather than claimed through the Default grammar.

#### Launch settings `[EDITOR-ZED-LAUNCH]`

Resolve `lsp.osprey.binary.path` before worktree PATH discovery. A blank explicit path is an error, never an implicit fallback. Default arguments are `["lsp"]`; explicit arguments replace them, including an empty list. Preserve configured environment variables, initialization options and workspace settings. Pass command and arguments directly without shell interpolation. Report missing binaries and settings failures explicitly. The local compiler is user-supplied; no automatic executable downloads or bundled-version claims apply to this client.

## Versioning & supply chain `[EDITOR-VERSIONING]`

The VS Code distributions obey the
[Shipwright](https://github.com/Nimblesite/Shipwright) version contract: the
extension and bundled binary MUST be version-matched.

- The binary is the source of truth: `osprey --version` → `osprey X.Y.Z`;
  `osprey --version --json` → the version manifest (`[SWR-VERSION-CLI-OUTPUT]`).
- Components are declared in [`shipwright.json`](../../../.github/shipwright.json):
  `osprey` (the CLI — which _is_ the language server, via the `lsp`
  subcommand) and `osprey-vscode`. The component id **must** equal the name the
  binary reports from `osprey --version` (Shipwright matches the probed name
  against the component id), so the CLI component is `osprey`, not
  `osprey-compiler`. The LSP is **not** a separate component; it is
  the same binary, so no separate version surface exists to drift.
- Source version fields stay at `0.0.0-dev`; the release version is stamped
  from the git tag at build time (`[SWR-VERSION-BUILD-STAMPING]`). Hard-coding
  a version is a defect.
- VS Code activation verifies the bundled compiler against the manifest and
  prompts to reinstall on mismatch (`hosts.vscode.onMismatch`). PATH/registry
  sources are verified at startup (`verifyStartup`).
- **`[EDITOR-VERSIONING-CHECKOUT]`** An extension built in a checkout (version `0.0.0-dev`) uses `target/release/osprey` of an open, trusted Osprey checkout when that file is newer than the bundled compiler, or none is bundled. Of several open checkouts it takes the newest build. A rebuilt compiler is therefore the server after the next window reload. A released extension never does. A path in `osprey.server.compilerPath` wins over both.
- Marketplace publishing uses GitHub OIDC and Microsoft Entra
  workload-identity federation, with no stored PAT.

## Package manager discovery `[EDITOR-PACKAGE-ACTION]`

The existing Osprey sidebar's Program and Processes headers expose a **Manage Packages** toolbar action, with an accessible name and package icon, invoking `osprey.packages.open`. The action remains available without a running debug session or profiler. It opens the existing package workspace rather than a second implementation. Multi-root workspaces require explicit project selection; cancellation performs no operation. The Command Palette and manifest context menu remain additional entry points.

- **`[EDITOR-PACKAGE-CLIENT-FOUND]` Installed client lookup.** Every editor surface that invokes `osprey-pkg` resolves it through one shared lookup: `osprey.packages.frontendPath`, then the bundled binary, then `PATH`, then standard package-manager folders (`/opt/homebrew/bin` and `/usr/local/bin` on macOS, `/home/linuxbrew/.linuxbrew/bin` and `/usr/local/bin` on Linux, Scoop `shims` on Windows). When none exists, the error names every place searched. Failed queries retry and clear when the setting changes.

## Package registry selection `[EDITOR-PACKAGE-REGISTRY]`

**Status:** the official default and the override levels are built. The level in the Manage Packages header and stacked registries are specified, not built ([plan](../../plans/tooling/package-registry-selection.md)).

Every editor surface that reaches a registry (Manage Packages, the module explorer's package action, add, update, audit and fetch) asks one resolver which registry to use. It never decides for itself.

- **`[EDITOR-PACKAGE-REGISTRY-DEFAULT]` The official registry by default.** With no override, the editor uses `https://packages-api.ospreylang.dev`, the same origin as `osprey-pkg`'s default, so the editor and the CLI resolve the same packages. An empty value counts as no override. The default is never a loopback origin. The editor offers to start the bundled local registry ([PACKAGE-LOCAL-REGISTRY]) only when the resolved registry is a loopback origin the user configured themselves and it does not answer. On any other registry the `Registry` status-bar item and the `osprey.toml` start action are hidden, except that a server this window started stays visible until it is stopped. Running the start command there is answered with information, not an error: it names the registry in use and the setting that selects a local one.
- **`[EDITOR-PACKAGE-REGISTRY-OVERRIDE]` Overrides at VS Code's levels.** `osprey.packages.registry` is a resource-scoped setting, so VS Code's own precedence applies: workspace folder over workspace over user over the default. One project in a multi-root window can use a private or local registry while the others keep the official one. Every value goes through the validator the package commands use: HTTPS only, except HTTP on loopback; no credentials, query or fragment. An invalid value is reported with the setting's level and stops the operation. It never falls back to another registry. The Manage Packages header shows the registry in use and the level that chose it.
- **`[EDITOR-PACKAGE-REGISTRY-STACK]` Stacked registries.** `osprey.packages.registries` is an ordered list of `{ origin, scopes }` entries, resolved at the same levels, closest level first. The official registry is the last entry unless a level sets `osprey.packages.official` to `false`. The stack is a routing table, not a search path:
  - Each package scope (`@org`) resolves from exactly one registry: the first entry that lists the scope, else the entry with `scopes: ["*"]`, else the official registry.
  - A package is never looked for in a second registry after the first one misses. A miss is an error that names the registry. This closes dependency confusion: a public package cannot shadow a private scope, and a private registry cannot shadow a public one.
  - Two entries at the same level that claim the same scope are an error, reported against both entries.
  - The lock file records the registry origin each package was resolved from. A later resolution that would route the package to a different origin fails until the user re-locks, and the failure names both origins.
  - Publishing never goes through the stack. `publish` asks for one explicit origin, defaulting to the registry the package's scope routes to.
- **`[EDITOR-PACKAGE-REGISTRY-CLI]` One answer for editor and CLI.** The editor passes the resolved origin of each scope to `osprey-pkg` explicitly (`--registry`). The CLI is never left to guess a different one. The CLI reads the same stack from the project's `osprey.toml` `[registries]` table, so CI resolves exactly what the editor showed. That table belongs to the package manager's own specification in [osprey-packages](https://github.com/Nimblesite/osprey-packages).

Acceptance: real editor E2E tests show the following.
- An untouched and a cleared setting open the package manager against the official registry, with no local-registry prompt.
- Each override level wins over the one below it.
- A per-folder override changes only that project.
- An invalid value at each level is refused, naming the level.
- A stack routes each scope to its registry.
- A miss never falls through to another registry.
- A duplicate scope is reported.
- A lock-file origin change is refused.
- The loopback prompt appears only for a loopback origin the user configured.

## Module explorer `[EDITOR-MODULE-EXPLORER]`

**Status: partially implemented.** Membership, sources, direct dependencies, navigation and failure states are live; the remainder of this contract is tracked in the [module explorer plan](../../plans/tooling/debugger-profiler-and-module-explorer.md). Provide a Module Explorer in the existing Osprey sidebar, analogous in purpose to Basilisk's module browser and SharpLsp's Solution Explorer.

The tree groups workspace projects and their code under a Namespaces group as a hierarchy of namespace, module and member (function, extern, type, effect, variable): a module sits inside its namespace, never the reverse. Each row has the editor's coloured symbol icon for its kind, and a module's glyph differs from a namespace's; then each source file that belongs to no module, listed directly under the project with no Sources group (a file that declares a module is reached through that module); then direct and transitive package dependencies with organization-qualified identities. Resolve semantic membership and imports through the compiler's checked project/source graph, including all supported syntax flavors; directory names alone cannot establish module membership. Distinguish local overrides and locked releases. Do not infer that a package is removable from source-graph data alone.

Each project row is named by its manifest's `[package] name`, else its directory relative to the workspace folder, else that folder's name, so projects that share a directory name read apart. Its package `summary` sits beside it, and it never shows an absolute path. Hovering it shows its name and version, summary, manifest path, entry, source roots, dependencies and declared capabilities. Projects sort with the view's order: Alphabetical and Kind by name, then path; Source by path. A source row is the file's name, with its folder relative to the workspace beside it (never a `../` path), and takes the file-icon theme's icon for its type. The project's own files come first, then those its manifest reaches outside it. Revealing the active file selects its row, or its module when the file declares one.

Opening a source item navigates to its actual document and declaration range when supplied by the compiler. Refresh, active-file reveal and keyboard navigation preserve project context. The explorer exposes the existing Manage Packages action for the selected project; it delegates mutations to the package manager and never edits manifests itself.

Loading, stale data, missing locks and failed project analysis have explicit states; unavailable information is never shown as an empty successful tree or invented zero counts. Display package verification findings with the affected item; do not expose a dependency inventory that cannot report its available security warnings. Never label an unchecked package safe. Read-only navigation works in untrusted workspaces; operations requiring trust are refused explicitly. Exclude generated caches and prevent navigation outside authorized workspace/dependency roots through traversal or symlinks.

### Row actions `[EDITOR-MODULE-EXPLORER-MENUS]`

Every row a user can act on has a right-click menu (`module-explorer-menu.ts`):

- **A project:** Build, Run, Debug, Test, Check, Manage Packages, Open osprey.toml, Reveal in Explorer View, Reveal in File Manager, and Copy Path. Run and Debug are also inline buttons.
  - Build, Run, Test and Check run the compiler (`osprey build`, `--run`, `osprey test`, `--check`) as a terminal task in the project folder.
  - Debug launches the manifest's `entry`. A project without one is refused with a message that says how to add it.
- **A source file:** Run, Debug, Test, Check, Reveal and Copy Path, on that file alone.
- **A code element:** Find All References and Rename Symbol, through the language server at the element's name, plus Copy Name (the qualified name), Reveal and Copy Path of its declaring file.
- **A dependency:** Manage Packages on its own project, Open osprey.toml at the dependency's own entry (the top of the manifest for one it does not list), and Copy Name. A dependency with a local checkout (`ospreyDependency.local`) also offers Reveal in File Manager and Copy Path for that folder.

State rows (loading, failures, "No lock file") have no menu.

A project's first child is its Dependencies group, above its namespaces and files. Each dependency has the theme-coloured package icon; only a real finding (a verification failure, a package not installed) shows the warning icon. Its hover says whether it is locked and at which version, whether it is direct or transitive, what the manifest asks for, its local checkout and any findings.

When the package client cannot answer, the Dependencies group says why:
- If it is not installed, the message says how to install it or point `osprey.packages.frontendPath` at it.
- If it refuses the project, the message gives its own reason, even when it exited non-zero.

When the compiler cannot analyse a project, its row turns red (it stays red collapsed and across repaints), and its `Analysis failed` row opens the first file and line the compiler named, `osprey.toml` included. A project whose `osprey.toml` carries a language-server error ([LSP-DIAGNOSTICS-MANIFEST-ERRORS]) is red before it is ever expanded, and turns plain again when that error clears; the view runs no compiler for this.

Without a lock file, "No lock file" is an info row, and each direct dependency shows what its `osprey.toml` entry asks for (`epoch 1, release 10 or later · direct · not locked`). A locked dependency shows its locked version, and its hover still says what was asked (`Requires epoch 1, release 10 or later`). A project with no dependencies shows `No dependencies` and no lock row.

A dependency that the compiler reads from a folder (`{ path = "../near" }`) shows that folder (`folder ../near · direct`); it has no release, so it has nothing to lock. When the package client can't read `osprey.toml`, `Dependencies unavailable` says in plain words which line and which part is at fault, and selecting it opens that line.

Acceptance requires real editor E2E tests against multi-root projects, cross-flavor modules, local overrides and locked dependencies. Assert source navigation, project-scoped Manage Packages, cancellation, refresh after edits/add/remove, failed analysis, verification findings and keyboard operation. Tests must prove compiler-backed membership rather than a synthetic tree fixture.
