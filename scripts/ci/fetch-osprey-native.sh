#!/usr/bin/env bash
# The pinned Osprey Native release (v0.16.1) and its Orrery example, which the playground opens on [FERROUI-WASM-NATIVE].
set -euo pipefail
"$(dirname "$0")/fetch-pinned.sh" osprey-native 31bbebea801934e6ad2bdb1672412a98e392a9a1 /LICENSE \
  /src/osprey/examples/orrery/src/ /src/osprey/packages/ferroui_native/src/ /src/osprey/packages/graphics/src/ \
  /src/osprey/packages/native/src/ /src/osprey/packages/graphics/NOTICE.md \
  /src/osprey/packages/native/NOTICE.md
