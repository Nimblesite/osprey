---
layout: page
title: "Build applications with Osprey"
description: "What runs on Osprey today: native apps on Mac, Windows, iPhone and Android with Osprey Native, the Vigil security app, the Perception music studio, web servers, AI models on the GPU and WebAssembly."
permalink: /docs/apps/
tags: [applications, native, perception, vigil, packages, wasm]
---

Every app below is written in Osprey and runs today. The film shows them: Talon Bank on web, Android and iPhone, Issue Inbox, Storage, Vigil, Metal scenes, Prism and the Proof Workbench, with Windows shots from the WinUI host.

<figure class="video video-embedded">
  <video controls playsinline preload="none" poster="/assets/videos/osprey-showcase-poster.jpg" width="1920" height="1080" aria-label="Osprey showcase: apps built with Osprey running on web, Android, iPhone, macOS, Windows and the GPU">
    <source src="/assets/videos/osprey-showcase.mp4" type="video/mp4">
  </video>
  <figcaption>Osprey showcase. Music: “Raving Energy” by Kevin MacLeod (incompetech.com), <a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>.</figcaption>
</figure>

## Desktop and mobile apps: Osprey Native

[Osprey Native](https://ospreynative.dev/) (`@osprey/native`) compiles one Osprey app (state, logic and UI) ahead of time to native code. Each host draws it with the platform's own widgets: SwiftUI on Mac and iPhone, WinUI on Windows, Android views on Android. FerroUI draws it on a GPU canvas, and the web host runs it through WebAssembly. Flutter and Compose Multiplatform draw their own copies of the widgets; React Native runs JavaScript in an engine. Osprey Native does neither.

Apps: Issue Inbox (iPhone and Android), Talon Bank (web, iPhone and Android), Storage (Mac, iPhone and Windows) and Osprey Agent, a native coding agent (Mac).

{% videoPlayer "agent-native", true %}

**Start:** [Osprey Native guides](https://ospreynative.dev/) · [source](https://github.com/Nimblesite/osprey-native)

## Vigil: security investigation for Mac and iPhone

Vigil reviews a Mac for signs of spyware: hidden startup paths in launch definitions, disabled macOS protections, and files that no longer match their recorded hashes. Every warning shows its evidence. The iPhone edition reviews reports imported from a Mac. The app's core, screens, rules and storage are Osprey on Osprey Native; Swift only draws the SwiftUI views. Vigil goes public soon.

## Music: Perception

[Perception](https://perceptionsynth.studio/) is a music studio you can see all the way through. Every sound is a patch you can open, down to the Osprey source behind each module, and its DSP comes with formal proofs. Anything that reads untrusted input (project files, OSC packets, WAV files) is hunted with KLEE in CI. The full studio runs on macOS; Windows runs the patch editor. Songs render offline, then play.

{% videoPlayer "prism-daw", true %}

{% videoPlayer "light-orchestra", true %}

**Start:** [download Perception](https://perceptionsynth.studio/) · [source](https://github.com/Nimblesite/perception)

## Web servers

Osprey's HTTP and WebSocket servers run on fibers. Storage and the network sit behind effects, so a test swaps the real database for a fake one.

- [Express on Osprey](/docs/tutorials/express-typescript/): Express applications in TypeScript flavor, compiled to a native binary.
- Examples: [stateful HTTP](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/statefulhttp), [WebSocket server](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/websocketserver), [PostgreSQL](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/db_postgres) and [Talon Bank's server](https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/talon/backend).

## AI and machine learning

GPT-2 runs from the published weights, written once against a `Tensor` effect. One handler runs it on the CPU, another on the GPU through Metal or OpenCL. It is written in Python flavor on Osprey's ports of `numpy`, `torch` and `transformers`.

- [Same model on CPU or GPU](/docs/cpu-or-gpu/)
- [Python packages](/docs/flavors/#python-packages)

## WebAssembly

`--target=wasm32` builds a WebAssembly module that runs under WASI in the browser or a server runtime.

```sh
osprey hello.osp --target=wasm32 --compile -o hello.wasm
```

- [Playground](/playground/): write and run Osprey in the browser.
- [WebAssembly demo](/wasm/): an Osprey module computes a sales ledger with effects and union types, and a browser SQLite database loads its output for you to query.

WebAssembly rejects single-shot resumable (`once`) control effects at compile time; value effects and multi-shot (`many`) regions work.

## Packages

[Osprey Packages](/docs/package-manager/) adds a dependency, records its exact source in `osprey.lock`, and builds offline. Browse the catalog at [packages.ospreylang.dev](https://packages.ospreylang.dev/).

## Ship it

- [Document your modules](/docs/documentation/): HTML API references and tested examples from doc comments.
- [Hunt for bugs](/docs/hunt/): find inputs that crash your program with symbolic execution.
- [Profiling](/docs/profiling/): find hot functions and leaks.
