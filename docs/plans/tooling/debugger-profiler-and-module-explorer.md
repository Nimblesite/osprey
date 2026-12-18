# Debugger, profiler, module explorer and GitHub Action

**Open issues:** [#344](https://github.com/Nimblesite/osprey/issues/344) native editor focus fails on macOS · [#385](https://github.com/Nimblesite/osprey/issues/385) Modules view: drill-in, refactors, sorting · [#445](https://github.com/Nimblesite/osprey/issues/445) Modules explorer: unsorted, unnamed projects · [#497](https://github.com/Nimblesite/osprey/issues/497) Modules view: dependencies have no hover or drill-in · [#597](https://github.com/Nimblesite/osprey/issues/597) Modules view: unlocked dependencies hide their version constraints · [#203](https://github.com/Nimblesite/osprey/issues/203) Linux: lldb-dap debugger tests time out · [#384](https://github.com/Nimblesite/osprey/issues/384) `osprey lsp` memory and CPU · [#574](https://github.com/Nimblesite/osprey/issues/574) editor misses 15 compile errors the CLI reports · [#598](https://github.com/Nimblesite/osprey/issues/598) a broken `osprey.toml` must turn the package red and report diagnostics · [#600](https://github.com/Nimblesite/osprey/issues/600) hover on a type sticks on Loading · [#602](https://github.com/Nimblesite/osprey/issues/602) package rows need Build, Run, Debug and Test · [#604](https://github.com/Nimblesite/osprey/issues/604) no hover on guarantees · [#607](https://github.com/Nimblesite/osprey/issues/607) ML formatter does nothing on a wrong indent · [#696](https://github.com/Nimblesite/osprey/issues/696) hover inside a namespace or module shows `_` holes

Goal: a paused Osprey program can be inspected honestly (variables, types, heap, fibers, effects), recorded and replayed, and debugged under optimization; the same delivery finishes the module explorer and the Osprey GitHub Action, and keeps `osprey lsp` memory bounded across lspkit upgrades.

Contracts: [0021 - Debugger](../../specs/tooling/0021-Debugger.md) · [Compiler debug artifacts](../../specs/compiler/DebugArtifacts.md) · [0028 - Profiler](../../specs/tooling/0028-Profiler.md) · [0018 - Memory Management](../../specs/compiler/0018-MemoryManagement.md) · [Module explorer](../../specs/tooling/EditorIntegration.md#module-explorer-editor-module-explorer) · [0033 - Osprey GitHub Action](../../specs/ecosystem/0033-OspreyGitHubAction.md) · lspkit's [LSP-PROFILER-SPEC](https://github.com/Nimblesite/lspkit/blob/main/docs/specs/LSP-PROFILER-SPEC.md)

Constraints beyond the contracts: debug mode never changes Osprey language semantics; debugger object ids, raw addresses, retain counts, root sets and retained sizes never reach Osprey source; Osprey DAP requests stay `osprey/`-prefixed, never a new DAP dialect; unavailable values are reported as unavailable, never fabricated.

## Shared editor debug glue

- [ ] Upstream the VS Code DAP glue and DAP test harness into the shared lspkit TypeScript package, seeded from `src/toolchain/vscode-extension/client/src/{debug-config,debug-launch,debug-console,test-debug}.ts`: the extension imports them from the shared package and no private copy remains [DEBUGGER-REUSE].

## Debug metadata

- [ ] Migrate `@llvm.dbg.value`/`@llvm.dbg.declare` to `#dbg_value`/`#dbg_declare` records in `src/toolchain/crates/osprey-codegen/src/builder/debug_variables.rs` once the pinned LLVM floor accepts them: emitted IR uses the `#dbg_*` form, the golden IR tests in `src/toolchain/crates/osprey-codegen/src/ir_tests/lowering_1.rs` pass and LLDB-DAP still inspects values [DEBUGGER-DBG-DECLARE].
- [ ] Extend value-location records to the remaining capture representations in `debug_variables.rs`/`debug_scopes.rs`: each carries a `DILocalVariable` plus location and LLDB-DAP reads it.
- [ ] Emit union, `Result` and closure type metadata in `src/toolchain/crates/osprey-codegen/src/builder/debug_types.rs` (today only `DW_TAG_structure_type`/`pointer_type`/`member`): `llvm-dwarfdump` shows the tagged-variant and closure-capture composites.

## Value rendering and runtime inspection

- [ ] Add LLDB summaries/synthetic providers or an Osprey DAP shim for value rendering: the Variables pane renders union tag+payload, `Result` success/error and closure name+captures.
- [ ] Add side-effect-free runtime inspection helpers for list/map/string/fiber/channel/effect handles (`src/toolchain/crates/osprey-debug`, `src/toolchain/compiler/runtime`): a paused program reads handle state without touching raw C layouts.
- [ ] Page large collections: a large list or map expands in pages, never an unbounded dump.
- [ ] Add corruption/null safety tests for handle display: null and corrupt handles render invalid/unavailable and the session survives.
- [ ] Parse and type-check watch expressions in Osprey syntax (`src/toolchain/crates/osprey-syntax`) and resolve names against the selected frame's scope: an expression type-checks against the frame environment and locals, params and captures resolve to frame values.
- [ ] Evaluate pure expressions for `hover`/`watch` and gate side effects behind an explicit `call` action: arithmetic, string and field-access expressions evaluate; FFI, IO, spawning, HTTP and effects are refused by default; tests cover unavailable optimized values with a clear message.

## Object graph, memory backend and Windows profiler

- [ ] Define the heap/object-graph model once for `gc` and `arc` (spec 0018): `DebugObjectId`, `ObjectNode`, `ObjectEdge`, `RootNode`, `GraphSnapshot` and JSON/DOT snapshot formats, a documented serde model shared by the debugger and the profiler `MemoryBackend`.
- [ ] Add runtime descriptors for Osprey heap object kinds and typed outgoing edges (`src/toolchain/compiler/runtime/memory_gc.c`, `memory_arc.c`): a paused program enumerates typed edges without guessing C layouts.
- [ ] Add root enumeration for stack locals, module globals, fibers, channels, active effects, runtime tables and backend roots: roots are reported per category.
- [ ] Implement `--debug-memory=object-graph` in `src/toolchain/crates/osprey-cli/src/debug_options.rs`, linking only the required profiler metadata in debug builds: the flag is accepted, the metadata is absent unless selected and `timeline` is still rejected [DEBUGGER-BUILD-OPTIONS].
- [ ] Add allocation-site attribution recorded only while a memory session is open: a non-profiled run pays nothing and an open session records sites.
- [ ] Implement `MemoryBackend` in `src/toolchain/crates/lsp-profiler-osprey/src` over the live-attach endpoint (snapshot, diff, references), with `Runtime::memory()` in `lib.rs` returning `Some`: `src/toolchain/crates/osprey-cli/tests/live_profiler*.rs` exercise snapshot, diff and references [PROF-ATTACH-PROTOCOL] [PROF-LSP-RUNTIME].
- [ ] Add the DAP requests `osprey/objectGraph`, `osprey/objectGraph/expand`, `osprey/objectGraph/retainers`, `osprey/objectGraph/roots`, `osprey/heapSnapshot`, `osprey/heapSnapshot/diff` and `osprey/allocationSites`: each answers with paging/truncation metadata and never blocks on a huge heap.
- [ ] Add the Watch/Variables actions that open the graph visualizer and "Inspect type retainers" for a selected heap-backed value through the `MemoryBackend` callback: offered only with a backend callback and typed as a type query; non-heap values explain that no graph root exists [PROF-UI-DEBUG-LINK].
- [ ] Implement the local-neighborhood graph view with directional expansion, hidden-edge counts, search, filters, pinning, grouping and stable layout: it shows outgoing children, incoming retainers and direct roots.
- [ ] Implement shortest/key retention paths, the Lengauer-Tarjan dominator tree, retained size and explicit approximate/unavailable labelling: "why is this still alive?" answers paths and incomplete graphs are labelled.
- [ ] Add snapshot diff and replay snapshot hooks: a diff reports object count, shallow/retained bytes, allocation site, owning fiber and root-path changes.
- [ ] Drop `memory: false` from `PROFILER_HOST` in `src/toolchain/vscode-extension/scripts/sync-profiler-contributions.mjs`, regenerate the contributions and run lspkit's memory contracts in the extension suite: the memory command, menu, setting and launch link appear and the contracts pass [PROF-LSP-RUNTIME].
- [ ] Add the Windows sampler that suspends each registered thread, reads its context and walks its stack at the rate [PROF-COLLECT-SAMPLER] sets for Unix: samples `(t_ns, thread, stack, state)` on Windows.
- [ ] Add the Windows endpoint, a named pipe per process speaking [PROF-ATTACH-PROTOCOL] and discoverable like the Unix socket directory [PROF-ATTACH-ENDPOINT]: `hello`/`cpu_start`/`cpu_stop` answer over the pipe.
- [ ] Add `attach_windows.rs` beside `attach.rs` and run `src/toolchain/crates/osprey-cli/tests/live_profiler*.rs` on the Windows CI job: the live profiler e2e tests pass there.
- [ ] Add object-graph tests for structural sharing, closure capture retention, fiber/channel/effect roots, conservative-root approximation, the custom-manager unsupported mode, large-graph paging, cancellation and deterministic JSON/DOT export after canonicalization.

## Fibers, channels and effects

- [ ] Add stable runtime debug ids and inspection APIs for fibers, channels and effects: ids stay stable for a paused process or replay trace and a paused runtime reports their state.
- [ ] Add the fiber list with logical stacks and breakpoints on spawn/await/send/recv/select: the debugger lists fibers with state, suspended-fiber stacks are readable and those breakpoints fire.
- [ ] Expose the effect handler stack and resume events: handler frames are visible and named, step into an arm and step over `resume` work, and unhandled effects or invalid resumes break; a breakpoint inside spawned work stops with a meaningful fiber id.

## Replay

- [ ] Define the `.ospreytrace` format and record scheduler, IO, time/random, process, network and effect events: a recording emits them and the schema covers args/cwd/env/versions/inputs/scheduler/effect/FFI/allocation ids.
- [ ] Implement `osprey debug replay <trace.ospreytrace>`: a fiber scheduling test replays exactly and incompatible binary or compiler versions are rejected.
- [ ] Add checkpointing for reverse-continue and reverse-step, with replay tests for fibers and effects: the reverse operations work.

## Optimized debugging

- [ ] Implement debug-metadata coverage metrics (functions, lines, variables, scopes, value locations) that detect omissions across every executable expression form, and run unoptimized-vs-optimized stepping comparisons in the suite.
- [ ] Add control-flow conformance validation for debug locations (Preserve/Merge/Drop; each optimized path's location set ⊆ its source path's): the validator flags any non-subset path.
- [ ] Add source-level dynamic call-tree validation for representative programs: the optimized-vs-unoptimized call-tree diff classifies each divergence.
- [ ] Enable `--debug-opt=limited`, then `--debug-opt=optimized`, in `src/toolchain/crates/osprey-cli/src/debug_options.rs` only once that suite is green: unavailable variables are reported honestly [DEBUGGER-BUILD-OPTIONS].

## GitHub Action

- [ ] Owner decision before packaging: what the published action computes (the spec fixes only its shape) and the GHCR org plus Marketplace listing [GHA-WRAPPER].
- [ ] Create `main.osp` at the repository root beside `action.yml`: one `input()` call, parse the JSON line with the JSON builtins, print `key=value` lines as one interpolated string and return a non-zero int on failure; `osprey main.osp --run < payload.json` reproduces the stdout and exit code of `a_json_line_on_stdin_becomes_outputs_and_an_exit_status` (`src/toolchain/crates/osprey-cli/tests/cases/program_contracts.rs`) [GHA-FERRY-STDIN] [BUILTIN-JSON] [ENTRY-EXIT-STATUS].
- [ ] Add a root `Dockerfile` (clang, the `osprey` binary, the `libfiber_runtime*.a` archives, `main.osp` at a fixed path, optionally pre-compiled) whose entrypoint passes the stdin line through unchanged and routes stdout to `$GITHUB_OUTPUT`; root `action.yml` uses `runs.using: docker`, an image pinned by GHCR `sha256` digest and typed `inputs`/`outputs` [GHA-PACKAGING-DOCKER].
- [ ] Add the GHCR build/publish job to `.github/workflows/release.yml`, listed in `release-complete.needs` with its credential checked in `preflight`: `node scripts/ci/verify-release-gates.mjs` passes and a consuming workflow reproduces the ferry output for the same inputs [GHA-PACKAGING-DOCKER].
- [ ] Add the composite `action.yml` for `ubuntu`, `macos` and `windows` runners (install `osprey`, `clang` and `jq`, cache the toolchain, run the same `main.osp`): all three reproduce the Docker image's output [GHA-PACKAGING-COMPOSITE].
- [ ] Add the root `action.yml` marketplace metadata and README usage section, version stamped from the tag, and a publication step on a `vX.Y.Z` tag in `release.yml` [GHA-MARKETPLACE] [SWR-VERSION-BUILD-STAMPING].
- [ ] Package a precompiled `main.wasm` under wasmtime or a Node WASI host: the round trip is green with only a WASI host on the runner [GHA-WASM-DEFERRED].

## LSP memory and lspkit upgrades

Osprey pins `lspkit`, `lspkit-server` and `lsp-profiler` at 0.10.1 and `@nimblesite/lsp-profiler-ui` at ^0.10.1, on Rust 1.100.0 [TOOLCHAIN-RUST-PIN]. Keep these boundaries when upgrading: no sidecar correlator (Osprey reads with `read_message` on its own loop); no `CancellationHandle::register` without proving cancellation entries are reclaimed (`Dispatcher::dispatch` registers after finding a handler); handlers capture the engine, never the dispatcher [LSPKIT-UPGRADE-SOURCE]. `SourceCache::kept` retains each open document's project plus only the most recently loaded closed projects, and `an_open_shared_file_does_not_pin_its_dependents` and `the_sweep_releases_closed_projects_and_keeps_open_ones` in `src/toolchain/crates/osprey-lsp/src/project_cache/tests.rs` stay the retention regressions [LSPKIT-UPGRADE-OSPREY-LEAK].

- [x] A batch of changed files searches each folder for its manifest once, without the source cache's lock, and a burst of saves is checked once it settles ([#384](https://github.com/Nimblesite/osprey/issues/384)). (`1b55868a6`)
- [ ] (verify) On the released build, `osprey lsp` settles to idle in the Perception and osprey-packages workspaces while other programs save files: record CPU time over running time ([#384](https://github.com/Nimblesite/osprey/issues/384)).
- [ ] (verify) An idle `osprey lsp` stays below the 128 MB live-heap limit after a diagnostics sweep of this repository (last measured 16.5 MiB live with v0.31.1): re-measure with `heap -s` and record the run [LSPKIT-UPGRADE-OSPREY-LEAK].

## Module explorer

- [x] `34b242d27` A project whose analysis failed turns red once loaded and stays red collapsed, and `Analysis failed` opens the manifest (or source) at the reported line ([#598](https://github.com/Nimblesite/osprey/issues/598)).
- [x] `93dc68379` The row is red before the project is first expanded, from the language server's `osprey.toml` errors, and stays red across repaints (`failures show as failures, never as an empty project`), without running the compiler for every project at startup ([#598](https://github.com/Nimblesite/osprey/issues/598)).
- [x] `f80e16dd9` The manifest reader accepts arrays written over several lines (`a_manifest_array_may_span_lines_and_errors_keep_their_lines`; the editor's reader too, `3d78c9c47`); before, `source_roots = [` followed by one entry per line was refused ([#598](https://github.com/Nimblesite/osprey/issues/598)).
- [ ] The compiler reports an unknown key in `osprey.toml`; today `nme = "x"` is accepted silently ([#598](https://github.com/Nimblesite/osprey/issues/598)).
- [x] `b34c78778` A Modules row's hover waits at most 300 ms for the editor's, then shows its kind and name; an answer is kept for its unchanged file and a refresh asks again ([#600](https://github.com/Nimblesite/osprey/issues/600)).
- [x] `a7743c1d5` A type's hover shows its declaration (record fields, union variants with their payloads, alias) and its doc comment, at the declaration and at a use ([#600](https://github.com/Nimblesite/osprey/issues/600)).
- [ ] The language server answers a declaration's hover without waiting for whole-project analysis ([#600](https://github.com/Nimblesite/osprey/issues/600)).
- [x] `e7646af39` Dependencies is a project's first child; a dependency warns only for a real finding and otherwise has the coloured package icon; its hover gives lock state, version, role, constraint, local checkout and findings ([#497](https://github.com/Nimblesite/osprey/issues/497) items 1, 2 and 6).
- [x] `d5d7b5334` A dependency's menu opens its own entry in `osprey.toml` ([#497](https://github.com/Nimblesite/osprey/issues/497) item 5).
- [x] `bcfc023e7` A dependency with a local checkout reveals that folder in the file manager and copies its path ([#497](https://github.com/Nimblesite/osprey/issues/497) item 5).
- [x] `1f920cc3d` A keyword's word inside a comment shows no keyword help in any flavor (`in` on a `// @bound p in 0..100` line showed the contravariant help); TypeScript and Dart comments now count as prose for references too (`keyword_help_never_answers_inside_a_comment_or_a_string`, [#604](https://github.com/Nimblesite/osprey/issues/604)).
- [x] `4933afa7d` TypeScript and Dart string text counts as prose (outside `${…}` holes), so a keyword inside a string shows no keyword help and references skip it ([#604](https://github.com/Nimblesite/osprey/issues/604)).
- [x] `73d765b0d` A `@bound` guarantee line hovers, anywhere on it, with what it promises in plain words and what checks it (`a_guarantee_line_hovers_with_its_promise_in_plain_words`, [LSP-HOVER-GUARANTEE], [#604](https://github.com/Nimblesite/osprey/issues/604)).
- [x] `a23b2d496` A function's hover lists the guarantees written above it, at its declaration and at calls in its file (`a_function_hover_lists_its_guarantees`, [#604](https://github.com/Nimblesite/osprey/issues/604)).
- [x] `e716d9616` A bounded parameter hovers with its range, in the parameter list and the body (`a_bounded_parameter_hovers_with_its_range`, [#604](https://github.com/Nimblesite/osprey/issues/604)).
- [x] `b78f1a90f` A call from another file hovers with the callee's guarantees, saying such calls are not checked yet (`a_call_from_another_file_hovers_with_the_callees_guarantees`, [#604](https://github.com/Nimblesite/osprey/issues/604)).
- [x] `ae42831ea` `@requires`/`@ensures` lines on effect operations hover with their promise and what checks them (`effect_contract_lines_hover_with_their_promise`, [#604](https://github.com/Nimblesite/osprey/issues/604)).
- [x] `f247d0a40` An effect operation's own hover, at its declaration and at a `perform`, lists its `@requires`/`@ensures` (`an_effect_operation_hover_lists_its_contracts`, [#604](https://github.com/Nimblesite/osprey/issues/604)).
- [x] `0530ddcf7` Signature help shows the callee's guarantees beside its effect requirements (`signature_help_shows_the_callees_guarantees`, [#604](https://github.com/Nimblesite/osprey/issues/604)).
- [x] `62d9b97ae` Completion items show the same guarantees (`a_completion_item_shows_the_functions_guarantees`, [#604](https://github.com/Nimblesite/osprey/issues/604)).
- [x] `2fc56b5a7` Functions inside a namespace or module hover with their inferred types, and their parameters hover at all; a same-named function elsewhere in the file never lends its types (`functions_hover_with_inferred_types_in_every_scope`, [#696](https://github.com/Nimblesite/osprey/issues/696)).
- [x] `594f3fa53` The formatter spaces every match-arm and lambda `=>` (`false=>1` becomes `false => 1`) in ML and Default, leaving strings, comments and the empty map `[=>]` as written (`arrows_get_one_space_each_side_outside_strings_and_comments`, [#607](https://github.com/Nimblesite/osprey/issues/607)).
- [x] `1208ca004` The language server answers a Format Document it cannot do with an error naming the line and why, not a silent null (`formatting_reindents_the_open_document`, [#607](https://github.com/Nimblesite/osprey/issues/607)).
- [x] `25d6243a1` Format Document lines up a line indented too deep when that makes the file parse, and refuses it unchanged otherwise (`ml_formatter_lines_up_a_line_indented_too_deep`, [#607](https://github.com/Nimblesite/osprey/issues/607)).
- [x] `0d19d0f8d` A syntax error never brings "remove `export`" advice on the lines after it (`a_wrong_indent_never_advises_removing_a_needed_export`, [#607](https://github.com/Nimblesite/osprey/issues/607)).
- [x] `c0c00bb64` A line indented one level too deep reports one error, at that line: the block under it no longer adds an error per line (`a_wrong_indent_never_advises_removing_a_needed_export`, `ml_layout_inconsistent_indent` golden, [#607](https://github.com/Nimblesite/osprey/issues/607)).
- [x] `2614d1cde` That error names the indent it expects ("Line it up with the line before it (4 spaces)."), instead of "Remove it", and a line the lexer already flagged is not reported twice ([#607](https://github.com/Nimblesite/osprey/issues/607)).
- [x] `6d748b52f` A quick fix applies that indent (`a_line_indented_too_deep_has_a_quick_fix_that_lines_it_up`, [LSP-CODE-ACTIONS-INDENT], [#607](https://github.com/Nimblesite/osprey/issues/607)).
- [ ] Drill into a dependency's namespaces and types, path dependencies linked to their project, and the Add/Remove/Update/Lock menu commands ([#497](https://github.com/Nimblesite/osprey/issues/497) items 3 to 5).
- [ ] CI runs `--check` and `--source-graph` over every example project ([#614](https://github.com/Nimblesite/osprey/issues/614)). All 120 projects that 0.44.0 accepts have a source graph.
- [x] `5c708dabe` Record literals typed by context check, run and graph alike in ML and TypeScript (`every_flavor_reads_a_contextual_record_alike_in_check_run_and_source_graph`).
- [x] `6faca3141` With no lock file, each dependency shows the constraint from its `osprey.toml` entry, in its description and hover ([#597](https://github.com/Nimblesite/osprey/issues/597)).
- [x] `cd86cd726` A project with no dependencies shows `No dependencies`, not the lock warning, and a missing lock file is an info row, not a warning ([#597](https://github.com/Nimblesite/osprey/issues/597)).
