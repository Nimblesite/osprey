# @osprey/flutter_test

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

## Run the tests

```sh
osprey src/osprey/packages/flutter_test/tests --run
osprey src/osprey/packages/flutter_test/tests --memory=arc --run
```

The suite exercises text, padding, centering, sized boxes, containers, flex
layouts, icons, Material widgets, interaction, resizing, and theme switching.
