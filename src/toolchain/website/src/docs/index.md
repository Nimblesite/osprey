---
layout: page
title: Osprey documentation
description: "Install Osprey, run an example and learn how typed effects separate application logic from files, networks and databases. Build native apps, servers and GPU programs."
---

## Install Osprey, clone the examples, run one

**1. Choose one way to install Osprey.**

```sh
# VS Code: the extension includes the compiler
code --install-extension nimblesite.osprey

# macOS and Linux, with Homebrew
brew install nimblesite/tap/osprey

# Windows, with Scoop
scoop bucket add nimblesite https://github.com/Nimblesite/scoop-bucket
scoop install osprey
```

Native programs also need [clang for your platform](/docs/installation/).

**2. Clone the [examples](/docs/examples/).**

```sh
git clone https://github.com/Nimblesite/osprey-examples
cd osprey-examples

# macOS and Linux: fetch the packages some examples use (needs git-lfs, node and uv)
# Before this, VS Code reports missing source roots
make setup
```

**3. Run the handlers example.** On Windows, add `--memory=arc`.

```sh
osprey src/osprey/examples/handlers/handlers.osp --run
```

In VS Code, open the file and choose **Compile and Run Osprey File** from the Command Palette.

```text
42
42
Hello, Ada!
Hello, Grace!
Hello, Ada!
```

## What Osprey is

Osprey is a **safe, elegant and fast** functional programming language for apps, servers and GPU code. The compiler infers types, checks every branch of a match and builds native executables with LLVM.

[Typed algebraic effects](/docs/effects/) let your code ask for a file or a database. A handler decides what happens. Leave a request unhandled and the compiler tells you where.

## Start

- **[Install Osprey](/docs/installation/)** on macOS, Linux or Windows, or **[try the Playground](/playground/)** to write and run Osprey online with no install.
- **[Build your first app](/docs/my-first-app/)**: an app in VS Code that finds the subscriptions in your bank statement, step by step, with video.
- **[Examples](/docs/examples/)**: Perception, Vigil, Flosprey and more on film, and complete programs to run.
- **[Tutorials](/docs/tutorials/)**: real programs, on video.
- **[For AI agents](/docs/for-ai/)**: rules, commands and an index of the platform.

## Write it your way: flavors

A syntax flavor changes how you write Osprey. Mix [Default](/docs/default/), [ML](/docs/ml/), [Python](/docs/python/) and [TypeScript](/docs/typescript/) files in one project. [Dart](/docs/dart/) and [Clojure](/docs/clojure/) are in preview. Clojure supports single files. **[Flavors →](/docs/flavors/)**

## Build applications

**[See what runs on Osprey today →](/docs/apps/)**

- **[Osprey Native](/docs/apps/#desktop-and-mobile-apps-osprey-native)**: one app, drawn with SwiftUI, WinUI and Android's own widgets, or on a GPU canvas.
- **[C libraries and native hosts](/docs/c-abi/)** — Osprey Native, FerroUI, and a worked example fetching and linking SQLite from upstream.
- **[Vigil](/docs/examples/#vigil-what-is-your-mac-up-to)**: a Mac and iPhone security app, with [source](https://github.com/Nimblesite/vigil).
- **[Perception](/docs/examples/#perception-a-music-studio)**: a music studio where every sound is a patch you can open.
- **[Web servers](/docs/apps/#web-servers)**, **[AI on the CPU or GPU](/docs/apps/#ai-and-machine-learning)** and **[WebAssembly](/docs/apps/#webassembly)**.
- **[Packages](/docs/package-manager/)**: add dependencies, lock them, build offline.

## Core ideas

- **[Error handling](/docs/error-handling/)**: learn when to return a `Result`, stop at a handler or resume a continuation.
- **[Effects and handlers](/docs/effects/)** let a test simulate a failed write without touching the disk.
- **[Memory management](/docs/memory/)** covers tracing GC, Perceus ARC and compile-time ownership.
- **[Resumptions](/docs/resumptions/)**: pause, wrap, or stop a function mid-flight with `control` and `resume`.
- **[Reactive signals](/docs/reactive-signals/)**: state that updates what depends on it.

## Test, profile, ship

- **[Testing](/docs/testing/)**: write tests as ordinary Osprey, run them in VS Code or the Playground, filter cases and measure line coverage.
- **[Profiling](/docs/profiling/)**: find hot functions and lines in VS Code; check for leaks.
- **[Hunt for bugs](/docs/hunt/)**: find inputs that crash your program.
- **[Document your modules](/docs/documentation/)**: API references and tested examples from doc comments.
- **[Deezl](/docs/deezl/)**: define a small language and get a compiler from it to Osprey.

## Proofs

Osprey has its own proof kernel. It checks theorems that you write or import, and tests compare its answers with Lean's.

- **[Formal verification](/docs/proofs/formal-verification/)** · **[Dependent types](/docs/proofs/dependent-types/)** · **[Kernel, Workbench and Mathlib](/docs/proofs/)**

## Reference

**[Functions](/docs/functions/)** · **[Types](/docs/types/)** · **[Operators](/docs/operators/)** · **[Keywords](/docs/keywords/)** · **[Specification](/spec/)** · **[Feature status](/status/)** · **[Releases](/docs/releases/)**
