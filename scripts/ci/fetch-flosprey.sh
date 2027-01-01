#!/usr/bin/env bash
# The pinned Flosprey Counter app, its package sources and their notices, for the website's browser tests and Pages.
set -euo pipefail
"$(dirname "$0")/fetch-pinned.sh" flosprey 4b427740b7a681de37a704538b3e278655a147de /LICENSE \
  '/src/osprey/packages/flosprey/LICENSE*' /src/osprey/packages/flosprey/NOTICE.md \
  '/src/osprey/packages/material_color_utilities/LICENSE*' /src/osprey/packages/material_color_utilities/NOTICE.md \
  /src/osprey/examples/flosprey_counter/src/ /src/osprey/examples/flosprey_display_list.ospml \
  /src/osprey/examples/flosprey_wasm_view.ospml /src/osprey/examples/flosprey_wonderous/wasm/ \
  /src/osprey/hosts/ferroui/shapes.ospml /src/osprey/hosts/wasm/ \
  /src/osprey/packages/flosprey/src/ /src/osprey/packages/material_color_utilities/src/
