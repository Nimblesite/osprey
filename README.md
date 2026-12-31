<p align="center">
  <img src="src/toolchain/website/src/assets/images/logo.png" alt="Osprey logo" width="120" />
</p>

# Osprey

<table align="center">
  <thead>
    <tr><th colspan="3">The Osprey repositories</th></tr>
    <tr><th>Repository</th><th>What lives there</th><th>Site</th></tr>
  </thead>
  <tbody>
    <tr><td><b><a href="https://github.com/Nimblesite/osprey">osprey</a></b> (you are here)</td><td>The language, compiler, runtime, language server, editor extensions and website</td><td><a href="https://www.ospreylang.dev/">ospreylang.dev</a></td></tr>
    <tr><td><b><a href="https://github.com/Nimblesite/osprey-native">osprey-native</a></b></td><td>One Osprey app, drawn with SwiftUI, WinUI, Android widgets or in the browser</td><td><a href="https://ospreynative.dev/">ospreynative.dev</a></td></tr>
    <tr><td><b><a href="https://github.com/Nimblesite/osprey-packages">osprey-packages</a></b></td><td>The package registry and package manager</td><td><a href="https://packages.ospreylang.dev/">packages.ospreylang.dev</a></td></tr>
    <tr><td><b><a href="https://github.com/Nimblesite/osprey-examples">osprey-examples</a></b></td><td>Complete example programs, tested against every compiler change</td><td><a href="https://www.ospreylang.dev/docs/examples/">Examples</a></td></tr>
    <tr><td><b><a href="https://github.com/Nimblesite/osprey-ai">osprey-ai</a></b></td><td>Python-flavor AI/ML packages, GPT-2 and the local coding model</td><td>&mdash;</td></tr>
    <tr><td><b><a href="https://github.com/Nimblesite/flosprey">flosprey</a></b></td><td>A port of the Flutter™ framework in Dart flavor, and the apps that run on it</td><td><a href="https://flosprey.dev/">flosprey.dev</a></td></tr>
    <tr><td><b><a href="https://github.com/Nimblesite/perception">perception</a></b></td><td>A music studio written in Osprey</td><td><a href="https://perceptionsynth.studio/">perceptionsynth.studio</a></td></tr>
  </tbody>
  <tfoot>
    <tr><td colspan="3"><code>make canaries</code> and <code>make split-canaries</code> test each one against this compiler.</td></tr>
  </tfoot>
</table>

Osprey is uncompromising: **safe, elegant and fast**, with no trade between them. It already runs real apps on Mac, Windows, iPhone and Android, web servers, and AI models on the GPU.

Write the logic once and the compiler checks all of it. Handlers decide where it runs: SwiftUI or WinUI, CPU or GPU, the real disk or a test.

Osprey is actively evolving. Try it on your own projects and see how it fits your work.

## Get started: install Osprey and run the examples

Install LLVM/clang, then Osprey:

```bash
# VS Code: the extension includes the compiler
code --install-extension nimblesite.osprey

# macOS or Linux, with Homebrew
brew install nimblesite/tap/osprey

# Windows, with Scoop
scoop bucket add nimblesite https://github.com/Nimblesite/scoop-bucket
scoop install osprey
```

Clone the examples and run one (on Windows, add `--memory=arc`):

```bash
git clone https://github.com/Nimblesite/osprey-examples
cd osprey-examples

# macOS and Linux: fetch the packages some examples use (needs git-lfs, node and uv)
# Before this, VS Code reports missing source roots
make setup

osprey src/osprey/examples/handlers/handlers.osp --run
```

