<p align="center">
  <img src="https://www.ospreylang.dev/assets/images/logo.png" alt="Osprey logo" width="96" />
</p>

# Osprey for VS Code

Osprey is a functional language for apps, backends, ML and mathematics. **Safe, elegant, fast.** Nothing panics, types are inferred, and it compiles through LLVM to native code.

<p align="center">
  <img src="https://media.githubusercontent.com/media/Nimblesite/osprey/main/src/toolchain/website/src/assets/images/blog/perception-timeline-studio.png" alt="Perception's timeline: a 14-track song, its piano roll, and the selected track's gain, pan and bus routing" width="820" />
</p>

[Perception](https://perceptionsynth.studio/), above, is a music studio written in Osprey. Below are more apps built with [Osprey Native](https://ospreynative.dev/) on macOS and Windows. [Try Osprey in your browser](https://www.ospreylang.dev/playground/).

<p align="center">
  <img src="https://media.githubusercontent.com/media/Nimblesite/osprey/main/src/toolchain/vscode-extension/media/showcase.gif" alt="Apps written in Osprey: the Casting Chromecast player and the Proof Workbench on macOS, then the signal-flow editor, Osprey Storage and Casting on Windows" width="820" />
</p>

## The language

- **Safe.** Failures are `Result` values you must handle. Matches must cover every case. Integer overflow follows a policy you choose.
- **Elegant.** Types are inferred. Effects replace plumbing. Concurrent code needs no `async`.
- **Fast.** Native binaries, no VM, no JIT warm-up. Effect handlers are picked at compile time.

Declare what your code needs with `effect`. Supply it with `handle`. The app gets the real disk; the test gets a full one:

```osprey
effect Files { write: fn(string, string) -> Result<int, string> }

fn install(name) = match perform Files.write("osprey.lock", "${name} = 2") {
    Success _ => "installed"
    Error { message: error } => "rolled back: ${error}"
}

let shipped = {
    handle Files { write path text => writeFile(path, text) }
    install("serde")
}
print(shipped)

test("a full disk rolls back", fn() => {
    handle Files { write _ _ => Error { message: "disk full" } }
    expect(install("serde"), "rolled back: disk full")
})
```

Drop the `Error` case or the handler and it won't compile. Prefer another syntax? Pick a [flavor](https://www.ospreylang.dev/docs/flavors/): ML, Python, TypeScript or Dart.

> Osprey is actively evolving. Assess the risks before relying on it in production.

## Debug

Press `F5`. Breakpoints, stepping, the call stack and variables work on your Osprey source, through LLDB-DAP. You can debug a single test from the Testing view. Fiber and effect-handler views are still to come.

## Profile

<p align="center">
  <img src="https://media.githubusercontent.com/media/Nimblesite/osprey/main/src/toolchain/vscode-extension/media/profiler.gif" alt="Run and Profile CPU on busy.osp: the live sample count runs in the status bar, the Osprey Profiler opens with samples, duration and a flame graph, and the source shows each function's share of the samples" width="960" />
</p>

**Run & Profile CPU** on the open file, or attach to a running program. You get a flame graph, and the source shows each hot function's share of the time. [Watch the tutorial](https://www.ospreylang.dev/docs/profiling/). Memory profiling and Windows sampling are still to come.

## Also in the box

- **Language server:** errors across the whole repo, hover, go to definition, references, completion and formatting, from the compiler itself.
- **Tests:** run, cover, profile or debug any case from the Testing view. Skipped tests get flagged, never hidden.
- **Modules view:** every project in the workspace, with its namespaces, modules, members, source files and verified dependencies. Sort it or filter by name.
- **Hunt for bugs:** KLEE searches for inputs that break your program and marks them in the source. [Details](https://www.ospreylang.dev/docs/hunt/).
- **Osprey Midnight theme:** pick it under **Preferences: Color Theme**.
- **Packages:** add and remove [Osprey packages](https://packages.ospreylang.dev/) from the Command Palette. `osprey.packages.registry` picks another registry.

## Requirements

The compiler ships inside the extension. To build and run programs, install LLVM (`brew install llvm`, or `scoop install llvm mingw` on Windows); to debug, add `lldb-dap`. For `osprey` on your command line:

```bash
brew install nimblesite/tap/osprey                                                                # macOS / Linux
scoop bucket add nimblesite https://github.com/Nimblesite/scoop-bucket && scoop install osprey    # Windows
```

[Website and docs](https://www.ospreylang.dev) · [Source and issues](https://github.com/Nimblesite/osprey) · [License](https://github.com/Nimblesite/osprey/blob/main/src/toolchain/vscode-extension/LICENSE)
