# Bookstore

The Dart application in `lib/` and the library test come verbatim from Flutter's [navigation and routing sample](https://github.com/flutter/samples/tree/0bb92c1cb5da8fb3eeb379ec1e38fd6202e190c4/navigation_and_routing). The standalone pubspec omits the upstream samples workspace and its local analyzer configuration. See LICENSE, AUTHORS and PATENTS for upstream notices.

Run `flutter test` in this directory for the reference implementation. The navigation test signs in, opens a book and its author, returns through the nested routes, opens and cancels a settings dialog, then signs out. Osprey acceptance requires this same application and journey on both mobile targets. See [plan 0063](../../../../docs/plans/0063-dart-flavor-and-flutter.md).
