---
layout: page
mlTwins: manual
title: "Process handle (int)"
description: "An integer process ID returned by spawnProcess, used to wait for completion and release runtime resources."
---

`spawnProcess` returns `Result<int, string>`: the success value is the process ID used by `awaitProcess`, `killProcess` and `cleanupProcess`. There is no separate built-in `ProcessHandle` type. The required callback receives `(processID, eventType, data)`; event types are stdout (1), stderr (2) and exit (3).

## Example

```osprey
fn onEvent(_pid, kind, data) = print("${kind}: ${trim(data)}")
match spawnProcess("echo hello", onEvent) {
    Success { value } => {
        let exitCode = awaitProcess(value)
        cleanupProcess(value)
        print("exit: ${exitCode}")
    }
    Error { message: message } => print("Process failed: ${message}")
}
```

```osprey-ml
onEvent (_pid, kind, data) = print "${kind}: ${trim data}"
match spawnProcess "echo hello" onEvent
    Success value =>
        exitCode = awaitProcess value
        cleanupProcess value
        print "exit: ${exitCode}"
    Error message => print "Process failed: ${message}"
```

The callback prints output and exit events. The final line reports the `Result` that `awaitProcess` returns: `Success` with the status (`0` to `255` for a normal exit, `-N` for signal `N`), or `Error` for a dead handle. Call `cleanupProcess` after waiting. Cleanup of a running handle, `killProcess`, and the death of the Osprey program all end the tracked tree, including descendants that opened a new session or process group. On POSIX a descendant can leave that tree if its parent exits and the system reparents it before cleanup begins, as with a double-forked daemon. After `killProcess`, `awaitProcess` returns `Success(-9)`. The ML callback uses a flat three-argument signature to match the runtime slot.

## Without a shell (`spawnArgv` and `runArgv`)

`spawnArgv(program, args, cwd, stdio, callback)` starts `program` directly with `args` and no shell, inside `cwd` (`""` keeps the current directory), and returns a handle that `awaitProcess`, `killProcess` and `cleanupProcess` accept. The three `stdio` entries control stdin, stdout and stderr in that order. Use `"null"` for any stream, `"<path"` for stdin, and `"pipe"` or `">path"` for stdout and stderr. Relative paths resolve from the caller's working directory. Output files must be new, and spawning fails if a file already exists at the requested output path.

`runArgv(program, args, cwd)` runs `program` directly without a shell, waits until it exits without hanging on escaped grandchildren, and returns a capture handle read via `runStatus`, `runSignal`, `runStdout` and `runStderr`, then released once with `runFree`. `runStatus` returns `Success(code)` for normal exits and `Error` when a signal ended the run; `runSignal` returns `Success(0)` for normal exits or `Success(N)` for signal `N`.

```osprey
fn onEvent(_pid, kind, data) = print("${kind}: ${trim(data)}")
match spawnArgv("echo", ["hello"], "", ["null", "pipe", "null"], onEvent) {
    Success { value } => {
        let code = awaitProcess(value)
        cleanupProcess(value)
        print("exit: ${code}")
    }
    Error { message } => print("Failed: ${message}")
}
match runArgv("echo", ["captured"], "") {
    Success { value } => {
        let st = runStatus(value) ?: -1
        let sig = runSignal(value) ?: -1
        let out = trim(runStdout(value) ?: "")
        match runFree(value) {
            Success => print("status=${st} sig=${sig} out=${out}")
            Error { message } => print("Free failed: ${message}")
        }
    }
    Error { message } => print("Failed: ${message}")
}
```

```osprey-ml
onEvent (_pid, kind, data) = print "${kind}: ${trim data}"
match spawnArgv "echo" ["hello"] "" ["null", "pipe", "null"] onEvent
    Success value =>
        code = awaitProcess value
        cleanupProcess value
        print "exit: ${code}"
    Error message => print "Failed: ${message}"
match runArgv "echo" ["captured"] ""
    Success value =>
        st = runStatus value ?: -1
        sig = runSignal value ?: -1
        out = trim (runStdout value ?: "")
        match runFree value
            Success => print "status=${st} sig=${sig} out=${out}"
            Error message => print "Free failed: ${message}"
    Error message => print "Failed: ${message}"
```

Process spawning is a native capability; `--sandbox` rejects it. WebAssembly, mobile archive and Python-host targets do not provide it. See [Process Operations](/spec/0012-built-infunctions/#process-operations-builtin-process) for the full contract.
