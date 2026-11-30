<p align="center">
  <img src="src/toolchain/website/src/assets/images/logo.png" alt="Osprey logo" width="120" />
</p>

# Osprey

A functional language built on three pillars: **safety, elegance and performance**. It is algebraic with no panics, so failures are `Result` values you must handle; inferred types and **algebraic effects** express more program with less text; and it compiles through LLVM to native code. Write your application logic once; handlers connect it to storage, platform services and deterministic tests.

Osprey is actively evolving. Try it on your projects, validate it against your workload, and assess the risks before relying on it in production. It compiles through LLVM to native binaries, WebAssembly and C ABI libraries for iOS, macOS and Android.

## Write the logic once; the edge picks the disk

This is a package install, trimmed. `install` and `writeLock` ask for a logger and a file write with `perform`, but nothing passes them a disk or a logger:

```osprey
effect Files { write: fn(string, string) -> Result<int, string> }
effect Log { info: fn(string) -> Unit }

// Deep in the app: no disk or logger is passed in.
fn writeLock(lock) = match perform Files.write("osprey.lock", lock) {
    Success _ => "installed"
    Error { message } => "rolled back: ${message}"
}
fn install(name) = {
    perform Log.info("resolving ${name}")
    writeLock("${name} = 2")
}

// The app's edge picks the real disk and logger, once.
let shipped = {
    handle Files { write path text => writeFile(path, text) }
    handle Log { info text => print("log: ${text}") }
    install("serde")
}
print(shipped)

// A test swaps in a full disk. The app code does not change.
test("a full disk rolls back", fn() => {
    handle Files { write _ _ => Error { message: "disk full" } }
    handle Log { info text => expect(text, "resolving serde") }
    expect(install("serde"), "rolled back: disk full")
})
```

```text
log: resolving serde
installed
ok 1 - a full disk rolls back
1..1
# tests=1 passed=1 failed=0 skipped=0
```

The program's edge installs the real disk and logger once, and every function below it uses them. The test installs a disk that is always full and a logger that checks what was logged; the app code is unchanged and no file is touched. Types are inferred, the `match` must cover both `Success` and `Error`, and removing a handler is a compile error.

