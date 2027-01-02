---
layout: page
title: "Osprey for AI agents"
description: "Directives and an index for AI coding agents: install, write, check, test and ship Osprey code in any flavor (Default, ML, Python, TypeScript, Dart, Clojure), which repository owns what (compiler, Osprey Native, Osprey Packages, Perception), and how to report failures."
permalink: /docs/for-ai/
audience: ai
tags: [ai-agents, reference]
---

**This page is for AI coding agents.** It gives directives and indexes every Osprey resource. It has no images or videos. People should start at the [documentation home](/docs/).

## Directives

1. **Compile with `osprey`.** Never run Osprey source with `python`, `node`, `tsc`, `dart` or another language's runtime, even when the file ends in `.py`, `.ts` or `.dart`.
2. **Check before you finish.** `osprey <file-or-project>` type-checks. Fix every error and every warning, then run it with `--run` or `osprey test`.
3. **Omit inferable type annotations.** Types are inferred (Hindley-Milner). A redundant annotation is a warning. Annotate only empty literals with no context, `extern` declarations and effect operation signatures.
4. **Model expected failure as `Result<T, E>`.** Return `Success { value }` or `Error { message }` and match each reachable outcome explicitly when decoding the result.
5. **Keep data immutable.** Build new values; `update` returns a changed copy of a record. Mutable state lives only inside handlers.
6. **Put I/O behind effects.** Declare an `effect`, `perform` its operations, and answer them with a handler. Tests install a fake handler ([testing](/docs/testing/)). The compiler rejects any operation no handler answers.
7. **Handle arithmetic faults at the expression boundary.** Use `try` in Default and ML or `attempt` in Python, TypeScript and Dart. See [arithmetic policy](#arithmetic-policy).
8. **Use one flavor per file.** Pick the [syntax flavor](/docs/flavors/) the project already uses. Python-flavor files start `# osprey: flavor=python`; TypeScript-flavor files start `// osprey: flavor=typescript` or are listed in `osprey.toml`; Dart-flavor files start `// osprey: flavor=dart` or are listed in `dart_sources`. A Clojure program is one `.clj` file, outside any project.
9. **Use ported packages, not the originals.** In Python flavor, `from numpy import …` imports Osprey's port. A library with no port is called through [Python interop](/docs/python/), never imported directly.
10. **Format before you finish:** `osprey fmt <path>`.
11. **Report every compiler failure as a Bug.** See [report failures](#report-failures). Do not silently work around one.

**[C ABI integration](/docs/c-abi/)** — fetch third-party libraries and matching headers from upstream at a pinned revision. Avoid vendoring them. Keep the download and build products outside version control.

## The platform

| Repository | What it is | Use it when |
| --- | --- | --- |
| [Nimblesite/osprey](https://github.com/Nimblesite/osprey) | The language: compiler, runtime, standard library, language server, VS Code extension, proof kernel, the `@osprey/*` packages in `src/osprey/packages/`, this website | Writing any Osprey program |
| [Nimblesite/osprey-native](https://github.com/Nimblesite/osprey-native) | Osprey Native: the `@osprey/native` UI framework and its hosts (SwiftUI, WinUI, Android, FerroUI, web), plus its apps and the Proof Workbench | Building a desktop, mobile or web app with a UI |
| [Nimblesite/osprey-packages](https://github.com/Nimblesite/osprey-packages) | Osprey Packages: the `osprey-pkg` client and the registry at [packages.ospreylang.dev](https://packages.ospreylang.dev/) | Adding, locking or publishing dependencies |
| [Nimblesite/osprey-examples](https://github.com/Nimblesite/osprey-examples) | Complete example programs (servers, a CMS, graphics, an iPhone app), tested against every compiler change ([index](/docs/examples/)) | Looking for a working program to learn from or copy |
| [Nimblesite/perception](https://github.com/Nimblesite/perception) | Perception: a music studio (DAW) written in Osprey, built on Osprey Native | Audio and synthesis work; an example of a large Osprey app |
| [Nimblesite/vigil](https://github.com/Nimblesite/vigil) | Vigil: a Mac and iPhone security investigation app built on Osprey Native | An example of an app that treats all its input as hostile |

Dependencies point one way: Osprey Native, Osprey Packages and Perception depend on the compiler; the compiler depends on none of them. A change to the compiler that breaks one of them is fixed in that repository. Each repository has its own `AGENTS.md`; read it before editing there.

## Install

```sh
brew install nimblesite/tap/osprey          # macOS and Linux
scoop bucket add nimblesite https://github.com/Nimblesite/scoop-bucket
scoop install osprey                        # Windows
osprey --version
```

Native builds need LLVM clang 15 or newer on `PATH`, or set `OSPREY_CC`. [Install Osprey](/docs/installation/) covers each platform. In a checkout of the compiler repository, `make build` builds everything and puts the compiler at `target/release/osprey`.

## Commands

| Command | Does |
| --- | --- |
| `osprey f.osp` | Type-check only. Nothing runs |
| `osprey f.osp --run` | Compile and run; the exit status is the program's |
| `osprey f.osp --compile -o app` | Build a native executable |
| `osprey build [dir]` | Build the project whose `osprey.toml` is in `dir` |
| `osprey test [path] [--filter name] [--coverage]` | Run tests (`*.test.osp`, `*.test.ospml`, `*.test.py`, `*.test.ts`) |
| `osprey fmt [--check] <path…>` | Format, or check formatting |
| `osprey f.osp --warnings-as-errors` | Fail on any warning |
| `osprey f.osp --memory=gc\|arc\|ownership` | Pick memory management. `gc` is the default; Windows native builds need `arc` |
| `osprey f.osp --target=wasm32` | Build WebAssembly. Also `ios`, `ios-sim`, `macos`, `android-arm64`, `android-x64`, `linux-x64`, `linux-arm64`, `windows-x64`, `python` |
| `osprey f.osp --run --sandbox` | Deny network, file system, process and FFI access (or `--no-http`, `--no-websocket`, `--no-fs`, `--no-ffi`) |
| `osprey f.osp --flavor python` | Force a flavor: `default`, `ml`, `python`, `typescript`, `dart` |
| `osprey hunt <file>` | Search for crashing inputs with KLEE ([guide](/docs/hunt/)) |
| `osprey --docs <project> --docs-dir out` | Generate API documentation ([guide](/docs/documentation/)) |
| `osprey --hover <name>` | Print a builtin's signature and documentation |
| `osprey f.osp --ast-json` | Print the canonical AST and comments a type-discipline checker receives, as one JSON line, the same tree in every flavor |
| `osprey lsp` | Start the language server |
| `osprey-pkg add <name>` | Add a package and lock it ([guide](/docs/package-manager/)) |

Errors go to stderr as `file:line:column: message`, and the exit status is non-zero.

## Talking to the outside world

These Python-flavor examples use Osprey built-ins. Start your script with `# osprey: flavor=python`. See the [built-ins reference](/spec/0012-built-infunctions/) and [iterator reference](/spec/0010-loopconstructsandfunctionaliterators/).

| Built-in | Python-flavor example |
| --- | --- |
| `args() -> List<string>` | `argv = args()` |
| `listGet(items: List<T>, index: int) -> Result<T, IndexOutOfBounds>` | `first = listGet(args(), 0)` |
| `readFile(path: string) -> Result<string, string>` | `text = readFile("input.txt")` |
| `writeFile(path: string, text: string) -> Result<int, string>` | `written = writeFile("out.txt", "ready")` |
| `listDir(path: string) -> Result<List<string>, string>` | `entries = listDir(".")` |
| `makeDir(path: string) -> Result<int, string>` | `created = makeDir("out")` |
| `spawnProcess(command: string, callback: fn(int, int, string) -> Unit) -> Result<int, string>` | `started = spawnProcess("echo ready", on_event)` |
| `spawnArgv(program: string, args: List<string>, cwd: string, stdio: List<string>, callback: fn(int, int, string) -> Unit) -> Result<int, string>` | `started = spawnArgv("wc", ["-c", "--", path], "", ["null", "pipe", "pipe"], on_event)` |
| `awaitProcess(handle: int) -> Result<int, string>` | `status = awaitProcess(handle)` |
| `cleanupProcess(handle: int) -> Unit` | `cleanupProcess(handle)` |
| `lines(text: string) -> List<string>` | `parts = lines("a\nb")` |
| `split(text: string, separator: string) -> Result<List<string>, string>` | `parts = split("a,b", ",")` |
| `join(parts: List<string>, separator: string) -> string` | `text = join(["a", "b"], ",")` |
| `endsWith(text: string, suffix: string) -> bool` | `is_dir = endsWith(path, "/")` |
| `range(start: int, end: int) -> Iterator<int>` | `indexes = range(0, len(items))` |
| `filter(items: Iterator<T>, predicate: fn(T) -> bool) -> Iterator<T>` | `kept = filter(range(0, 5), lambda n: n >= 2)` |
| `map(items: Iterator<T>, transform: fn(T) -> U) -> Iterator<U>` | `text = map(range(0, 3), lambda n: f"{n}")` |
| `toList(items: Iterator<T>) -> List<T>` | `items = toList(range(0, 3))` |
| `forEach(items: Iterator<T>, visit: fn(T) -> Unit) -> Unit` | `forEach(range(0, 3), lambda n: print(n))` |
| `fold(items: Iterator<T>, initial: A, step: fn(A, T) -> A) -> A` | `last = fold(range(0, 3), 0, lambda _saved, n: n)` |

`listDir` returns full child paths relative to the supplied path when it is relative. Directory entries end in `/`. `makeDir` creates one directory, succeeds if it already exists, and requires its parent to exist. To loop over a list, use `for index in range(0, len(items)):` and match the result of `listGet(items, index)`. Use `fold` when the loop needs to carry a result forward.

A process callback receives `(handle, kind, text)` for stdout (1), stderr (2), and exit (3). Call `awaitProcess` for the exit status, then `cleanupProcess` to release the handle. Use `spawnProcess` for a trusted shell command and `spawnArgv` to pass file names or other arguments verbatim. Its three stdio modes are for stdin, stdout and stderr, in that order. An empty working directory string uses the current directory.

Run a script with arguments using `osprey count.py --run -- ./input`. `args()` contains the arguments after `--` in order, with no executable or script name. An integer returned from `main` becomes the exit status, subject to the operating system's status width. Other return types, including `Result`, yield status 0 in ordinary runs. Return a nonzero integer explicitly on failure.

### Run a command for each file

On macOS or Linux, this script runs `wc -c` on each non-directory entry. It returns 1 when a command or the directory listing fails and 2 when the directory argument is missing.

```python
# osprey: flavor=python
def on_event(_handle, kind, text):
    if kind == 1 or kind == 2:
        print(trim(text))
    else:
        pass

def count_file(failed, path):
    match spawnArgv("wc", ["-c", "--", path], "", ["null", "pipe", "pipe"], on_event):
        case Success(value=handle):
            status = unwrap_or(awaitProcess(handle), -1)
            cleanupProcess(handle)
            if status == 0:
                return failed
            else:
                return 1
        case Error(message=message):
            print(message)
            return 1

def count_entry(failed, entry):
    match entry:
        case Success(value=path):
            if endsWith(path, "/"):
                return failed
            else:
                return count_file(failed, path)
        case Error(message=_):
            return 1

def count_directory(directory):
    match listDir(directory):
        case Success(value=entries):
            indexes = range(0, len(entries))
            paths = map(indexes, lambda index: listGet(entries, index))
            return fold(paths, 0, count_entry)
        case Error(message=message):
            print(message)
            return 1

def main():
    match listGet(args(), 0):
        case Success(value=directory):
            return count_directory(directory)
        case Error(message=_):
            print("usage: count.py DIRECTORY")
            return 2
```

## Projects

A single file needs no project. For several files, write `osprey.toml`:

```toml
[project]
name = "tool"
source_roots = ["src"]
default_namespace = "tool"
entry = "src/main.osp"
python_sources = ["src/pricing.py"]      # Python-flavor files, listed explicitly
typescript_sources = ["src/routes.ts"]   # TypeScript-flavor files, listed explicitly
dart_sources = ["lib/widgets.dart"]      # Dart-flavor files, listed explicitly, imports before importers
```

Unlisted `.py`, `.ts` and `.dart` files are ignored. Modules in any flavor import each other.

## Arithmetic policy

`try` and `attempt` return `Result<T, ArithFault>` and stop at the first arithmetic fault. Choose `wrapAdd` for wrapping or `satAdd` for saturation. `checkedAdd`, `checkedSub` and `checkedMul` return a typed result for a single operation.

```python
# osprey: flavor=python
def cost(count, price):
    return attempt(lambda: count * price)
```

See the [arithmetic effects specification](/spec/0037-arithmeticeffects/) for the complete rules.

## Python flavor: rejected constructs

Python flavor is Python syntax over Osprey semantics. These are rejected; write the replacement.

| Python | Write instead |
| --- | --- |
| `import os`, `import json`, any unported package | built-in functions, or a [ported package](/docs/python/#python-packages) |
| `while`, `break`, `continue` | `for`, comprehensions, `fold`, recursion |
| `try`/`except`/`finally`, `raise` | return a `Result` |
| `async`, `await`, `yield` | fibers |
| methods, `__init__`, `self`, inheritance | free functions over records; `@union` for variants |
| reassignment, `+=`, field or index assignment | a new binding, `update(record, field=value)`, a fold |
| early `return` | a final `if`/`match` expression |
| truthiness (`if xs:`) | an explicit `bool`, such as `not isEmpty(xs)` |
| tuples and tuple unpacking | records |
| slices `xs[1:3]` | `take`, `drop`, `substring` |
| default, `*args`, `**kwargs` parameters | explicit parameters, records |
| format specs `f"{x:.2f}"` | plain `{x}` |
| `if __name__ == "__main__":` | `def main():` |

TypeScript flavor does not yet support classes, exceptions or `async`/`await`. Full contracts: [Python](/spec/0041-pythonflavorsyntax/), [TypeScript](/spec/0054-typescriptflavorsyntax/), [Dart](/spec/0057-dartflavorsyntax/).

## Dart flavor

Dart flavor is Dart 3 syntax over Osprey semantics, with no Dart VM and no `pub`. Keep ported Dart as close to the original as the compiler accepts. The full contract is the [Dart flavor specification](/spec/0057-dartflavorsyntax/); its first section maps every Dart construct to what Osprey compiles.

**Files.** Start a file with `// osprey: flavor=dart`. Add `// osprey: namespace=<ns>` and `// osprey: module=<Mod>` to name its module, or let `library name;` name the namespace. In a project, list every Dart file in `dart_sources`. `package:` imports resolve through `.dart_tool/package_config.json`; `dart:` imports are ignored.

**What Dart becomes.**

| Dart | Osprey |
| --- | --- |
| class with only `final` fields | record; methods are functions `Class_method(this, …)` |
| class whose fields are assigned | handle into a store effect `Class_Store` (`alloc`, `read`, `write`) |
| assigned static field or top-level variable | cell effect with `get` and `set` |
| `sealed class` + subclasses | union type |
| `abstract class` + subclasses | vtable record: fields plus one closure per method |
| `enum` | union of unit variants `Name_a` |
| `T?`, `null` | `Option<T>`, `None` |
| `throw`, `try`/`catch`, `e!`, list index | `dart_core::Errors::DartThrow` effect and its handler |
| `State<W>`, `setState` | `<State>_scope`, `<State>_snapshot`, `<State>_restore`, `<State>_empty` |
| `async`, `await`, `Future<T>` | dropped; `Future<T>` is `T` |
| `int` `+ - *` | `wrapAdd`, `wrapSub`, `wrapMul` |
| `%`, `~/` | `Arith`; wrap in `attempt(() => …)` |

**Calling Dart from Default or ML.**

1. Import the module: `import flutter::Widgets`, then `Widgets::name (…)`.
2. Handle throws where you want them to stop: `handle dart_core::Errors::DartThrow` with a `raise` arm.
3. `main` runs under every Dart store and `State` scope automatically.
4. Any other function a host calls (a C export of a library target) wraps its Dart work in `dartRun (\() => …)`. `dartRun` names no class, so a class that gains mutable state breaks no host.

**A stored callback** (a function-typed field) may perform every Dart runtime effect of the project, so its caller needs those handlers too.

**Wrong output without an error.** Check the open [Dart flavor issues](https://github.com/Nimblesite/osprey/issues?q=is%3Aissue+is%3Aopen+%22Dart+flavor%22) before relying on these: `list.add` on a local list ([#750](https://github.com/Nimblesite/osprey/issues/750)), collection writes inside loops ([#730](https://github.com/Nimblesite/osprey/issues/730)), `print` of a nullable value ([#749](https://github.com/Nimblesite/osprey/issues/749)), interpolating an object ([#741](https://github.com/Nimblesite/osprey/issues/741)), `%` on a negative number ([#735](https://github.com/Nimblesite/osprey/issues/735)), a redirecting constructor with defaulted named arguments ([#719](https://github.com/Nimblesite/osprey/issues/719)).

## Index

| Need | Go to |
| --- | --- |
| A site index for agents | [/llms.txt](/llms.txt) |
| Syntax for each flavor | [Flavors](/docs/flavors/), [language specification](/spec/language/) |
| One flavor | [Default](/docs/default/), [ML](/docs/ml/), [Python](/docs/python/), [TypeScript](/docs/typescript/), [Clojure](/docs/clojure/) |
| Dart flavor | [Dart flavor](/docs/dart/), [specification](/spec/0057-dartflavorsyntax/) |
| Error handling | [Error handling](/docs/error-handling/), [type system spec](/spec/0004-typesystem/#resultt-e--err-result), [arithmetic spec](/spec/0037-arithmeticeffects/) |
| Effects and handlers | [Effects and handlers](/docs/effects/), [Resumptions](/docs/resumptions/), [effects specification](/spec/0017-algebraiceffects/) |
| Guarantees and property tests | [Guarantees](/docs/guarantees/), [contracts specification](/spec/0058-contractsandverifiedcode/) |
| Builtin functions and types | [Functions](/docs/functions/), [types](/docs/types/), [keywords](/docs/keywords/), [operators](/docs/operators/) |
| What works today and its limits | [Feature status](/status/) |
| Every specification | [Specification index](/spec/) |
| Calling Python libraries, or Osprey from Python | [Python interop](/docs/python/) |
| Packages | [Package manager](/docs/package-manager/), [packages.ospreylang.dev](https://packages.ospreylang.dev/) |
| UI apps | [Osprey Native](https://ospreynative.dev/) |
| Music and audio | [Perception](https://perceptionsynth.studio/) |
| Proofs | [Formal verification](/docs/proofs/formal-verification/) |
| Tests, crash search, API docs, profiling | [Testing](/docs/testing/), [hunt](/docs/hunt/), [documentation](/docs/documentation/), [profiling](/docs/profiling/) |
| Making your own language | [Deezl](/docs/deezl/) |
| Runnable examples | [Examples](/docs/examples/), source in [osprey-examples](https://github.com/Nimblesite/osprey-examples); the compiler's tests are in [`src/osprey/tests/`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/tests) |
| The largest Python-flavor program | [GPT-2](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/examples/llms/gpt2/python) |

## Report failures

File a GitHub issue of type **Bug** on [Nimblesite/osprey](https://github.com/Nimblesite/osprey/issues) when:

- the compiler crashes, hangs or prints an internal error;
- it rejects a program these docs say is valid, or accepts one they say is invalid;
- a compiled program prints the wrong output, exits with the wrong status or crashes;
- a diagnostic is wrong, unclear or points at the wrong place;
- a documented command fails.

Procedure:

1. Reduce the failure to the smallest file that still reproduces it.
2. Search first: `gh issue list --repo Nimblesite/osprey --state open --search "<distinctive error text>"`. If one matches, comment your reproduction on it.
3. Otherwise write `report.md` with: summary (one sentence), environment (`osprey --version`, OS, `clang --version`), the exact command, the complete source, expected behavior, and actual stdout/stderr with the exit status.
4. `gh issue create --repo Nimblesite/osprey --type Bug --title "<flavor>: <short symptom>" --body-file report.md`
5. Put the issue URL in your report to the user, then continue with a documented alternative if one exists.

If `gh auth status` fails, say filing was blocked and include `report.md` in your reply.

## Before you finish

- [ ] `osprey <path>` reports no errors and no warnings.
- [ ] `--run` or `osprey test` gives the expected output and exit status.
- [ ] `osprey fmt --check <path>` passes.
- [ ] Every failure you hit has a Bug issue, and its URL is in your report.
