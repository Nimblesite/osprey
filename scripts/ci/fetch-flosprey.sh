#!/usr/bin/env bash
# Fetches the pinned Flosprey Counter app, its package sources and their notices into
# target/ci-inputs/flosprey, for the website's browser tests and Pages. Does nothing when the pinned
# revision is already there.
set -euo pipefail
cd "$(dirname "$0")/../.."
rev=a660a5cb7e443eb6dcf23f8c6e27ede23de70274
dir=target/ci-inputs/flosprey
[ "$(git -C "$dir" rev-parse --verify --quiet HEAD 2>/dev/null)" != "$rev" ] || [ ! -e "$dir/.git" ] || exit 0
rm -rf "$dir"
mkdir -p "$dir"
git -C "$dir" init --quiet
git -C "$dir" sparse-checkout set --no-cone /LICENSE \
  '/src/osprey/packages/flosprey/LICENSE*' /src/osprey/packages/flosprey/NOTICE.md \
  '/src/osprey/packages/material_color_utilities/LICENSE*' /src/osprey/packages/material_color_utilities/NOTICE.md \
  /src/osprey/examples/flosprey_counter/src/ /src/osprey/examples/flosprey_display_list.ospml \
  /src/osprey/examples/flosprey_wasm_view.ospml /src/osprey/examples/flosprey_wonderous/wasm/ \
  /src/osprey/hosts/ferroui/shapes.ospml /src/osprey/hosts/wasm/ \
  /src/osprey/packages/flosprey/src/ /src/osprey/packages/material_color_utilities/src/
git -C "$dir" fetch --quiet --depth 1 --filter=blob:none https://github.com/Nimblesite/flosprey.git "$rev"
git -C "$dir" -c advice.detachedHead=false checkout --quiet FETCH_HEAD
