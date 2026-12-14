# Bookstore

The Dart application in `lib/` and the library test come verbatim from Flutter's [navigation and routing sample](https://github.com/flutter/samples/tree/0bb92c1cb5da8fb3eeb379ec1e38fd6202e190c4/navigation_and_routing). The standalone pubspec omits the upstream samples workspace and its local analyzer configuration. See LICENSE, AUTHORS and PATENTS for upstream notices.

Run `flutter test` in this directory for the reference implementation. The navigation test signs in, opens a book and its author, returns through the nested routes, opens and cancels a settings dialog, then signs out. Osprey acceptance requires this same application and journey on both mobile targets. See [plan 0063](../../../../docs/plans/flavors/dart-flavor-and-flutter.md).

Run `make -C src/osprey/packages bookstore-source FLUTTER_SAMPLES=/path/to/flutter/samples` from the repository root to verify that every file in `lib/` and the upstream library test match the pinned Git blobs.

The [adaptive navigation](../../packages/adaptive_navigation/) and [adaptive breakpoints](../../packages/adaptive_breakpoints/) packages preserve the libraries, tests, licenses and pubspecs from the releases pinned in `pubspec.lock`. Run `make -C src/osprey/packages flutter-adaptive-reference` to test these local packages together on stock Flutter and run the upstream Material suites against Flutter Gold. See plan 0063 for their remaining Osprey compiler requirements.

Run `make -C src/osprey/packages bookstore-mobile-reference DEVICE=<device-id>` against a booted Android or iOS device from `flutter devices`. The target stages the unchanged Dart sources in a temporary mobile project and runs the journey through Bookstore's own `main()` using the device's screen size. It passed on the Pixel 7 API 34 emulator with Impeller OpenGLES and on the iOS 27 simulator using stock Flutter 3.47.4.
