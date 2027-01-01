#!/usr/bin/env bash
# [BENCH-RELEASE] Installs every compiler the benchmarks compare, on x86-64 Ubuntu, for .github/workflows/benchmarks.yml.
# The workflow installs Rust and Node.js itself. Each download is pinned to its SHA-256.
# Usage: src/toolchain/benchmarks/install-tools.sh
set -euo pipefail
cd "$(dirname "$0")/../../.."

CODON_VERSION=0.20.6
DART_VERSION=3.13.3
BLOOD_VERSION=0.0.28
RATTLE_VERSION=0.1.0-preview.4

[ "$(uname -sm)" = "Linux x86_64" ] || { echo "install-tools: Rattle runs only on x86-64 Linux" >&2; exit 1; }

# unpack NAME URL SHA256 [tar option]...: a pinned tarball into /opt/NAME, which joins the PATH of later CI steps.
unpack() {
  local name=$1 url=$2 sha=$3 archive
  shift 3
  archive=$(mktemp)
  bash scripts/ci/fetch.sh "$archive" "$url" "$sha"
  sudo mkdir -p "/opt/$name"
  sudo tar -xf "$archive" -C "/opt/$name" "$@"
  rm -f "$archive"
}
on_path() { [ -z "${GITHUB_PATH:-}" ] || echo "$1" >> "$GITHUB_PATH"; "$1/$2" "$3"; }

bash scripts/ci/install-tools.sh shell compiler wasm wasmtime
sudo apt-get -o Acquire::Retries=3 install -y hyperfine ocaml-nox dotnet-sdk-10.0 zlib1g-dev time unzip
# GitHub's runners carry a newer GHC than Ubuntu.
command -v ghc >/dev/null || sudo apt-get -o Acquire::Retries=3 install -y ghc

# Ubuntu's clang has no compiler-rt for WebAssembly, which the C (wasm) column links.
builtins=$(mktemp -d)
bash scripts/ci/fetch.sh "$builtins/rt.tar.gz" \
  "https://github.com/WebAssembly/wasi-sdk/releases/download/wasi-sdk-25/libclang_rt.builtins-wasm32-wasi-25.0.tar.gz" \
  13aca55665321200b9659b292615adf5110ace9e891ab94511badd970553ca18
tar -xzf "$builtins/rt.tar.gz" -C "$builtins" --strip-components=1
sudo install -D -m 0644 "$builtins/libclang_rt.builtins-wasm32.a" \
  "$(clang --target=wasm32-wasip1 --rtlib=compiler-rt -print-libgcc-file-name)"
rm -rf "$builtins"

unpack codon "https://github.com/exaloop/codon/releases/download/v$CODON_VERSION/codon-linux-x86_64.tar.gz" \
  688772b279465e6d6ad7269741844f17dc5834eef4333f8a7851b6446f7143b6 --gzip --strip-components=1
on_path /opt/codon/bin codon --version

unpack blood "https://github.com/anomalyco/blood/releases/download/v$BLOOD_VERSION/blood-$BLOOD_VERSION-linux-x86_64.tar.gz" \
  6722f48ec0407017595c0539682077132385607710f1657e3766884a6483365b --gzip
on_path /opt/blood blood -V

# Its proof checker and the proofs themselves are most of its size, and these builds check no proofs.
unpack rattle "https://github.com/rattle-foundation/rattle/releases/download/v$RATTLE_VERSION/rattle-x86_64-linux.tar.xz" \
  28c8ecdd1abdf68c17d87b962b176458b3c00cf6e19b6eb7bab692b1baa77ef8 --xz --strip-components=1 \
  --exclude='rattle-x86_64-linux/prove' --exclude='rattle-x86_64-linux/antt*' --exclude='rattle-x86_64-linux/lib'
/opt/rattle/cargo-rattle --version

dart=$(mktemp -d)
bash scripts/ci/fetch.sh "$dart/dart.zip" \
  "https://storage.googleapis.com/dart-archive/channels/stable/release/$DART_VERSION/sdk/dartsdk-linux-x64-release.zip" \
  549c182cffbdc6864df7509c16fec646c73fe6cb8a18c2cb572db1292f300cd7
sudo unzip -q "$dart/dart.zip" -d /opt
rm -rf "$dart"
on_path /opt/dart-sdk/bin dart --version
