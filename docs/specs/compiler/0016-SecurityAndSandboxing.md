# Security and Sandboxing

## Enforcement [SECURITY-CAPABILITY-GATES]

Capability flags reject restricted source before type checking and code
generation. A violation is a compile error naming the builtin and the flag
that disabled it.

## Flags

- `--sandbox` disables HTTP, WebSocket, filesystem, process, and FFI access.
- `--no-http` disables HTTP builtins.
- `--no-websocket` disables WebSocket builtins.
- `--no-fs` disables every built-in that touches a file: `readFile`, `readFileBytes`, `fileSize`, `writeFile`, `writeFileBytes`, `gpuMapFile`, and the tensor loaders `loadTensor`, `gpuLoadTensor` and `gpuLoad`.
- `--no-ffi` rejects every `extern fn` declaration, including declarations in
  modules and namespaces.

The granular flags are independent. Process builtins (`spawnProcess`,
`awaitProcess`, `killProcess`, and `cleanupProcess`) have no granular flag and are disabled by
`--sandbox`.

## Network gates

`--no-http` rejects the HTTP functions specified in [HTTP](../runtime/0014-HTTP.md),
including the response-handle accessors. `--no-websocket` rejects the functions
specified in [WebSockets](../runtime/0015-WebSockets.md).

## FFI gate [SECURITY-FFI-GATE]

`--no-ffi` gates foreign declarations, not libraries by name. SQLite and other
third-party C APIs are therefore disabled when their `extern fn` declarations
are present; there is no database-specific permission.

The sandbox pass checks all referenced identifiers in the parsed program,
including nested function and module bodies. It does not rely on a restricted
runtime archive or a post-link check.

## Unsafe mode [SECURITY-UNSAFE]

`--unsafe` is the one flag that removes a guarantee instead of adding a restriction. It enables quarantined Tier V4 unverified raw [output hooks](Targets.md#output-hooks-target-hook) ([TARGET-UNSAFE](Targets.md#unsafe-mode-target-unsafe), [SOFT-IR-TIER-V4](SoftCodedIR.md#73-the-4-tier-proof-carrying-verification-ladder-soft-ir-ladder)).

- **Verified soft-coded emitters and verified lowering hooks do NOT require `--unsafe` ([SOFT-IR-SEC-SANDBOX](SoftCodedIR.md#83-security-and-supply-chain-rules-soft-ir-security)).** Because they run purely inside [EXPAND-SANDBOX](ExpansionEngine.md#sandbox-expand-sandbox) with zero ambient authority and must pass the Mandatory Output Verification Gate ([SOFT-IR-GATE-MANDATORY](SoftCodedIR.md#74-mandatory-gate-policy-soft-ir-gate-mandatory)) in Osprey's proof kernel, they are permitted in safe builds and under `--sandbox`.
- `--unsafe` (and `--allow-unverified-target`) are off unless explicitly passed on the CLI. No environment variable, manifest key, target profile, source pragma or dependency package turns them on.
- `--unsafe` (or `--allow-unverified-target`) together with `--sandbox` or `--verify-output=strict` is a hard compile error that names both flags. The granular flags still apply in unsafe mode.
- Without `--unsafe`, `unsafe`-marked raw hooks are not applied and the program compiles from its Osprey bodies (or verified hooks), with one warning that counts the skipped raw hooks.

