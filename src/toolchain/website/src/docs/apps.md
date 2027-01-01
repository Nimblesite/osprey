---
layout: page
title: "What runs on Osprey?"
description: "What you can run on Osprey today, and where: desktop and mobile apps, web servers, command-line tools, AI models on the CPU or GPU, and WebAssembly. Plus what does not run yet."
permalink: /docs/apps/
tags: [applications, platforms, native, servers, ai, wasm]
---

Desktop and mobile apps, web servers, command-line tools, AI models and browser programs. Osprey compiles each one ahead of time to native code or WebAssembly, with no virtual machine to install.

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

HTTP and WebSocket servers are built in and compile to one executable. [Express on Osprey](/docs/tutorials/express-typescript/) runs Express-style applications in TypeScript flavor. Storage sits behind an [effect](/docs/effects/), so tests can swap the real database for a fake.

## AI and machine learning

GPT-2 runs from its published Hugging Face weights: it generates text and takes training steps. It is written in Python flavor, on Osprey's ports of `numpy`, `torch` and `transformers`. One handler picks the CPU or the GPU, and [the model does not change](/blog/2026-10-12-gpt2-on-the-gpu-surface/#write-the-model-once). Larger [local models](/docs/flavors/#local-llms) are in progress.

## WebAssembly

Add `--target=wasm32` to build a module for a browser or a WASI runtime:

```sh
osprey hello.osp --target=wasm32 --compile -o hello.wasm
```

Nothing to install: try it in the [Playground](/playground/).

## What does not run yet

- **Unported Python and TypeScript programs.** A [flavor](/docs/flavors/) is Osprey in familiar syntax. Packages need an Osprey port, or [Python interop](/docs/python/interop/) to call CPython.
- **Built-in HTTP servers on phones or in a browser.** Mobile apps use the platform's own networking.
- **Resumable (`control`) effects outside native executables.** Other handlers work on every target.
- **GPU kernels on phones or in WebAssembly.** They run on the CPU there.

[Feature status](/status/) has the full list for each target.
