#!/usr/bin/env bash
# Fetches what the website's playground, its browser tests and Pages take from a split repository, with its notices, into
# target/ci-inputs/<name>: the Flosprey Counter app and its packages, or Osprey Native's Orrery (v0.16.1)
# [FERROUI-WASM-NATIVE]. Does nothing when the pinned revision is already there.
# Usage: scripts/ci/fetch-flosprey.sh [flosprey | osprey-native]
set -euo pipefail
cd "$(dirname "$0")/../.."
repo=${1:-flosprey}
case "$repo" in
  flosprey)
    rev=4b427740b7a681de37a704538b3e278655a147de
    set -- '/src/osprey/packages/flosprey/LICENSE*' /src/osprey/packages/flosprey/NOTICE.md \
      '/src/osprey/packages/material_color_utilities/LICENSE*' /src/osprey/packages/material_color_utilities/NOTICE.md \
      /src/osprey/examples/flosprey_counter/src/ /src/osprey/examples/flosprey_display_list.ospml \
      /src/osprey/examples/flosprey_wasm_view.ospml /src/osprey/examples/flosprey_wonderous/wasm/ \
      /src/osprey/hosts/ferroui/shapes.ospml /src/osprey/hosts/wasm/ \
      /src/osprey/packages/flosprey/src/ /src/osprey/packages/material_color_utilities/src/ ;;
  osprey-native)
    rev=31bbebea801934e6ad2bdb1672412a98e392a9a1
    set -- /src/osprey/examples/orrery/src/ /src/osprey/packages/ferroui_native/src/ /src/osprey/packages/graphics/src/ \
      /src/osprey/packages/native/src/ /src/osprey/packages/graphics/NOTICE.md /src/osprey/packages/native/NOTICE.md ;;
  *) echo "fetch-flosprey: no pinned revision of $repo" >&2; exit 2 ;;
esac
dir=target/ci-inputs/$repo
[ "$(git -C "$dir" rev-parse --verify --quiet HEAD 2>/dev/null)" != "$rev" ] || [ ! -e "$dir/.git" ] || exit 0
mkdir -p "$dir"
git -C "$dir" init --quiet
git -C "$dir" sparse-checkout set --no-cone /LICENSE "$@"
git -C "$dir" fetch --quiet --depth 1 --filter=blob:none "https://github.com/Nimblesite/$repo.git" "$rev"
git -C "$dir" -c advice.detachedHead=false checkout --quiet --force FETCH_HEAD
