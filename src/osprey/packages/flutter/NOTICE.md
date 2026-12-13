# @osprey/flutter: licensing and upstream acknowledgement

The Osprey implementation is provided under the [MIT license](LICENSE), Copyright (c) 2026 NIMBLESITE PTY LTD, Australia.

`@osprey/flutter` is a Dart-flavor Osprey port of foundational APIs and layout
concepts from the Flutter framework (https://flutter.dev), originally licensed
under the BSD 3-Clause License by The Flutter Authors.

## Verbatim upstream source (`lib/`)

`lib/` is Flutter's own `packages/flutter/lib` Dart source, copied byte for byte from
flutter/flutter commit `d3dd271dd42ddc96885bbb1a085665a12dd3a290` under the BSD 3-Clause
License (Copyright 2014 The Flutter Authors). It is the port's target: Osprey compiles
it unchanged once the Dart flavor accepts every construct it uses. `src/` holds the
partial port that runs today and shrinks as `lib/` compiles. CI checks every `lib/` file against its upstream Git object (`make -C src/osprey/packages vendored-upstreams`).

The cumulative expression is `MIT AND BSD-3-Clause`: NIMBLESITE PTY LTD's MIT license covers its own contributions, and LICENSES/Flutter-BSD-3-Clause.txt carries The Flutter Authors' BSD 3-Clause copyright, conditions and disclaimer for `lib/` and everything ported from it. Reproduce both with source and binary distributions containing that material.

Google's patent grant for this implementation is flutter/flutter `PATENT_GRANT` at `d3dd271dd` (https://github.com/flutter/flutter/blob/d3dd271dd42ddc96885bbb1a085665a12dd3a290/PATENT_GRANT), shipped as LICENSES/Flutter-PATENT_GRANT.txt.
