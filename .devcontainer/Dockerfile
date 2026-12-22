# syntax=docker/dockerfile:1
# [CI-LINUX-TOOLS] The Linux machine CI runs on, with everything its jobs install already in place:
# `make preflight` runs CI's Linux checks here with nothing left to install. The tools come from the scripts
# the workflows run; scripts/ci/devcontainer.test.mjs fails when a workflow installs one this image lacks.

# What `ubuntu-latest` means today.
FROM ubuntu:26.04

# The versions ci.yml gives setup-node and the Rust action.
ARG NODE_VERSION=24
ARG RUST_VERSION=1.100.1

ENV DEBIAN_FRONTEND=noninteractive LANG=C.UTF-8

# What a hosted runner ships before any step runs, and the unprivileged user with sudo it runs them as.
RUN apt-get update \
    && apt-get install -y build-essential ca-certificates cmake curl file gh git git-lfs gnupg jq less \
      openssh-client procps python3 python3-venv rsync ruby sudo tzdata unzip wget xz-utils zip \
    && rm -rf /var/lib/apt/lists/* \
    && ln -sf python3 /usr/bin/python \
    && userdel --remove ubuntu \
    && useradd --uid 1000 --user-group --shell /bin/bash --create-home vscode \
    && echo 'vscode ALL=(ALL) NOPASSWD:ALL' > /etc/sudoers.d/vscode \
    && git config --system --add safe.directory '*' \
    && git lfs install --system --skip-repo \
    && install -d -o vscode -g vscode /workspace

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
    OSPREY_PROOF_CLANG=clang-21 \
    MLIR_BIN=/usr/lib/llvm-21/bin \
    DEBUGINFOD_URLS= \
    PATH=/home/vscode/.cargo/bin:/home/vscode/.elan/bin:/home/vscode/.local/bin:/opt/wasmtime:$PATH

# What the Rust action provides, with every component and target a job adds.
RUN curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs \
    | sh -s -- -y --no-modify-path --profile minimal --default-toolchain "$RUST_VERSION" \
      --component rustfmt,clippy,llvm-tools-preview --target wasm32-wasip1,wasm32-wasip2

COPY --chown=vscode scripts/ci/apt-prefetch.sh scripts/ci/apt-update.sh scripts/ci/install-cargo-llvm-cov.sh \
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
RUN make -C src/toolchain hawk-install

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