`osprey program.osp --check` only checks a program, and `osprey program.osp --target=wasm32 --memory=arc --compile -o program.wasm` builds it for the web. See the [installation guide](https://www.ospreylang.dev/docs/installation/) for LLVM setup, supported platforms and verification.

## Examples

Complete programs to read and run, in **[osprey-examples](https://github.com/Nimblesite/osprey-examples)**:

| Example | What it shows |
| --- | --- |
| [Clean Architecture to-do](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/cleanarch_todo) | A to-do API where effects and handlers replace the request pipeline |
| [Git CMS](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/cms) | A CMS whose only database is a git repository, in TypeScript flavor |
| [Talon Bank server](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/talon/backend) | A SQLite ledger behind effect handlers, answering a JSON API |
| [Effect handlers](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/handlers) | The same programs in Osprey, Koka, OCaml, Eff and Effekt |
| [Graphics scenes](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/graphics) | Real-time scenes on Metal and Direct3D 12 |
| [iPhone counter](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/ios) | SwiftUI over Osprey logic |
| [Tensor backends](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/tensor_backends) | One effect, answered on the CPU or the GPU |
| [TUI API browser](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/tui) | A terminal browser over the live GitHub API |

[Every example](https://github.com/Nimblesite/osprey-examples#readme), including stateful HTTP, mixed syntax flavors, the AST map and profiling.

## A whole Flutter framework app, compiled by Osprey

<table align="center"><tr><td><img src="src/toolchain/website/src/assets/images/wonderous/colosseum.webp" width="160" alt="The Colosseum home screen of our Wonderous port, an illustration with poppies in front"></td><td><img src="src/toolchain/website/src/assets/images/wonderous/article.webp" width="160" alt="The Chichen Itza article, with a photo sliding under the text and a hidden artifact"></td><td><img src="src/toolchain/website/src/assets/images/wonderous/photos.webp" width="160" alt="The photo wall, with one photo of Chichen Itza in focus"></td><td><img src="src/toolchain/website/src/assets/images/wonderous/artifacts.webp" width="160" alt="The artifact carousel, showing a gold ring with a turquoise scarab"></td><td><img src="src/toolchain/website/src/assets/images/wonderous/timeline.webp" width="160" alt="The global timeline of the eight wonders, at 1450 CE"></td></tr></table>

This is our port of [Wonderous by gskinner](https://github.com/gskinnerTeam/flutter-wonderous-app): eight animated wonders, articles whose pictures move as you scroll, a photo wall with artifacts hidden in it, a searchable museum collection and a global timeline, in English and Chinese. **It is Dart-flavor Osprey, compiled to a native iPhone app. No Dart VM and no Flutter engine:** [Flosprey](https://flosprey.dev/) ports the framework to Osprey, and [FerroUI](https://github.com/wieslawsoltes/FerroUI) draws the frames.

**[▶ Watch the film](https://www.ospreylang.dev/docs/apps/#wonderous-a-flutter-framework-app-on-osprey)** · [Source](https://github.com/Nimblesite/flosprey/tree/main/src/osprey/examples/flosprey_wonderous)

<sub>Screens from the iPhone simulator. The port is still in progress. Wonderous is MIT, © 2022 gskinner.com; gskinner did not make or endorse this port. Photography from Unsplash, artwork from The Metropolitan Museum of Art's Open Access collection. Flutter and the related logo are trademarks of Google LLC. We are not endorsed by or affiliated with Google LLC.</sub>

## Write the logic once; the edge picks the disk

This is a package install, trimmed. `install` and `writeLock` ask for a logger and a file write with `perform`, but nothing passes them a disk or a logger:

```osprey
effect Files { write: fn(string, string) -> Result<int, string> }
effect Log { info: fn(string) -> Unit }

// Deep in the app: no disk or logger is passed in.
fn writeLock(lock) = match perform Files.write("osprey.lock", lock) {
    Success _ => "installed"
    Error { message: message } => "rolled back: ${message}"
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

## Find your way around

| Start here | What you will find |
| --- | --- |
| [osprey-examples](https://github.com/Nimblesite/osprey-examples) | Complete example programs. Start here to learn from working code |
| [src/osprey/examples/](src/osprey/examples/README.md) | Programs the compiler's own tests use: disciplines, proofs, the Python and Wasm targets, the test inventory, and programs the compiler must reject. Apps live in the split repositories above |
| [src/toolchain/crates/](src/toolchain/crates) | Rust compiler, type checker, code generation, formatter, language server and debugger |
| [src/osprey/packages/](src/osprey/packages/README.md) | Osprey libraries in every syntax flavor |
| [src/toolchain/compiler/runtime/](src/toolchain/compiler/runtime) | C runtime and GPU adapters |
| [src/toolchain/tree-sitter-osprey/](src/toolchain/tree-sitter-osprey) | Default-flavor grammar |
| [src/osprey/tests/](src/osprey/tests) | Default and ML language suites with shared golden output |
| [docs/](docs/README.md) | Specifications, delivery plans and contributor architecture |
| [src/toolchain/website/](src/toolchain/website) | Language guides, reference pages and public website |
| [src/toolchain/vscode-extension/](src/toolchain/vscode-extension/README.md) | Editor integration |
| [scripts/](scripts/README.md) | Build rules, validation, platform tooling and packaging support |
| [docs/book/](docs/book/README.md), [src/toolchain/benchmarks/](src/toolchain/benchmarks/README.md) | The Osprey book and measured comparisons |

The [repository map](docs/contributing/repository-map.md) explains the compilation pipeline, build entry points and where a change belongs. The [contributing guide](CONTRIBUTING.md) covers setup and coordination.

## Build and verify

```bash
make setup
make build
make test
make ci
```

Run these from the repository root. The compiler is written to `target/release/osprey`. The root Makefile defines every public target; their configuration and private steps live in `scripts/make/`.

[Hunt](src/toolchain/website/src/docs/hunt.md) finds inputs that crash a program: `make -C src/osprey/tests/hunt hunt FILE=src/osprey/tests/hunt/crash.osp HUNT_ARGS="--input-bytes 1 --max-time 10"` finds the input `"9"`, which triggers the demo's deliberate crash. Exit status 1 is expected; open the printed HTML report.

Work on it from any device: [the dev container](.devcontainer/README.md) is the Linux machine CI runs on, and [CLOUD-SETUP.md](CLOUD-SETUP.md) sets the repository up in Claude's cloud.

## Language

- **Effects** (algebraic effects): a function asks for what it needs; a handler supplies it. Swap the handler in a test and the function does not change. [Guide](src/toolchain/website/src/docs/algebraic-effects.md).
- **Types:** inferred, with algebraic data types, exhaustive matching and a `Result` for every failure.
- **Your syntax, one language:** every syntax flavor shares one compiler, type system and effects, and flavors mix in one project. Today that is Default (braces, `.osp`), ML (indentation, `.ospml`), [Python](https://www.ospreylang.dev/docs/flavors/#python-flavor) (`.py`) and [TypeScript](https://www.ospreylang.dev/docs/flavors/#typescript-flavor) (`.ts`); more flavors are on the way, and soon you will be able to bring your own syntax or invent one.
- **Arithmetic:** integer overflow and division by zero follow an explicit `Arith` policy. [Contract](docs/specs/language/0037-ArithmeticEffects.md).
- **Memory:** tracing GC by default. `--memory=arc` frees memory at known points with no pauses; `--memory=ownership` checks ownership at compile time. [Choosing one](docs/specs/compiler/0018-MemoryManagement.md#backend-selection-mem-backends).

[Talon Bank](https://github.com/Nimblesite/osprey-native/blob/main/src/osprey/examples/talon/README.md) shares its logic between web and mobile. [Issue Inbox](https://github.com/Nimblesite/osprey-native/blob/main/src/osprey/examples/mobile/README.md) runs the same state and screens on iOS and Android. [GPT-2](https://github.com/Nimblesite/osprey-ai/blob/main/src/osprey/examples/llms/gpt2/README.md), in [osprey-ai](https://github.com/Nimblesite/osprey-ai), runs on the CPU or the GPU by switching one handler.

[Feature status](src/toolchain/website/src/status.md) lists what works on each target and what is unfinished.

MIT licensed. See [LICENSE](LICENSE) and the [release workflow](.github/workflows/release.yml).
