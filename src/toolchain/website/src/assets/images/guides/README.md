# Verified documentation captures [DOCS-VISUAL]

Captured on 3 November 2026. Screens show running tools or their real saved output.

| Assets | Evidence and reproduction |
| --- | --- |
| python-hello, python-strings, python-lists | Osprey Python-flavor greeting, interpolation/byte length and iterator-comprehension programs; native output is respectively a greeting, Osprey: 6 bytes, and 0,1,2. |
| flavors-one-program, flavors-missing-arm | Captured 5 December 2026: terminal renders of the four-flavor Shape program from docs/flavors.md and its real `osprey --run` output (area: 9.0), then each file with its Square arm removed and the compiler's real diagnostic. |
| product-host, product-metal | Identical 2 × 2 matrix product source on host and Apple M4 Max Metal. Both return first element 7.0. Both the product and element read handle Result. This is an execution check, not a performance benchmark. |
| hunt-crash, hunt-finding | src/osprey/tests/hunt/crash.osp, one input byte and ten-second budget. The deliberately planted C abort reproduces with input 9; expected exit status 1. |
| hunt-clean | src/osprey/tests/hunt/clean.osp with the same budget: six completed paths, no findings. Bounded clean control, not a correctness proof. |
| hunt-limits | src/osprey/tests/hunt/process.osp: unmodelled pipe operation, no native replay. Engine limitation control, not a reproduced crash. |
| badge-continuation | Frame at 1:35.5 of osprey-error-handling.mp4. The animation follows the handler’s returned name to the paused request. The player test runs the source from the guide and checks the output before and after changing the name. |
| effects-python-doubles, effects-unhandled, effects-resume | Captured 6 November 2026 from the Playground UI with runs routed to the native compiler. The Python-flavor Files test doubles, the Default Files example with no handler and the project-lock resume example, all copied from docs/algebraic-effects.md. Output is the compiler's real stdout or diagnostic. |
| python-flavor-static-types | Captured 6 November 2026 from the Playground UI with runs routed to the native compiler: the mixed-type list example in docs/flavors.md. The diagnostics are the compiler's real output; CPython runs the same file and prints Ada scored 3.5. |
| api-index, api-function | Real compiler HTML export of src/osprey/packages/json, midnight theme; library landing page and ui::Doc::string. |
| storage-macos, storage-ios | Frames at 12 and 174 seconds of the published Swift interop tutorial, showing recorded native app footage. |
| mathlib-check, mathlib-library | Frames at 80 and 116 seconds of the published Mathlib bridge tutorial. Historical footage; guide qualifications about imported proofs and assumptions apply. |
| contracts-effect-promises, contracts-planted-bugs | Captured 14 December 2026: terminal renders. The first shows lines 8 to 36 of `src/osprey/examples/disciplines/bounded_effects_roundtrip/src/vault.ospml` (the project copied as `vault`, beside a copy of the `bounded` package) with the real output of `osprey vault --run` and of `osprey broken --check` on three copies changed by the `sed` lines shown; `make _test_disciplines` runs the same three mutations. The second shows lines 18 to 28 of `src/osprey/packages/prop/tests/planted_bugs.ospml` with the real output of `osprey test src/osprey/packages/prop/tests --memory=gc`. |
| guarantees-guarded-handler | Captured 15 December 2026: terminal render. `src/osprey/examples/disciplines/bounded_effects_roundtrip` copied as `vault` and as `guarded` beside a copy of the `bounded` package, with `guarded/src/main.ospml` replaced by `src/bad.ospml.rejected`; the real output of `osprey vault --run --memory=gc` and `osprey guarded --run --memory=gc`. `make _test_disciplines` checks the same refusal against `rejected.expectedoutput`. |
| guarantees-range-refused, guarantees-unknown-fixed | Captured 19 December 2026: terminal renders. `src/osprey/examples/disciplines/bounded_roundtrip` copied as `percent`, `broken`, `unknown` and `fixed` beside a copy of the `bounded` package. The first shows lines 1 to 16 of `percent/src/percent.ospml`, the real output of `osprey percent --run --memory=gc`, and `osprey broken --check` after the `sed` line shown. The second shows lines 6 to 22 of `fixed/src/percent.ospml` (the guide's `checked` example plus `// @bound total in 0..100`); `unknown` is the same file without that line; the real output of `osprey unknown --check` and `osprey fixed --check`. Paths are shown relative to the copies' folder. |
| proof-workbench-commutativity | A frame at 0:33 of the real recording osprey-proof-workbench-math.mp4, cropped to the Proof Workbench window: Commutativity of conjunction, checked by the Osprey kernel. |
| first-app-setup, first-app-statement, first-app-run, first-app-missing, first-app-payments, first-app-found, first-app-answer | Captured 1 January 2027: frames of the takes of osprey-first-app.mp4, recorded in VS Code with the released Osprey 0.52.2 extension (`projects/osprey/videos/first-app` in the Videos repository). The website test builds the app from the page's own blocks and checks each step's output. |
| playground-run | Captured 21 December 2026: the Playground (/playground/) at 1440×920 after running its Effects & match preset, compiled and run as WebAssembly in headless Chromium. |

The Playground captures use the real site UI and a local adapter that sends the exact editor source to the native Osprey compiler, rather than to the hosted service. Success stdout and compiler errors come from that execution; rejected programs return HTTP 400 to preserve the UI's compilation-failure state. This does not demonstrate browser-side compilation. No output, program result or model response was fabricated.

A stale release compiler initially called the old five-argument matrix ABI against the updated six-argument runtime. That run returned Error and was not captured as success. The current debug compiler and runtime produced the host and Metal results above. The source in the captures handles failures explicitly.

## Rules

- A guide of 500 prose words or more carries at least one illustration per 500 words. This is the project's editorial target, not a search rule; a browser test enforces it. Video-card posters don't count, and short reference entries and generated function pages are outside it.
- No screenshot is a mockup, and none promises universal host conformance. Keep the security qualifications and feature limits a capture shows.
- After changing a video asset, run `make -C src/toolchain/website video-metadata`: `VideoObject` durations come from the measured file, and upload dates stay as originally published.
