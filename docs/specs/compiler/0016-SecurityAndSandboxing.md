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

`--unsafe` is the one flag that removes a guarantee instead of adding a restriction. It lets [output hooks](Targets.md#output-hooks-target-hook) replace the compiler's output for the functions and expressions that carry them ([TARGET-UNSAFE](Targets.md#unsafe-mode-target-unsafe)).

- It is off unless the flag is on the command. Nothing else turns it on.
- `--unsafe` together with `--sandbox` is an error that names both flags. The granular flags still apply in unsafe mode.
- Without the flag, hooks are not applied and the program compiles from its Osprey bodies, with one warning that counts them.

