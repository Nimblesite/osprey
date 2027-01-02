# Osprey development container

The container is the Linux machine CI runs on: the same Ubuntu release as `ubuntu-latest`, with every tool the jobs install already in the image. Nothing is installed after it starts.

The `shared` stage of [Dockerfile](Dockerfile) is published by [devcontainer-image.yml](../.github/workflows/devcontainer-image.yml) as `ghcr.io/nimblesite/osprey-devcontainer` and shared directly by `osprey-packages`, `osprey-native`, `osprey-examples`, and `perception` so all five repositories run on one base image. This repository's final stage adds only Osprey's own cached dependencies (`node_modules`, Lean tools, `ferroui-capi`, and the non-redistributable VS Code test build) on top of `shared`.

## Open it

With Docker, VS Code and the Dev Containers extension installed, open the repository and select **Dev Containers: Reopen in Container**. The first open builds the image, which needs network access. Give the Docker VM at least 4 CPUs, 12 GB of memory and 64 GB of disk.

The checkout is mounted at `/workspace` and the user is `vscode`. Compiler output, `node_modules`, the VS Code test build and the Lean tools live in Docker volumes, so the container's builds never mix with the host's.

## Run CI

```sh
make preflight
make preflight ONLY='test-corpus|analyse'
```

`make preflight` reads the workflows and runs CI's Linux checks, printing a PASS/FAIL/SKIP table. macOS and Windows checks are skipped. The branch-protection check and the website's releases page read the GitHub API: set `GH_TOKEN` on the host before opening the container, or run `gh auth login` inside it.

## Run the VS Code suite from a Mac, with no window

```sh
make vsix-headless
```

The `headless` stage of [Dockerfile](Dockerfile) holds only what that suite needs. The target builds it, copies the checkout in, builds the Linux compiler and the VSIX, and runs the suite on a virtual screen. Any running Docker will do; the dev container need not be open. `make test` and `make preflight` use it on a Mac.

## Change a tool

[install-tools.sh](../scripts/ci/install-tools.sh) and [install-playwright.sh](../scripts/ci/install-playwright.sh) install the tools for both the CI jobs and [the image](Dockerfile), so a version changes in one place. Node and Rust come from actions in CI, so the image names their versions too; [devcontainer.test.mjs](../scripts/ci/devcontainer.test.mjs) fails a pull request where the two differ or where a job installs a tool any other way.

The volumes keep their contents when the image changes. Remove the `osprey-*` volumes to start again from the image's copies.