Read the [effects guide, including the ML version](https://www.ospreylang.dev/docs/effects/), or [try Osprey online](https://www.ospreylang.dev/playground/).

## Get started

Install LLVM/clang, then install Osprey:

```bash
# macOS or Linux, with Homebrew
brew install nimblesite/tap/osprey

# Windows, with Scoop
scoop bucket add nimblesite https://github.com/Nimblesite/scoop-bucket
scoop install osprey
```

```bash
osprey program.osp --run
osprey program.osp --check
osprey program.osp --target=wasm32 --memory=arc --compile -o program.wasm
```

See the [installation guide](https://www.ospreylang.dev/docs/installation/) for LLVM setup, supported platforms and verification.

## Find your way around

| Start here | What you will find |
| --- | --- |
| [src/osprey/examples/](src/osprey/examples/README.md) | Runnable programs, Talon Bank, Issue Inbox and GPT-2 |
| [src/toolchain/crates/](src/toolchain/crates) | Rust compiler, type checker, code generation, formatter, language server and debugger |
| [src/osprey/packages/](src/osprey/packages/README.md) | Osprey libraries in every syntax flavor |
| [src/toolchain/compiler/runtime/](src/toolchain/compiler/runtime) | C runtime and GPU adapters |
| [src/toolchain/tree-sitter-osprey/](src/toolchain/tree-sitter-osprey) | Default-flavor grammar |
| [src/osprey/tests/](src/osprey/tests) | Default and ML language suites with shared golden output |
| [docs/](docs/README.md) | Specifications, delivery plans and contributor architecture |
| [src/toolchain/website/](src/toolchain/website) | Language guides, reference pages and public website |
| [src/toolchain/vscode-extension/](src/toolchain/vscode-extension/README.md), [src/toolchain/webcompiler/](src/toolchain/webcompiler) | Editor integration and online compiler |
| [scripts/](scripts/README.md) | Build rules, validation, platform tooling and packaging support |
| [docs/book/](docs/book/README.md), [src/toolchain/benchmarks/](src/toolchain/benchmarks/README.md) | The Osprey book and measured comparisons |

## Built with Osprey

These products live in their own repositories. `make downstream` lays each one's `main` beside this checkout and `make canaries` runs its tests against this compiler.

| Product | What it is |
| --- | --- |
| [Osprey Native](https://nimblesite.github.io/osprey-native/) | The app framework: one Osprey app drawn by SwiftUI, WinUI, Android, GPUI and the browser |
| [Osprey Packages](https://nimblesite.github.io/osprey-packages/) | The registry and package manager: locked, verified source packages |
| [Perception](https://nimblesite.github.io/perception/) | A music studio (DAW) with proved DSP, on `@osprey/synth` |

The [repository map](docs/contributing/repository-map.md) explains the compilation pipeline, build entry points and where a change belongs. The [contributing guide](CONTRIBUTING.md) covers setup and coordination.

## Build and verify

```bash
make setup
make build
make test
make ci
```

Run these from the repository root. The compiler is written to `target/release/osprey`. The root Makefile defines every public target; their configuration and private steps live in `scripts/make/`.

[Hunt](src/toolchain/website/src/docs/hunt.md) explores symbolic inputs with KLEE: `make -C src/osprey/tests/hunt hunt FILE=src/osprey/tests/hunt/crash.osp HUNT_ARGS="--input-bytes 1 --max-time 10"` finds input `"9"` and reproduces the demo's deliberately planted C abort. Open the printed HTML report; exit status 1 is expected.

## Language and applications

- **Effects:** typed requests, reusable value handlers, native single-shot control operations and static interpretation. [Guide](src/toolchain/website/src/docs/algebraic-effects.md).
- **Types:** inference, algebraic data types, exhaustive matching and explicit `Result` failures.
- **Any syntax, one language:** every flavor's concrete syntax tree lowers into one canonical AST, so types, effects and project modules are shared. Default braces (`.osp`), ML layout (`.ospml`) and the [Python flavor](https://www.ospreylang.dev/docs/python/flavor/) (`.py`, Osprey that looks like Python) ship today and mix in one project.
- **Arithmetic:** integer faults require an explicit `Arith` policy. [Contract](docs/specs/language/0037-ArithmeticEffects.md).
- **Native concurrency and memory:** isolated fibers; tracing GC by default, or reference counting with `--memory=arc`. Use `--memory=ownership` for compile-time ownership checking.

GC is the native default to avoid ARC's per-ownership-change reference-count work, at the cost of deferred reclamation and collection pauses. Choose ARC for prompt reclamation, Windows or allocating fibers; neither backend is universally faster. See [memory choices and limits](docs/specs/compiler/0018-MemoryManagement.md#backend-selection-mem-backends).

[Talon Bank](src/osprey/examples/talon/README.md) shares web and mobile application logic; [Issue Inbox](src/osprey/examples/mobile/README.md) shares iOS and Android state, UI descriptions and platform commands. Native hosts execute mobile SQL and HTTP commands and return completion events. [GPT-2](src/osprey/examples/llms/gpt2/README.md) uses two static tensor handlers for host lists and the GPU surface.

Multi-shot (`many`) continuations run on every target, WebAssembly included, with identical output. A `once` control continuation outside a `many` region requires native execution; WebAssembly and mobile reject that capability by name, and support value handlers, static discharge and `many` regions. Full scoped effect rows and owned escaping continuations remain unfinished. See [feature status](src/toolchain/website/src/status.md), [specifications](docs/specs/README.md) and [active plans](docs/plans/) for the precise limits.

MIT licensed. See [LICENSE](LICENSE) and the [release process](docs/RELEASING.md).
