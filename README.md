<p align="center">
  <img src="src/toolchain/website/src/assets/images/logo.png" alt="Osprey logo" width="120" />
</p>

# Osprey

**Osprey is a safe, elegant and fast programming language for apps, servers and GPU code.** Write the logic once: [algebraic effects](#algebraic-effects-write-the-logic-once) let you swap what it runs on, SwiftUI or WinUI, CPU or GPU, and the compiler checks every side effect. It already runs a [full DAW](https://perceptionsynth.studio/), phone apps, web servers and GPT-2.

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

## Native apps, written in Osprey

<p align="center">
  <a href="https://perceptionsynth.studio/"><img src="src/toolchain/website/src/assets/images/blog/perception-timeline-studio.png" width="820" alt="Perception's timeline: a 14-track song called Phosphor Drift, with the piano roll below and the gain, pan and bus routing of the selected track on the right"></a>
</p>

Perception is a full DAW: timeline, piano roll, mixer and modular synthesis, all written in Osprey.

<table align="center">
  <tr>
    <td align="center"><img src="https://media.githubusercontent.com/media/Nimblesite/osprey-native/main/src/osprey/examples/agent/screenshot.png" height="250" alt="Osprey Agent on macOS: a finished coding task with a table of the files it changed, the new code and its token usage"></td>
    <td align="center"><img src="src/toolchain/website/src/assets/images/blog/casting-player-windows-searched.webp" height="250" alt="Casting on Windows: an audio player with a Chromecast selected"></td>
    <td align="center"><img src="src/toolchain/website/src/assets/images/mobile/issue-inbox-ios.webp" height="250" alt="Issue Inbox on iPhone: a searchable list of a repository's open GitHub issues"></td>
  </tr>
  <tr>
    <td align="center"><b><a href="https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples/agent">Osprey Agent</a></b><br>macOS</td>
    <td align="center"><b><a href="https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples/casting">Casting</a></b><br>Windows</td>
    <td align="center"><b><a href="https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples/mobile">Issue Inbox</a></b><br>iPhone</td>
  </tr>
</table>

These three are built with [Osprey Native](https://ospreynative.dev/). [See the examples](https://www.ospreylang.dev/docs/examples/).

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

## Flutter on Osprey, in the Dart syntax you already know

This whole app is Osprey code:

```dart
import 'package:flutter/material.dart';

void main() => runApp(const CounterApp());

class CounterApp extends StatefulWidget {
  const CounterApp({super.key});

  @override
  State<CounterApp> createState() => AppState();
}

class AppState extends State<CounterApp> {
  int count = 0;

  @override
  Widget build(BuildContext context) => MaterialApp(
    home: Scaffold(
      appBar: AppBar(title: const Text('Counter')),
      body: Center(child: Text('Pushed $count times')),
      floatingActionButton: FloatingActionButton(
        onPressed: () => setState(() { count++; }),
        child: const Icon(Icons.add),
      ),
    ),
  );
}
```

<img src="https://media.githubusercontent.com/media/Nimblesite/flosprey/main/docs/assets/wonderous.gif" width="130" align="right" alt="Our Wonderous port in the iOS Simulator, moving between Machu Picchu and the Taj Mahal">

[Flosprey](https://flosprey.dev/) is our port of the Flutter™ framework, written in the Dart [flavor](https://www.ospreylang.dev/docs/flavors/) (preview). This is our unfinished port of [Wonderous by gskinner](https://github.com/gskinnerTeam/flutter-wonderous-app), compiled to a native iPhone app with no Dart VM. [Watch the film](https://www.ospreylang.dev/docs/examples/#flosprey-flutter-apps-without-flutters-engine) or [read the source](https://github.com/Nimblesite/flosprey/tree/main/src/osprey/examples/flosprey_wonderous).

<sub>Wonderous is MIT, © 2022 gskinner.com; gskinner did not make or endorse this port. Photography from Unsplash, artwork from The Metropolitan Museum of Art's Open Access collection. Flutter and the related logo are trademarks of Google LLC. We are not endorsed by or affiliated with Google LLC.</sub>

<br clear="right">

## Algebraic effects: write the logic once

Osprey has algebraic effects. Think of dependency injection that the compiler checks: `perform` asks for a file write, and `handle` decides what does the writing. A handler can also stop the work or resume it.

```osprey
effect Files { write: fn(string, string) -> Result<int, string> }

fn save(song) = match perform Files.write("song.txt", song) {
    Success _ => "saved"
    Error { message: message } => "not saved: ${message}"
}

// The app writes to the real disk.
let app = {
    handle Files { write path text => writeFile(path, text) }
    save("Phosphor Drift")
}
print(app)

// The test gets a full disk. save() does not change.
test("a full disk is reported", fn() => {
    handle Files { write _ _ => Error { message: "disk full" } }
    expect(save("Phosphor Drift"), "not saved: disk full")
})
```

Delete the app's handler and the program does not compile: ``Nothing handles `Files.write` at program entry``. The same swap moves [GPT-2](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/examples/llms/gpt2) from the CPU to the GPU.

Read the [effects guide](https://www.ospreylang.dev/docs/effects/), or [try Osprey online](https://www.ospreylang.dev/playground/).

## Find your way around

| Start here | What you will find |
| --- | --- |
| [osprey-examples](https://github.com/Nimblesite/osprey-examples) | Complete programs to learn from |
| [src/osprey/examples/](src/osprey/examples/README.md) | Programs the compiler's own tests use, including ones it must reject |
| [src/toolchain/crates/](src/toolchain/crates) | The Rust compiler, formatter, language server and debugger |
| [src/osprey/packages/](src/osprey/packages/README.md) | Osprey libraries in every syntax flavor |
| [src/toolchain/compiler/runtime/](src/toolchain/compiler/runtime) | C runtime and GPU adapters |
| [src/toolchain/tree-sitter-osprey/](src/toolchain/tree-sitter-osprey) | Default-flavor grammar |
| [src/osprey/tests/](src/osprey/tests) | Default and ML language suites with shared golden output |
| [docs/](docs/README.md) | Specifications, plans and architecture |
| [src/toolchain/website/](src/toolchain/website) | The website, guides and reference |
| [src/toolchain/vscode-extension/](src/toolchain/vscode-extension/README.md) | Editor integration |
| [scripts/](scripts/README.md) | Build, validation and packaging |
| [docs/book/](docs/book/README.md), [src/toolchain/benchmarks/](src/toolchain/benchmarks/README.md) | The Osprey book and measured comparisons |

The [repository map](docs/contributing/repository-map.md) shows where a change belongs, and the [contributing guide](CONTRIBUTING.md) covers setup.

## Build and verify

```bash
make setup
make build
make test
make ci
```

Run these from the repository root. The compiler is written to `target/release/osprey`; `make help` lists every target.

[Hunt](src/toolchain/website/src/docs/hunt.md) finds inputs that crash a program: `make -C src/osprey/tests/hunt hunt FILE=src/osprey/tests/hunt/crash.osp HUNT_ARGS="--input-bytes 1 --max-time 10"` finds the input `"9"`, which triggers the demo's deliberate crash. Exit status 1 is expected; open the printed HTML report.

Work on it from any device: use [the dev container](.devcontainer/README.md) or [Claude's cloud](CLOUD-SETUP.md).

## Language

- **Types:** fully inferred, with algebraic data types and exhaustive matching. There are no exceptions and no `null`: a failure is a `Result` you have to handle.
- **Arithmetic:** overflow and division by zero never slip through. Wrap the formula in `try` and a fault becomes a `Result`, on the CPU or inside a GPU kernel. Leave one unhandled and the program does not compile. [Error handling](https://www.ospreylang.dev/docs/error-handling/).
- **Memory:** no manual memory management, and three models for the same source. [Choose one](https://www.ospreylang.dev/docs/memory/):
  - `--memory=gc`: tracing garbage collection, the default on macOS and Linux.
  - `--memory=arc`: Perceus reference counting. It frees each value at its last use, with no collection pauses or cycle collector. The default for phones and WebAssembly, and the one to pick on Windows.
  - `--memory=ownership`: the compiler finds one owner for every value, with no annotations and no run-time counting, and refuses a program where it can't.
- **Concurrency:** fibers and channels, with no separate `async` form of a function.
- **Guarantees** (experimental): add the `@osprey/bounded` package, write `@bound p in 0..100` above a function, and the compiler refuses any call outside that range. [Guide](https://www.ospreylang.dev/docs/guarantees/).
- **Syntax flavors:** one language in the syntax you know: Default (`.osp`), ML (`.ospml`), Python, TypeScript and Dart (preview). Mix them in one project. [Flavors](https://www.ospreylang.dev/docs/flavors/).

[Feature status](src/toolchain/website/src/status.md) lists what works on each target and what is unfinished.

MIT licensed. See [LICENSE](LICENSE) and the [release workflow](.github/workflows/release.yml).
