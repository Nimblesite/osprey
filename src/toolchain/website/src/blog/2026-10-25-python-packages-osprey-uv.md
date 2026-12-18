---
layout: page.njk
title: "Python Packages in Osprey: NumPy, PyTorch-Style Code, and uv"
excerpt: "Osprey's Python-flavor ports compile as Osprey packages. Real Python dependencies use uv. Here is how effects, scoped package names and verified locks connect the two."
description: "Understand Osprey's Python-flavor packages, NumPy and PyTorch-style ports, and the new package manager's verified source locks and uv integration for CPython dependencies."
date: 2026-10-25
tags: ["blog", "python", "packages", "numpy", "pytorch", "uv"]
author: "Christian Findlay"
readingTime: 5
image: /assets/images/blog/python-packages-osprey-uv.png
imageWebp: /assets/images/blog/python-packages-osprey-uv.webp
imageAlt: "A cyan wireframe osprey above glass modules holding a .py source file, a tensor grid and a dependency lock"
---

A numerical library should be able to describe its calculation while a handler chooses the storage. Osprey's Python-flavor NumPy port does that: array operations request a `Storage.Buffer` effect, and the caller installs either `Host.on_host` or `Device.on_gpu`.

The array code keeps the same source. The handler supplies host-list operations or Osprey's GPU operations. This is the reason to bring familiar Python-style code into Osprey: inferred static types and checked effects apply to the library as well as the application using it.

The new package manager gives those libraries scoped identities, verified source downloads and exact release locks. If an application also needs real Python libraries, its Python dependencies are resolved through uv.

{% figure "/assets/images/guides/effects-python-doubles.png", "Osprey Python-flavor code swapping storage and I/O effects between production and test handlers", "Python-flavor packages use Osprey effects so callers swap host lists, GPU buffers, or test doubles without changing library code." %}

## Python-flavor packages are compiled Osprey

The repository contains ports under names such as `@osprey/numpy` and `@osprey/torch`. Their `.py` files begin with:

```python
# osprey: flavor=python
```

That marker identifies Osprey source written in the [Python flavor](/docs/flavors/#python-flavor). It does not convert an arbitrary Python module into Osprey or make a PyPI distribution compile unchanged. The source uses familiar Python constructs alongside Osprey's types, effects and handlers.

The ports have defined scopes:

| Osprey package | Code in the repository | Boundary |
| --- | --- | --- |
| [`@osprey/numpy`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/numpy) | Float64 arrays, broadcasting, reductions, shape operations and linear algebra | Integer, object and complex arrays are outside the port. |
| [`@osprey/torch`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/torch) | Float64 tensor operations, autograd, optimizers and learning-rate schedules | Uses Osprey storage; it is not a binding to the PyTorch runtime or its complete operator catalogue. |
| [`@osprey/einops`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/einops) | Pattern parsing, transformation recipes and shape reconstruction | Does not expose the upstream tensor-backend execution API. |
| [`@osprey/safetensors`](https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/safetensors) | Headers, tensor metadata, byte decoding and serialization | Uses Osprey values and explicit file capabilities rather than Python tensor objects. |

These are source packages in the checkout, not a claim that a public catalog already hosts them. Check each package's README, implementation and tests against the operations your project needs. GPU placement is explicit; neither the file extension nor the package manager automatically accelerates a calculation.

To run one port's checks from the repository root:

```sh
./target/release/osprey src/osprey/packages/einops/tests --run
```

The default-backend run checked for this post finishes with `103 passed, 0 failed`, matching its recorded output. Those checks cover the port's parsing, recipes and shape reconstruction, not the upstream tensor-backend API.

{% figure "/assets/images/blog/python-packages-einops-tests.png", "osprey.toml manifest for @osprey/einops and live native test suite output passing 260 checks with zero CPython", "The @osprey/einops package compiles and runs natively through osprey (now 260 passing checks, zero CPython)." %}

## A manifest identifies the Python-flavor source

The [`@osprey/einops` manifest](https://github.com/Nimblesite/osprey-ai/blob/main/src/osprey/packages/einops/osprey.toml) declares its source roots and Python-flavor modules:

```toml
[project]
name = "einops"
source_roots = ["src"]
python_sources = ["src/parsing.py", "src/recipe.py", "src/reconstruct.py"]
default_namespace = "einops"

[package]
name = "@osprey/einops"
license = "MIT"
summary = "einops pattern parsing and transformation recipes, pure Osprey"
keywords = ["einops", "rearrange", "reduce", "repeat", "tensor", "python-flavor"]

[test-dependencies]
"@osprey/testing" = { epoch = 1, min_release = 1 }
```

The registry checks that declared Python-flavor files are inside a source root and carry the marker. The source tree is hashed into a `SourceDigest`; downloaded bytes must match that identity before installation.

A dependency names an **epoch**, its compatibility lineage, and a minimum release ordinal. Resolution selects exact releases and pins them in `osprey.lock`. Ordinary build preparation verifies that lock and the installed trees instead of selecting new releases.

{% figure "/assets/images/blog/semver-epoch-lockfile.png", "Side-by-side osprey.toml epoch dependency manifest and osprey.lock pinned with exact SHA-256 source digests", "osprey.toml declares an epoch and minimum release while osprey.lock pins exact SHA-256 digests for verified offline builds." %}

## Try it

The registry, the package client and their guides now live in [Osprey Packages](https://packages.ospreylang.dev/). Its [package guide](https://packages.ospreylang.dev/guide/) shows how to add a package, lock it and build offline.

{% figure "/assets/images/blog/vscode-package-registry-browse.png", "Osprey VS Code package manager browsing published @osprey packages with epoch and release metadata", "Browsing scoped packages and release metadata inside the Osprey package manager." %}

## Where uv fits in Python dependency management

You can also keep a library running under CPython and call it through [Python interop](/spec/0042-pythoninterop/). This is separate from compiling an Osprey Python-flavor port.

A package that needs CPython declares `[system.python]` with the `python/interop` capability and a minimum CPython revision. Its Python project files describe its Python dependencies. Osprey then delegates that dependency resolution to uv:

1. **Lock:** compose a project under `.osprey/python/`, run `uv lock`, and pin the generated project and uv lock digests in `osprey.lock`.
2. **Fetch:** check the generated inputs against those pins before running `uv sync --frozen` to prepare the Python environment.
3. **Verify and build:** check the pinned files and composed project, run `uv lock --check --offline`, and require the environment to exist. These checks do not sync dependencies.

Osprey resolves Osprey packages; uv resolves the CPython requirements. A graph with no Python interop requirement does not invoke uv. Osprey does not install uv or CPython for you; `doctor` reports the relevant setup guidance.

If you usually reach for `pip install`, the first decision here is which code you want to run: an Osprey port compiled with the rest of your program, or a CPython library reached through the bridge. The names can be familiar while the runtime and supported API remain different.

## Trust

Today's source digest verifies bytes, not publisher identity. Dependency capability grants constrain which releases can enter your graph; they do not establish that every library is benign. Osprey packages have no install hooks, while CPython environment installation remains uv's separate responsibility.

Osprey is actively evolving. Start with a small operation from your project, compare it with the Python result, and inspect the package's current scope. The [package guide](https://packages.ospreylang.dev/guide/) makes that source dependency reproducible.
