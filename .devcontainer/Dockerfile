# syntax=docker/dockerfile:1
# [CI-LINUX-TOOLS] The Linux machine CI runs on, with everything its jobs install already in place:
# `make preflight` runs CI's Linux checks here with nothing left to install. The tools come from the scripts
# the workflows run; scripts/ci/devcontainer.test.mjs fails when a workflow installs one this image lacks.

# [CI-LINUX-SHARED-IMAGE] The `shared` stage is the one image osprey-packages, osprey-native, osprey-examples and
# perception open too: .github/workflows/devcontainer-image.yml publishes it as ghcr.io/nimblesite/osprey-devcontainer.
# It holds tools only. The last stage adds this repository's own dependencies and is never published: the VS Code
# test build may not be redistributed.

# What `ubuntu-latest` means today.
FROM ubuntu:26.04 AS base

# The versions ci.yml gives setup-node and the Rust action.
ARG NODE_VERSION=24
ARG RUST_VERSION=1.100.1

ENV DEBIAN_FRONTEND=noninteractive LANG=C.UTF-8

# What a hosted runner ships before any step runs, and the unprivileged user with sudo it runs them as.
RUN apt-get update \
    && apt-get install -y build-essential ca-certificates cmake curl file gh git git-lfs gnupg jq less \
      libarchive-tools openssh-client procps python3 python3-venv rsync ruby sudo tzdata unzip wget xz-utils yq zip \
    && rm -rf /var/lib/apt/lists/* \
    && ln -sf python3 /usr/bin/python \
    && printf '#!/bin/sh\n# Ubuntu 26.04 GNU tar calls openat2, which Rosetta 2 (VirtualApple) rejects with ENOSYS.\nif grep -q VirtualApple /proc/cpuinfo 2>/dev/null; then exec /usr/bin/bsdtar "$@"; fi\nexec /usr/bin/tar "$@"\n' > /usr/local/bin/tar \
    && chmod 0755 /usr/local/bin/tar \
    && userdel --remove ubuntu \
    && useradd --uid 1000 --user-group --shell /bin/bash --create-home vscode \
    && echo 'vscode ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/vscode \
    && git config --system --add safe.directory '*' \
    && git lfs install --system --skip-repo \
    && install -d -o vscode -g vscode /workspace /workspace/target /home/vscode/.cache /home/vscode/.claude

# What actions/setup-node provides.
RUN set -eu; arch=$(dpkg --print-architecture | sed 's/amd64/x64/'); base=https://nodejs.org/dist/latest-v${NODE_VERSION}.x; \
    cd /tmp; curl -fsSLO "$base/SHASUMS256.txt"; \
    archive=$(sed -n "s/^[0-9a-f]*  \(node-.*-linux-$arch\.tar\.xz\)$/\1/p" SHASUMS256.txt); \
    curl -fsSLO "$base/$archive"; grep " $archive\$" SHASUMS256.txt | sha256sum --check; \
    tar -xJf "$archive" -C /usr/local --strip-components=1 --no-same-owner --exclude='*.md' --exclude=LICENSE; \
    rm -f "$archive" SHASUMS256.txt; node --version

USER vscode
WORKDIR /workspace

# The variables install-tools.sh hands a CI job through GITHUB_ENV and GITHUB_PATH.
ENV OSPREY_WASI_SYSROOT=/opt/wasi-sdk/share/wasi-sysroot \
    OSPREY_RUNTIME_CC=clang-21 \
    OSPREY_PROOF_CLANG=clang-21 \
    MLIR_BIN=/usr/lib/llvm-21/bin \
    DEBUGINFOD_URLS= \
    JAVA_HOME=/usr/lib/jvm/current \
    ANDROID_HOME=/home/vscode/.cache/android-sdk \
    LLVM_BIN=/usr/lib/llvm-18/bin \
    PATH=/home/vscode/.cargo/bin:/home/vscode/.elan/bin:/home/vscode/.local/bin:/opt/wasmtime:/usr/lib/postgresql/16/bin:$PATH

# What the Rust action provides, with every component and target a job adds.
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --no-modify-path --profile minimal --default-toolchain "$RUST_VERSION" \
      --component rustfmt,clippy,llvm-tools-preview --target wasm32-wasip1,wasm32-wasip2

# [CI-LINUX-HEADLESS] `make vsix-headless`: the VS Code suite on a virtual screen, with only the tools it needs.
# The folders it makes are the ones the run keeps in volumes, which take their owner from here.
FROM base AS headless
WORKDIR /opt/osprey-tools
COPY --chown=vscode scripts/ci/apt-prefetch.sh scripts/ci/apt-update.sh scripts/ci/fetch.sh scripts/ci/install-tools.sh scripts/ci/
RUN scripts/ci/install-tools.sh compiler wasm lldb display \
    && sudo apt-get install -y --no-install-recommends dbus libasound2t64 libgbm1 libgtk-3-0t64 libnss3 libsecret-1-0 libxkbfile1 xauth
# As in the shared stage: what the x64-only osprey-pkg client needs on an arm64 host.
RUN [ "$(uname -m)" != aarch64 ] || { sudo dpkg --add-architecture amd64 && bash scripts/ci/apt-update.sh \
      && sudo apt-get install -y --no-install-recommends libssl3t64:amd64; }
WORKDIR /workspace
RUN mkdir -p target src/toolchain/vscode-extension/node_modules src/toolchain/vscode-extension/.vscode-test /home/vscode/.cargo/registry

FROM base AS shared
WORKDIR /opt/osprey-tools
RUN sudo chown vscode:vscode .
COPY --chown=vscode scripts/ci/apt-prefetch.sh scripts/ci/apt-update.sh scripts/ci/fetch.sh scripts/ci/install-cargo-llvm-cov.sh \
  scripts/ci/install-tools.sh scripts/ci/
COPY --chown=vscode src/toolchain/benchmarks/proof/tools/lean-toolchain src/toolchain/benchmarks/proof/tools/
RUN scripts/ci/install-tools.sh all \
    && sudo rm -rf /var/lib/apt/lists/* /var/cache/apt/archives/*.deb

# On an arm64 host, the libraries of the x64-only osprey-pkg client (scripts/ci/downstream.sh).
RUN [ "$(uname -m)" != aarch64 ] || { sudo dpkg --add-architecture amd64 && bash scripts/ci/apt-update.sh \
      && sudo apt-get install -y --no-install-recommends libssl3t64:amd64 && sudo rm -rf /var/lib/apt/lists/*; }

COPY --chown=vscode Makefile ./
COPY --chown=vscode scripts/make scripts/make
COPY --chown=vscode src/toolchain/Makefile src/toolchain/
# No runtime source is here, so the Makefiles must not generate from it.
RUN make -C src/toolchain hawk-install RUNTIME_PREBUILT=1

# The Lean that osprey-native's proofs pin; Lean 4.25.0, which every other proof pins, is the default.
RUN for try in 1 2 3 4 5; do elan toolchain install leanprover/lean4:v4.34.1 && exit 0; sleep $((try * 5)); done; exit 1

# The system libraries of Playwright's browsers. Each repository's lock picks its browser build.
RUN --mount=type=bind,source=src/toolchain/website/package-lock.json,target=/tmp/website-lock.json \
    npx --yes "playwright@$(node -p 'require("/tmp/website-lock.json").packages["node_modules/playwright"].version')" \
      install-deps chromium webkit \
    && npm cache clean --force && cd /workspace && sudo rm -rf /var/lib/apt/lists/* /var/cache/apt/archives/*.deb /opt/osprey-tools
WORKDIR /workspace

FROM shared
COPY --chown=vscode scripts/ci/apt-prefetch.sh scripts/ci/apt-update.sh scripts/ci/

# FerroUI's C library and the Lean proof tools: CI restores both from its cache.
COPY --chown=vscode scripts/ferroui-capi-version scripts/fetch-ferroui-capi.sh scripts/
RUN prefix=$(bash scripts/fetch-ferroui-capi.sh) && ln -s "$prefix" ~/.cache/osprey/ferroui-capi/current \
    && rm -rf ~/.cache/osprey/ferroui-src ~/.cargo/registry ~/.cargo/git
ENV FERROUI_CAPI_PREFIX=/home/vscode/.cache/osprey/ferroui-capi/current
COPY --chown=vscode src/toolchain/benchmarks/proof/tools src/toolchain/benchmarks/proof/tools
RUN cd src/toolchain/benchmarks/proof/tools && lake build lean4export lean4checker IdImp

# The npm trees, the browsers and the VS Code test build. Each folder under /workspace fills the
# volume devcontainer.json mounts over it.
COPY --chown=vscode src/toolchain/website/package.json src/toolchain/website/package-lock.json src/toolchain/website/
COPY --chown=vscode src/toolchain/vscode-extension/package.json src/toolchain/vscode-extension/package-lock.json \
  src/toolchain/vscode-extension/
COPY --chown=vscode scripts/ci/install-playwright.sh scripts/ci/
RUN npm --prefix src/toolchain/website ci && npm --prefix src/toolchain/vscode-extension ci \
    && scripts/ci/install-playwright.sh chromium webkit \
    && (cd src/toolchain/vscode-extension && node -e 'require("@vscode/test-electron").downloadAndUnzipVSCode("stable")') \
    && npm cache clean --force && sudo rm -rf /var/lib/apt/lists/* /var/cache/apt/archives/*.deb \
    && mkdir -p target src/toolchain/compiler/bin src/toolchain/compiler/lib src/toolchain/vscode-extension/bin \
      src/toolchain/vscode-extension/out

# The crates Cargo.lock names.
RUN --mount=type=bind,source=src/toolchain,target=/tmp/toolchain cargo fetch --locked --manifest-path /tmp/toolchain/Cargo.toml
