---
layout: page
title: "Build applications with Osprey"
description: "What runs on Osprey today: native apps on Mac, Windows, iPhone and Android with Osprey Native, the Vigil security app, the Perception music studio, a port of the Wonderous app, web servers, AI models on the GPU and WebAssembly."
permalink: /docs/apps/
tags: [applications, native, perception, vigil, packages, wasm]
---

{% from "native-capture.njk" import capture %}
{% from "mobile-gallery.njk" import gallery %}

Build native apps for Mac, Windows, iPhone, Android and the web with **[Osprey Native](https://ospreynative.dev/)**: one Osprey app, drawn by each platform's own widgets. Every app below is written in Osprey and runs today. The film shows Talon Bank on web, Android and iPhone, Issue Inbox, Storage, Vigil, Metal scenes, Prism and the Proof Workbench, with Windows shots from the WinUI host.

<figure class="video video-embedded">
  <video controls playsinline preload="none" loading="lazy" poster="/assets/videos/osprey-showcase-poster.jpg" width="1920" height="1080" aria-label="Osprey showcase: apps built with Osprey running on web, Android, iPhone, macOS, Windows and the GPU">
    <source src="/assets/videos/osprey-showcase.mp4" type="video/mp4">
  </video>
  <figcaption>Osprey showcase. Music: “Raving Energy” by Kevin MacLeod (incompetech.com), <a href="https://creativecommons.org/licenses/by/4.0/">CC BY 4.0</a>.</figcaption>
</figure>

## Desktop and mobile apps: Osprey Native

[Osprey Native](https://ospreynative.dev/) (`@osprey/native`) compiles one Osprey app (state, logic and UI) ahead of time to native code. Each host draws it with the platform's own widgets: SwiftUI on Mac and iPhone, WinUI on Windows, Android views on Android. FerroUI draws it on a GPU canvas, and the web host runs it through WebAssembly. Flutter and Compose Multiplatform draw their own copies of the widgets; React Native runs JavaScript in an engine. Osprey Native does neither.

Apps: Issue Inbox (iPhone and Android), Talon Bank (web, iPhone and Android), Storage (Mac, iPhone and Windows) and Osprey Agent, a native coding agent (Mac).

{% videoPlayer "agent-native", true %}

**Start:** [Osprey Native guides](https://ospreynative.dev/) · [source](https://github.com/Nimblesite/osprey-native)

## Wonderous: a Flutter framework app on Osprey

[Flosprey](https://flosprey.dev/) is a port of the Flutter™ framework to Osprey's [Dart flavor](/docs/dart/). It runs our port of [Wonderous by gskinner](https://github.com/gskinnerTeam/flutter-wonderous-app): eight illustrated wonders with animated articles, a photo wall with hidden artifacts, a searchable museum collection and a global timeline, in English and Chinese. Osprey compiles the whole app to native code, with no Dart VM and no Flutter engine; [FerroUI](https://github.com/wieslawsoltes/FerroUI) draws the frames.

{% videoPlayer "wonderous", true %}

{{ gallery(wonderous.screenshots) }}

The port is still in progress. Wonderous is MIT, © 2022 gskinner.com; gskinner did not make or endorse this port. Photography is from Unsplash and artwork from The Metropolitan Museum of Art's Open Access collection. Flutter and the related logo are trademarks of Google LLC. We are not endorsed by or affiliated with Google LLC.

**Start:** [Flosprey](https://flosprey.dev/) · [Wonderous port source](https://github.com/Nimblesite/flosprey/tree/main/src/osprey/examples/flosprey_wonderous)

## Vigil: security investigation for Mac and iPhone

Vigil reviews a Mac for signs of spyware: hidden startup paths in launch definitions, disabled macOS protections, and files that no longer match their recorded hashes. Every warning shows its evidence. The iPhone edition reviews reports imported from a Mac. The app's core, screens, rules and storage are Osprey on Osprey Native; Swift only draws the SwiftUI views. It is an unfinished build.

{% videoPlayer "vigil", true %}

**Start:** [source](https://github.com/Nimblesite/vigil)

## Music: Perception

[Perception](https://perceptionsynth.studio/) is a music studio you can see all the way through. Every sound is a patch you can open, down to the Osprey source behind each module. Anything that reads untrusted input (project files, OSC packets, WAV files) is hunted with KLEE in CI. The full studio runs on macOS; Windows runs the patch editor. Songs render offline, then play.

{% videoPlayer "prism-daw", true %}

{% videoPlayer "light-orchestra", true %}

**Start:** [download Perception](https://perceptionsynth.studio/) · [source](https://github.com/Nimblesite/perception)

## Web servers

Osprey's HTTP and WebSocket servers run on fibers. Storage and the network sit behind effects, so a test swaps the real database for a fake one.

- [Express on Osprey](/docs/tutorials/express-typescript/): Express applications in TypeScript flavor, compiled to a native binary.
- [Examples](/docs/examples/), with source: [Git CMS](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/cms), [Clean Architecture to-do](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/cleanarch_todo), [stateful HTTP](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/statefulhttp), [TUI API browser](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/tui) and [Talon Bank's server](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/talon/backend).

## AI and machine learning

[GPT-2](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/examples/llms/gpt2/python) runs from its published Hugging Face weights, generating text and taking training steps. It is written in Python flavor on Osprey's ports of `numpy`, `torch` and `transformers`.

**The model's maths is written once; a handler decides whether it runs on the CPU or the GPU.** The model asks for operations such as "multiply these matrices" through an [algebraic effect](/docs/effects/) called `Tensor`. One handler answers with lists on the CPU; another answers with GPU buffers on Metal or OpenCL. `Tensor` is a static effect, so the compiler builds a separate copy of the model for each handler and nothing is looked up at run time.

```python
{{ gpuExample.tensor | safe }}
```

The GPU handler passes the GPU's `Result` straight back, so a failed product or load stops the model with a `Error` instead of a made-up tensor:

```python
{{ gpuExample.gpuProduct | safe }}
```

{{ capture("/assets/images/guides/product-host.png", "Osprey matrix product running through the host GPU surface and returning first element 7", "A 2 × 2 matrix product on the CPU: the first element is 7.", 1440, 920) }}

{{ capture("/assets/images/guides/product-metal.png", "The same Osprey matrix product running on Metal and returning first element 7", "The same source on a Metal GPU: the same answer.", 1440, 920) }}

Run it from a built [osprey-ai](https://github.com/Nimblesite/osprey-ai) checkout, after installing Osprey. The first output line names the backend:

```sh
make -C src/toolchain/targets/llms gpt2 FLAVOR=python GPU=metal PROMPT="The capital of France is" TOKENS=20
```

The compiler checks that both handlers answer every operation with matching types and that GPU kernels perform no effects. A [regression test](https://github.com/Nimblesite/osprey/blob/main/src/osprey/tests/effects/staged/tensor_backends.test.osp) runs a small transformer under both handlers. **Limits:** device-kernel faults currently abort instead of reaching an arithmetic handler, kernels are not fused, and GPU maths can differ from the CPU's in the last digit ([GPU specification](/spec/0034-gpucomputation/)). [GPT-2's README](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/examples/llms/gpt2) has timings.

A Qwen model and an Ollama-compatible server are [in progress](/docs/flavors/#local-llms). See also [Python packages](/docs/flavors/#python-packages).

## WebAssembly

`--target=wasm32` builds a WebAssembly module that runs under WASI in the browser or a server runtime.

```sh
osprey hello.osp --target=wasm32 --compile -o hello.wasm
```

- [Playground](/playground/): write and run Osprey in the browser.
- [WebAssembly demo](/wasm/): an Osprey module computes a sales ledger with effects and union types, and a browser SQLite database loads its output for you to query.

WebAssembly rejects resumable (`control`) effects at compile time; regular handlers and compile-time (`handle static`) handlers work.

## Packages

[Osprey Packages](/docs/package-manager/) adds a dependency, records its exact source in `osprey.lock`, and builds offline. Browse the catalog at [packages.ospreylang.dev](https://packages.ospreylang.dev/).

## Ship it

- [Document your modules](/docs/documentation/): HTML API references and tested examples from doc comments.
- [Hunt for bugs](/docs/hunt/): find inputs that crash your program with symbolic execution.
- [Profiling](/docs/profiling/): find hot functions and leaks.
