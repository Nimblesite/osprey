# @osprey/flutter

Foundational Flutter framework ported to Dart-flavor Osprey ([FLAVOR-DART-FLUTTER](../../../../docs/specs/language/0057-DartFlavorSyntax.md)).

## Architecture

Modeled on Flutter's layered architecture and `@osprey/native`'s host-independent immutable frame and control-ordinal dispatch model:

| File | Layer | Contents |
| --- | --- | --- |
| `src/foundation.dart` | Foundation | `Key`, `DiagnosticLevel`, immutable state helpers |
| `src/painting.dart` | Painting | `Color`, `Colors`, `Offset`, `Size`, `Rect`, `EdgeInsets`, `FontWeight`, `TextStyle`, `Alignment`, `MainAxisAlignment`, `CrossAxisAlignment`, `Axis`, `BoxConstraints` |
| `src/widgets.dart` | Widgets | `BuildContext`, `IconData`, `Icons`, `Widget` algebraic sum type, `ThemeData`, `ColorScheme` |
| `src/rendering.dart` | Rendering | `RenderNode`, box layout engine (`layoutWidget`), control binding table, structured frame tree |
| `src/material.dart` | Material | `FlutterApp`, `runApp`, `tapControl`, Material app/scaffold/FAB helpers |
| `tests/main.dart` | E2E Suite | Basic Flutter counter app mounted, laid out, tapped, and verified end to end |

## Running on iOS Simulator (GUI & Headless)

- **GUI (opens Xcode 27 `DeviceHub.app` / `Simulator.app`):** `make flutter-ios`
- **Headless (no GUI window, suitable for automated E2E & screenshot goldens):** `OSPREY_IOS_HEADLESS=1 make flutter-ios`, then capture frames with `xcrun simctl io <udid> screenshot <out.png>`.

## License

MIT for Osprey's contributions ([LICENSE](LICENSE)); the vendored and ported Flutter code is BSD-3-Clause, Copyright 2014 The Flutter Authors ([LICENSES/Flutter-BSD-3-Clause.txt](LICENSES/Flutter-BSD-3-Clause.txt)); see [NOTICE.md](NOTICE.md).
