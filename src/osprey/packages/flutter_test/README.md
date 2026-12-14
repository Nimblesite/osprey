# @osprey/flutter-test

A host-independent widget testing library for `@osprey/flutter`, written in
Dart-flavor Osprey. It drives the real Osprey Flutter layout, paint, and hit-test
pipeline rather than maintaining a parallel widget implementation.

## API

- `finders.dart`: text, substring, kind, tooltip, icon, point, first/last, and
  descendant finders. `PlacedNode` preserves absolute screen coordinates.
- `matchers.dart`: count matchers and checked boolean, number, string, size, and
  offset assertions. Every assertion returns `Result<String, String>`.
- `widget_tester.dart`: immutable `WidgetTester<S, A>` sessions with app/widget
  pumping, surface resizing, coordinate-based taps, geometry queries, and canvas
  operation inspection.

## Run the upstream tests

Run `make -C src/osprey/packages vendored-upstreams` to verify the vendored files against the pinned Flutter revision. Run `make -C src/osprey/packages flutter-test` to build and execute the tests with Osprey. Each original test keeps its own setup, widget tree, actions, and assertions.

The import currently contains 17 Material suites and six widget suites. Stock Flutter passes all 14 divider cases, all 138 dialog cases, and the focused TextField editing-completion case. Osprey still stops at the first `as BoxDecoration` cast before executing those assertions. [Porting plan](../../../../docs/plans/flavors/dart-flavor-and-flutter.md) · [Source and license](NOTICE.md)
