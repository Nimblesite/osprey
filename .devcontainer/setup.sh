#!/usr/bin/env bash
# [CI-LINUX-CLOUD] Installs what this repository's Linux checks need and runs none of them. The Claude cloud
# environment (CLOUD-SETUP.md) and the SessionStart hook in .claude/settings.json run it on Ubuntu 24.04. Finished
# work is skipped, so it is safe to run again. The dev container's image already holds the tools.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."
export DEBIAN_FRONTEND=noninteractive

as_root() { if [ "$(id -u)" = 0 ]; then "$@"; else sudo --preserve-env=DEBIAN_FRONTEND,HTTPS_PROXY,HTTP_PROXY,https_proxy,http_proxy "$@"; fi; }
fetch() { curl -fsSL --retry 3 --connect-timeout 20 "$@"; }
# A variable for the rest of this script and, through CLAUDE_ENV_FILE, for the cloud session.
session_env() {
  export "$1=$2"
  [ -z "${CLAUDE_ENV_FILE:-}" ] || printf 'export %s=%q\n' "$1" "$2" >> "$CLAUDE_ENV_FILE"
}
session_path() {
  export PATH="$1:$PATH"
  [ -z "${CLAUDE_ENV_FILE:-}" ] || printf 'export PATH=%q:"$PATH"\n' "$1" >> "$CLAUDE_ENV_FILE"
}

# Root in the cloud keeps its proxy variables through every `sudo` in the scripts this one calls.
if [ "$(id -u)" = 0 ]; then
  sudo() { "$@"; }
  export -f sudo
fi

# CI's Node major. The cloud machine keeps it beside its default one.
node_24() {
  local home=/opt/node24 base=https://nodejs.org/dist/latest-v24.x scratch archive
  [ "$(node --version 2>/dev/null | cut -d. -f1)" != v24 ] || return 0
  if [ ! -x "$home/bin/node" ]; then
    scratch=$(mktemp -d)
    fetch -o "$scratch/sums" "$base/SHASUMS256.txt"
    archive=$(sed -n 's/^[0-9a-f]*  \(node-.*-linux-x64\.tar\.xz\)$/\1/p' "$scratch/sums")
    fetch -o "$scratch/$archive" "$base/$archive"
    (cd "$scratch" && grep " $archive\$" sums | sha256sum --check --quiet)
    as_root mkdir -p "$home"
    as_root tar -xJf "$scratch/$archive" -C "$home" --strip-components=1 --no-same-owner
    rm -rf "$scratch"
  fi
  session_path "$home/bin"
}

# The Rust src/toolchain/rust-toolchain.toml pins, with the wasm targets CI adds.
rust() {
  local version init
  version=$(sed -n 's/^channel = "\(.*\)"$/\1/p' src/toolchain/rust-toolchain.toml)
  if ! command -v rustup >/dev/null && [ ! -x "${CARGO_HOME:-$HOME/.cargo}/bin/rustup" ]; then
    # The installer reads its own file name.
    init=$(mktemp -d)/rustup-init
    fetch -o "$init" https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
    chmod +x "$init"
    "$init" -y --no-modify-path --profile minimal --default-toolchain none
    rm -rf "$(dirname "$init")"
  fi
  command -v rustup >/dev/null || session_path "${CARGO_HOME:-$HOME/.cargo}/bin"
  grep -q "^$version-" <<< "$(rustup toolchain list)" ||
    rustup toolchain install "$version" --profile minimal --component rustfmt,clippy,llvm-tools-preview --no-self-update
  # Cargo run from the repository root reads no toolchain file, and the cloud machine's own default is older.
  rustup default "$version"
  rustup target add --toolchain "$version" wasm32-wasip1 wasm32-wasip2
}

# CI's tools, from the script its jobs run. The variables and folders that script hands a job are kept beside the
# digest of what was installed, so a rerun replays them and installs only when a version moved.
ci_tools() {
  local state=$HOME/.cache/osprey/cloud-tools want name value
  want=$(cat scripts/ci/install-tools.sh scripts/ci/install-cargo-llvm-cov.sh \
    src/toolchain/benchmarks/proof/tools/lean-toolchain | sha256sum)
  if [ "$(cat "$state/installed" 2>/dev/null)" != "$want" ]; then
    rm -rf "$state" && mkdir -p "$state" && touch "$state/env" "$state/path"
    GITHUB_ENV="$state/env" GITHUB_PATH="$state/path" bash scripts/ci/install-tools.sh \
      shell compiler wasm proof lldb display website ferroui valgrind profiler lean wasmtime llvm-cov osv-scanner
    echo "$want" > "$state/installed"
  fi
  while IFS= read -r value; do session_path "$value"; done < "$state/path"
  while IFS='=' read -r name value; do session_env "$name" "$value"; done < "$state/env"
}

# A cloud machine's edited configuration files stay as they are: a package that would ask about one stops the setup.
printf 'force-confdef\nforce-confold\n' | as_root tee /etc/dpkg/dpkg.cfg.d/keep-configuration >/dev/null

command -v sudo >/dev/null || { apt-get update -qq && apt-get install -y -qq sudo; }
rust
ci_tools
node_24
make setup
scripts/ci/install-playwright.sh chromium
cargo fetch --quiet --locked --manifest-path src/toolchain/Cargo.toml
