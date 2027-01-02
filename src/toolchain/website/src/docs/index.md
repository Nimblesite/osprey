---
layout: page
title: Osprey documentation
description: "Install Osprey, write it in the syntax you know, and build native apps for Mac, Windows, iPhone and Android, web servers, and AI models on the GPU."
---

## Install Osprey, clone the examples, run one

**1. Install Osprey:**

```sh
# VS Code: the extension includes the compiler
code --install-extension nimblesite.osprey

# macOS and Linux, with Homebrew
brew install nimblesite/tap/osprey

# Windows, with Scoop
scoop bucket add nimblesite https://github.com/Nimblesite/scoop-bucket
scoop install osprey
```

Programs also need clang to build: [setup for each platform](/docs/installation/).

**2. Clone the [examples](/docs/examples/):**

```sh
git clone https://github.com/Nimblesite/osprey-examples
cd osprey-examples

# macOS and Linux: fetch the packages some examples use (needs git-lfs, node and uv)
# Before this, VS Code reports missing source roots
make setup
```

**3. Run one:**

```sh
osprey src/osprey/examples/handlers/handlers.osp --run
```

On Windows, add `--memory=arc`. In VS Code, open that file and choose **Compile and Run Osprey File** from the Command Palette.

```text
42
42
Hello, Ada!
Hello, Grace!
Hello, Ada!
```

## What Osprey is

Osprey is uncompromising: **safe, elegant and fast**, with no trade between them. Code asks for what it needs, a handler decides what happens, and the compiler checks every request is handled.

## Start

- **[Install Osprey](/docs/installation/)** on macOS, Linux or Windows, or **[try the Playground](/playground/)** to write and run Osprey online with no install.
- **[Build your first app](/docs/my-first-app/)**: an app in VS Code that finds the subscriptions in your bank statement, step by step, with video.
- **[Examples](/docs/examples/)**: Perception, Vigil, Flosprey and more on film, and complete programs to run.
- **[Tutorials](/docs/tutorials/)**: real programs, on video.
- **[For AI agents](/docs/for-ai/)**: rules, commands and an index of the platform.

## Write it your way: flavors

One language, written in the syntax you know. Today: **Default** (braces), **ML** (indentation), **Python** and **TypeScript**. **Dart** is in preview: try it in the [Playground](/playground/). So is **[Clojure](/docs/clojure/)**, for single-file programs. More flavors are on the way, and soon you will be able to bring your own syntax or invent one. Write in the syntax you know, use packages ported from your language's ecosystem (NumPy, PyTorch, Transformers, Express), and mix flavors in one project. **[Flavors →](/docs/flavors/)**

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
- **[Effects and handlers](/docs/effects/)** (typed effects): declare what code needs (files, HTTP, logs) and swap implementations in tests without mocks.
- **[Resumptions](/docs/resumptions/)**: pause, wrap, or stop a function mid-flight with `control` and `resume`.
- **[Reactive signals](/docs/reactive-signals/)**: state that updates what depends on it.

## Test, profile, ship

- **[Testing](/docs/testing/)**: run your real code against fake services; filter, coverage and VS Code.
- **[Profiling](/docs/profiling/)**: find hot functions and lines in VS Code; check for leaks.
- **[Hunt for bugs](/docs/hunt/)**: find inputs that crash your program.
- **[Document your modules](/docs/documentation/)**: API references and tested examples from doc comments.
- **[Deezl](/docs/deezl/)**: define a small language and get a compiler from it to Osprey.

## Proofs

Osprey has its own proof kernel. It checks theorems that you write or import, and tests compare its answers with Lean's.

- **[Formal verification](/docs/proofs/formal-verification/)** · **[Dependent types](/docs/proofs/dependent-types/)** · **[Kernel, Workbench and Mathlib](/docs/proofs/)**

## Reference

**[Functions](/docs/functions/)** · **[Types](/docs/types/)** · **[Operators](/docs/operators/)** · **[Keywords](/docs/keywords/)** · **[Specification](/spec/)** · **[Feature status](/status/)** · **[Releases](/docs/releases/)**

Osprey is actively evolving. Try it on your own projects and see how it fits your work.
