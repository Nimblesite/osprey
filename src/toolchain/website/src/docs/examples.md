---
layout: page
title: "Osprey examples: real apps and complete programs"
description: "Real Osprey apps on film, with source: the Perception music studio, the Vigil security app, Flutter apps on Flosprey, shadcn components on a GPU canvas, GPU graphics and a terminal API browser."
permalink: /docs/examples/
tags: [examples, applications, perception, vigil, flosprey, shadcn]
---

{% from "native-capture.njk" import capture, clip %}
{% from "mobile-gallery.njk" import gallery %}

Everything below is written in Osprey, runs today and has its source on GitHub. The films and screenshots show the real apps.

## Perception: a music studio

Every sound in [Perception](https://perceptionsynth.studio/) is a patch you can open, rewire and hear while the song plays.

{% videoPlayer "perception-bend-a-synth", true %}

Light Orchestra plays the same synthesis from your phone:

{% videoPlayer "light-orchestra", true %}

**[Download Perception](https://perceptionsynth.studio/)** · [source](https://github.com/Nimblesite/perception)

## Vigil: what is your Mac up to?

Vigil looks for signs of spyware on a Mac and shows the evidence behind every warning. Its screens, rules and storage are all Osprey, drawn with SwiftUI. It is an unfinished build: read its [release readiness](https://github.com/Nimblesite/vigil/blob/main/docs/release-readiness.md) before you rely on it.

{% videoPlayer "vigil", true %}

**[Vigil's source](https://github.com/Nimblesite/vigil)**

## Flosprey: Flutter™ apps without Flutter's engine

[Flosprey](https://flosprey.dev/) ports the Flutter framework to Osprey's [Dart flavor](/docs/dart/). Here it runs our port of [Wonderous by gskinner](https://github.com/gskinnerTeam/flutter-wonderous-app), compiled to native code with no Dart VM.

{% videoPlayer "wonderous", true %}

{{ gallery(wonderous.screenshots) }}

The port is still in progress. Wonderous is MIT, © 2022 gskinner.com; gskinner did not make or endorse this port. Photography is from Unsplash and artwork from The Metropolitan Museum of Art's Open Access collection. Flutter and the related logo are trademarks of Google LLC. We are not endorsed by or affiliated with Google LLC.

**[Flosprey](https://flosprey.dev/)** · [Wonderous port source](https://github.com/Nimblesite/flosprey/tree/main/src/osprey/examples/flosprey_wonderous)

### RepoDeck: a git client by abdushakoor12

[RepoDeck](https://github.com/abdushakoor12/repodeck) is a Mac git client built on Flosprey by [abdushakoor12](https://github.com/abdushakoor12): a commit graph, branches, stashes, staging and diffs.

{{ capture("https://raw.githubusercontent.com/abdushakoor12/repodeck/main/docs/screenshot.png", "RepoDeck showing a commit graph, the branch sidebar, uncommitted changes and a diff", "RepoDeck on macOS, shown from its own repository.", 1273, 830) }}

## shadcn components on a GPU canvas

Osprey Native draws [shadcn/ui](https://ui.shadcn.com/)'s components from Osprey code, in the browser through WebAssembly or in a native window. This film is the live gallery: [try it yourself](https://ospreynative.dev/shadcn/components/). The port is in progress, and the gallery labels what is unfinished.

{{ clip("osprey-shadcn", "shadcn components drawn by Osprey: a command menu, tabs, a data table, an accordion, a menu, a slider and a dialog in use", "A command menu, tabs, a data table, an accordion, a menu, a slider and a dialog, drawn by FerroUI.", 1920, 1200) }}

**[Live gallery](https://ospreynative.dev/shadcn/components/)** · [gallery source](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples/shadcn_gallery) · [Theme Studio source](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples/theme_studio)

## One app on web, Android and iPhone

Talon Bank and Issue Inbox each have one Osprey codebase. [Osprey Native](https://ospreynative.dev/) draws them with each platform's own widgets.

{{ clip("osprey-one-app-three-platforms", "Talon Bank on the web, Android and iPhone, and Issue Inbox on Android and iPhone", "Talon Bank on the web, Android and iPhone, and Issue Inbox on Android and iPhone.", 1920, 1080) }}

**[Talon Bank source](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples/talon/app)** · [Issue Inbox source](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples/mobile/inbox) · [every Osprey Native app](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples)

## Osprey Agent: a native coding agent

{% videoPlayer "agent-native", true %}

**[Osprey Agent source](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples/agent)**

## GPU scenes

Osprey computes the motion, and Metal or Direct3D 12 shades every pixel.

{{ clip("osprey-gpu-scenes", "Three GPU scenes: the Kali fractal, Midnight Opal and a glowing character", "Kali, Midnight Opal and Character on Metal.", 1280, 720) }}

**[Graphics scenes source]({{ examples.tree }}/graphics)**

## A terminal browser for GitHub

It reads the live GitHub API. Every side effect is an [effect](/docs/effects/), so a test can replace the network, the keyboard and the screen.

{{ clip("osprey-tui", "A terminal program listing GitHub repositories, then the files of one of them", "The terminal browser opening a repository from the live API.", 1440, 1200) }}

**[TUI API browser source]({{ examples.tree }}/tui)**

## Programs to clone and run

[osprey-examples](https://github.com/Nimblesite/osprey-examples) holds these complete programs. Each shows something the others do not, and each is built and tested against every change to Osprey.

| Example | What it shows |
| --- | --- |
{% for example in examples.programs -%}
| **[{{ example.name }}]({{ examples.tree }}/{{ example.path }})** | {{ example.shows }} |
{% endfor %}

{{ capture("/assets/images/examples/ast-map.webp", "The AST map comparing Osprey's syntax tree with those of Python, TypeScript, C# and Rust", "The AST map: where each language's syntax tree spends its lines.", 1920, 1200) }}

## Run one

Install Osprey with the [VS Code extension, Homebrew or Scoop](/docs/#install-osprey-clone-the-examples-run-one), then:

```sh
git clone https://github.com/Nimblesite/osprey-examples
cd osprey-examples
osprey src/osprey/examples/handlers/handlers.osp --run
```

On Windows, add `--memory=arc`. In VS Code, open the file and choose **Compile and Run Osprey File** from the Command Palette.

Most examples have a README that says what to look at and how to run it.

Some examples use packages, and VS Code reports missing source roots until you have them. `make setup` fetches them, and the compiler version the examples are tested with. It needs macOS on Apple silicon or Linux on x64, with `git-lfs`, `node` and [uv](https://docs.astral.sh/uv/):

```sh
make setup
osprey src/osprey/examples/projects/four_flavors --run
```

```text
price=770
```

To run every check of one example, name it:

```sh
make test ONLY=handlers
```

## More programs

- **[What runs on Osprey](/docs/apps/)**: each kind of program, where it runs and what does not run yet.
- **[Tutorials](/docs/tutorials/)**: programs built and changed step by step, on video.
