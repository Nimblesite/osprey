---
layout: page
title: "What runs on Osprey?"
description: "See where Osprey apps run, from native desktop and mobile interfaces to web servers, WebAssembly and GPT-2 on Metal and OpenCL. Check platform limits before you build."
permalink: /docs/apps/
tags: [applications, platforms, native, servers, ai, wasm]
---

Osprey runs Perception’s audio engine, the Osprey package registry and GPT-2. It compiles ahead of time to native code or WebAssembly.

<p><a class="btn btn-primary" href="/docs/examples/">See the examples, with source <span aria-hidden="true">→</span></a></p>

| You want to run | Where it runs | Already running |
| --- | --- | --- |
| [Desktop apps](#desktop-and-mobile-apps-osprey-native) | macOS, Windows, Linux | [Perception](https://perceptionsynth.studio/), a music studio |
| [Mobile apps](#desktop-and-mobile-apps-osprey-native) | iPhone, Android | [Issue Inbox](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples/mobile) |
| [Web servers](#web-servers) | Native executables | The [package registry](https://packages.ospreylang.dev/) |
| Command-line tools | Native executables | [`osprey-pkg`](/docs/package-manager/), the package manager |
| [AI models](#ai-and-machine-learning) | CPU, or GPU through Metal or OpenCL | [GPT-2](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/examples/llms/gpt2) |
| [Browser programs](#webassembly) | Any modern browser | The [WebAssembly demo](/wasm/) |

## Desktop and mobile apps: Osprey Native

With [Osprey Native](https://ospreynative.dev/), you write the state, logic and screens once. SwiftUI draws them on Mac and iPhone, WinUI on Windows and Android's own views on Android. An app can draw on a GPU canvas instead, as Perception does.

Already have a Swift or Kotlin app? Compile only the logic to a [C library](/docs/c-abi/) and call it.

## Web servers

Compile an HTTP or WebSocket server to one executable. The [Express tutorial](/docs/tutorials/express-typescript/) uses Osprey’s TypeScript syntax flavor. A route asks for data through a [typed effect](/docs/effects/). A handler can query a database in production or return sample rows in a test.

## AI and machine learning

[GPT-2](/docs/python/#local-llms) generates text from published Hugging Face weights. A tensor handler selects the CPU, Metal or OpenCL. In the [Apple M4 Max measurements](/blog/2026-10-12-gpt2-on-the-gpu-surface/#where-acceleration-helps-today), a training step took 7.6 seconds on Metal and 25.2 on the CPU. Generating 20 tokens was slightly faster on the CPU.

## WebAssembly

Add `--target=wasm32` to build a module for a browser or a WASI runtime:

```sh
osprey hello.osp --target=wasm32 --compile -o hello.wasm
```

Run the examples in the [Playground](/playground/) without installing anything.

## What does not run yet

- **Unported Python and TypeScript programs.** A [flavor](/docs/flavors/) is Osprey in familiar syntax. Packages need an Osprey port, or [Python interop](/docs/python/) to call CPython.
- **Built-in HTTP servers on phones or in a browser.** Mobile apps use the platform's own networking.
- **Resumable (`control`) effects outside native executables.** Other handlers work on every target.
- **GPU kernels on phones or in WebAssembly.** They run on the CPU there.

[Feature status](/status/) has the full list for each target.
