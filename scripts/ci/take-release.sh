#!/usr/bin/env bash
# Puts a release's Linux compiler and runtime archives where a build leaves them, so a job measures or uses exactly
# what shipped instead of building it again. Later steps of a CI job see OSPREY_VERSION and OSPREY_PREBUILT.
# Usage: scripts/ci/take-release.sh TAG   (GH_TOKEN must be set)
set -euo pipefail
cd "$(dirname "$0")/../.."
tag=${1:?usage: take-release.sh TAG}
name="osprey-${tag#v}-linux-x64"
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
gh release download "$tag" -p "$name.tar.gz" -D "$dir"
tar -xzf "$dir/$name.tar.gz" -C "$dir"
mkdir -p target/release src/toolchain/compiler/bin src/toolchain/compiler/lib
install -m 0755 "$dir/$name/osprey" target/release/osprey
cp "$dir/$name"/lib*.a src/toolchain/compiler/bin/
cp "$dir/$name"/lib*.a src/toolchain/compiler/lib/
target/release/osprey --version | grep -Fx "osprey ${tag#v}"
# Runtimes built later must match this compiler, which refuses any other version.
printf 'OSPREY_VERSION=%s\nOSPREY_PREBUILT=1\n' "${tag#v}" >> "${GITHUB_ENV:-/dev/null}"
