<p align="center">
  <img src="https://www.ospreylang.dev/assets/images/logo.png" alt="Osprey logo" width="96" />
</p>

# Osprey

**A safe, elegant and fast programming language for apps, servers and GPU code.** It already runs a full DAW, phone apps, web servers and GPT-2. One install brings the compiler, debugger, profiler, tests and packages.

<p align="center">
  <a href="https://perceptionsynth.studio/"><img src="https://media.githubusercontent.com/media/Nimblesite/osprey/main/docs/assets/perception.gif" alt="Perception playing a 17-track song while a synth's knob is turned and a filter is cabled into its patch" width="820" /></a>
  <br><b><a href="https://perceptionsynth.studio/">Perception</a></b>: a full DAW
</p>

<p align="center">
  <a href="https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples"><img src="https://media.githubusercontent.com/media/Nimblesite/osprey/main/docs/assets/talon-bank.gif" alt="Talon Bank moving money on the web, Android and iPhone, and Issue Inbox on Android and iPhone" width="820" /></a>
  <br><b><a href="https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples">Talon Bank and Issue Inbox</a></b>: web, Android and iPhone, with <a href="https://ospreynative.dev/">Osprey Native</a>
</p>

## Typed effects: code asks, handlers decide

`save` asks for a write. The app's handler does it, and the test's handler fails it:

```osprey
effect Files { write: fn(string, string) -> Result<int, string> }

fn save(song) = match perform Files.write("song.txt", song) {
    Success _ => "saved"
    Error { message: message } => "not saved: ${message}"
}

let app = {
    handle Files { write path text => writeFile(path, text) }
    save("Phosphor Drift")
}
print(app)

test("a full disk is reported", fn() => {
    handle Files { write _ _ => Error { message: "disk full" } }
    expect(save("Phosphor Drift"), "not saved: disk full")
})
```

Forget a handler and it won't compile. Prefer another syntax? Write Osprey as [ML, Python, TypeScript or Dart](https://www.ospreylang.dev/docs/flavors/).

## In the extension

<p align="center">
  <img src="https://media.githubusercontent.com/media/Nimblesite/osprey/main/src/toolchain/vscode-extension/media/profiler.gif" alt="Profiling busy.osp: a flame graph opens and the source shows each function's share of the samples" width="820" />
</p>

- **Profile** CPU time, with the heat shown on your source.
- **Debug** with `F5`: breakpoints, stepping and variables.
- **Test** from the Testing view, with coverage.
- **[Hunt](https://www.ospreylang.dev/docs/hunt/)** for inputs that break your program.
- **[Packages](https://packages.ospreylang.dev/)** from the Command Palette, served by `https://packages-api.ospreylang.dev`.

## Get started

The compiler is included. Add LLVM: `brew install llvm` on a Mac, `scoop install llvm mingw` on Windows, or your Linux distribution's `clang`. Debugging also needs `lldb-dap`.

[Build your first app](https://www.ospreylang.dev/docs/my-first-app/) · [Try it online](https://www.ospreylang.dev/playground/) · [Docs](https://www.ospreylang.dev/docs/) · [Source and issues](https://github.com/Nimblesite/osprey)

Osprey is actively evolving: assess the risks before you rely on it in production.
