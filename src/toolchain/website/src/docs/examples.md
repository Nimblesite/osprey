---
layout: page
title: "Osprey examples: complete programs to read and run"
description: "Complete Osprey programs with source: a to-do API, a Git CMS, a bank server, effect handlers beside Koka and OCaml, GPU graphics, an iPhone app and a terminal API browser."
permalink: /docs/examples/
tags: [examples, applications]
---

Complete programs, with their source, in **[osprey-examples](https://github.com/Nimblesite/osprey-examples)**. Each one shows something the others do not, and each is built and tested against every change to Osprey.

| Example | What it shows |
| --- | --- |
{% for example in examples.programs -%}
| **[{{ example.name }}]({{ examples.tree }}/{{ example.path }})** | {{ example.shows }} |
{% endfor %}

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

- **[What runs on Osprey](/docs/apps/)**: native apps, a music studio, web servers and AI models.
- **[Tutorials](/docs/tutorials/)**: programs built and changed step by step, on video.
- **[Osprey Native's apps](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples)**: Issue Inbox, Talon Bank, Casting and more.
