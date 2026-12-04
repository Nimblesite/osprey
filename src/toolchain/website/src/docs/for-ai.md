---
layout: page
title: "Osprey for AI agents"
description: "Directives for AI coding agents: how to install, write, check, test and ship Osprey code, which repository owns what (compiler, Osprey Native, Osprey Packages, Perception), and how to report failures."
permalink: /docs/for-ai/
tags: [ai-agents, reference]
---

{% from "native-capture.njk" import capture %}

**This page is for AI coding agents.** It states rules and points to references. People should start at the [documentation home](/docs/).

## Directives

1. **Compile with `osprey`.** Never run Osprey source with `python`, `node`, `tsc` or another language's runtime, even when the file ends in `.py` or `.ts`.
2. **Check before you finish.** `osprey <file-or-project>` type-checks. Fix every error and every warning, then run it with `--run` or `osprey test`.
3. **Omit inferable type annotations.** Types are inferred (Hindley-Milner). A redundant annotation is a warning. Annotate only empty literals with no context, `extern` declarations and effect operation signatures.
4. **Model failure as `Result`.** There are no exceptions, no `null` and no panics. Return `Success`/`Error` and `match` on it; every `match` must cover every case.
5. **Keep data immutable.** Build new values; `update` returns a changed copy of a record. Mutable state lives only inside handlers.
6. **Put I/O behind effects.** Declare an `effect`, `perform` its operations, and answer them with a handler. Tests install a fake handler. The compiler rejects any operation no handler answers.
7. **Give integer arithmetic a policy.** `+`, `-`, `*`, `/` and `%` on runtime integers perform the `Arith` effect. Install a handler (see [arithmetic effects](/spec/0037-arithmeticeffects/)) or use `checkedAdd`/`checkedSub`/`checkedMul`.
8. **Use one flavor per file.** Pick the [syntax flavor](/docs/flavors/) the project already uses. Python-flavor files start `# osprey: flavor=python`; TypeScript-flavor files start `// osprey: flavor=typescript` or are listed in `osprey.toml`.
9. **Use ported packages, not the originals.** In Python flavor, `from numpy import …` imports Osprey's port. A library with no port is called through [Python interop](/docs/python/interop/), never imported directly.
10. **Format before you finish:** `osprey fmt <path>`.
11. **Report every compiler failure as a Bug.** See [report failures](#report-failures). Do not silently work around one.

{{ capture("/assets/images/guides/python-effect-error.png", "A Python-flavor file performs Log.write with no handler; osprey --run fails at 8:4: Nothing handles Log.write at program entry. Put the code that performs it inside a handler for Log with an arm for write. Exit 1.", "Directive 6 in action: an operation with no handler does not compile.", 1440, 920) }}

## The platform

| Repository | What it is | Use it when |
| --- | --- | --- |
| [Nimblesite/osprey](https://github.com/Nimblesite/osprey) | The language: compiler, runtime, standard library, language server, VS Code extension, proof kernel, the `@osprey/*` packages in `src/osprey/packages/`, this website | Writing any Osprey program |
| [Nimblesite/osprey-native](https://github.com/Nimblesite/osprey-native) | Osprey Native: the `@osprey/native` UI framework and its hosts (SwiftUI, WinUI, Android, FerroUI, web), plus its apps (Issue Inbox, Talon Bank, Storage, Osprey Agent) | Building a desktop, mobile or web app with a UI |
| [Nimblesite/osprey-packages](https://github.com/Nimblesite/osprey-packages) | Osprey Packages: the `osprey-pkg` client and the registry at [packages.ospreylang.dev](https://packages.ospreylang.dev/) | Adding, locking or publishing dependencies |
| [Nimblesite/perception](https://github.com/Nimblesite/perception) | Perception: a music studio (DAW) written in Osprey, built on Osprey Native | Audio and synthesis work; an example of a large Osprey app |
| Vigil (not public yet) | A Mac and iPhone security investigation app built on Osprey Native | — |

Dependencies point one way: Osprey Native, Osprey Packages and Perception depend on the compiler; the compiler depends on none of them. A change to the compiler that breaks one of them is fixed in that repository. Each has its own `AGENTS.md`; read it before editing there.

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
| `osprey f.osp --flavor python` | Force a flavor: `default`, `ml`, `python`, `typescript` |
| `osprey hunt <file>` | Search for crashing inputs with KLEE ([guide](/docs/hunt/)) |
| `osprey --docs <project> --docs-dir out` | Generate API documentation ([guide](/docs/documentation/)) |
| `osprey --hover <name>` | Print a builtin's signature and documentation |
| `osprey lsp` | Start the language server |
| `osprey-pkg add <name>` | Add a package and lock it ([guide](/docs/package-manager/)) |

Errors go to stderr as `file:line:column: message`, and the exit status is non-zero.

{{ capture("/assets/images/guides/python-type-error.png", "A Python-flavor file prints 1 + \"two\"; osprey --run fails at 3:10: The types string and int do not match. Change one side so both have the same type. Exit 1.", "A diagnostic: the file, line and column, what is wrong, and how to fix it.", 1440, 920) }}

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
```

Unlisted `.py` and `.ts` files are ignored. Modules in any flavor import each other.

## Where to look

| Need | Go to |
| --- | --- |
| Syntax for each flavor | [Flavors](/docs/flavors/), [language specification](/spec/language/) |
| Every Python-flavor rule, rejected construct and diagnostic | [Python flavor for AI agents](/docs/python/for-ai/) |
| Effects and handlers | [Algebraic effects](/docs/effects/) |
| Builtin functions and types | [Functions](/docs/functions/), [types](/docs/types/), [keywords](/docs/keywords/), [operators](/docs/operators/) |
| What works today and its limits | [Feature status](/status/) |
| UI apps | [Osprey Native](https://ospreynative.dev/) |
| Proofs | [Formal verification](/docs/proofs/formal-verification/) |
| Runnable examples | [`src/osprey/examples/`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples) and the tests in [`src/osprey/tests/`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/tests) |
| A site index for agents | [/llms.txt](/llms.txt) |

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
