# Dart flavor and foundational Flutter port

**Open issues:** [#545](https://github.com/Nimblesite/osprey/issues/545) Dart overfits (OF-08) · [#518](https://github.com/Nimblesite/osprey/issues/518) `dart:core` shims return fixed values · [#504](https://github.com/Nimblesite/osprey/issues/504) Flutter example apps render wrong on the iOS Simulator · [#29](https://github.com/Nimblesite/osprey/issues/29) `.dill` output target

Goal: add Dart 3 syntax as an Osprey language flavor (`--flavor dart`, `.dart`, `dart_sources`) lowering to the canonical `osprey_ast::Program`, and port Flutter's foundational layers (`foundation`, `painting`, `rendering`, `widgets`, `material`) into `@osprey/flutter` so a basic Flutter application (counter app) compiles, lays out, renders, and handles interactive events natively on Osprey.

Contracts: [spec 0057](../../specs/language/0057-DartFlavorSyntax.md), [Language Flavors](../../specs/language/0023-LanguageFlavors.md), and `@osprey/native`'s host-independent immutable frame and control-ordinal architecture (`osprey-native/src/osprey/packages/native/`).

## Headless iOS Simulator Runs (CI & Automated E2E Note)

`xcrun simctl boot` + `simctl install` + `simctl launch` + `simctl io <udid> screenshot` run the full ARM64 iOS Simulator (`OspreyViewHostIOS` + Dart-flavor Flutter app) completely **headless** with no GUI (`DeviceHub.app` / `Simulator.app`) required. Pass `OSPREY_IOS_HEADLESS=1 make flutter-ios` to skip opening the simulator GUI — ideal for automated visual-regression goldens and headless CI/E2E runs on macOS runners.

## Material widgets and ported Material widget test suites

- [ ] [FLAVOR-DART-FLUTTER-PORT-MATRIX] `flutter` left the package backend matrix on 2026-12-13: it still matches nullable Dart values as `Result`, not the `Option` the error model gives them. Migrate it, drop it from `IN_PROGRESS`, and compile and run the Flutter E2E suite under GC and ARC again.
- [ ] [FLAVOR-DART-FLUTTER-PORT-MATRIX] Return `flutter_test`, `go_router`, `url_launcher` and `window_size` to the package backend matrix: give the last two a suite, then drop each from `IN_PROGRESS` in `src/toolchain/crates/osprey-cli/tests/python_packages.rs` once their suites pass under GC and ARC. `url_launcher` and `window_size` have no suite yet; the other two still hit three Dart-flavor gaps: a relative import with no `// osprey: namespace=` directive, `=` on a field or index, and `Uri.scheme`. None is published until then.
- [ ] [FLAVOR-DART-FLUTTER-TEST-WIDGETS] Execute the original Flutter Material suites under GC and ARC. The 206 local checks were removed in 7e280530d. The upstream divider suite passes all 14 cases on stock Flutter.

## Implemented vs Missing Flutter APIs (Scope Honesty)

`@osprey/flutter` is currently a **foundational subset** (~2K LOC) running on Osprey Native's `ui::Drawing` canvas (no Skia/Impeller C++ engine, no Dart VM):

- **Implemented:** `Key`/`ValueKey`/`NoKey`, `DiagnosticLevel`, `Color`/`Colors`, `Offset`, `Size`, `EdgeInsets`, `TextStyle`, `MainAxisAlignment`, `CrossAxisAlignment`, `BoxConstraints`, `ThemeData`/`ColorScheme`, `BuildContext`, `Icons`, `RenderNode` box layout + `DrawOp` Canvas (`DrawRect`/`DrawCircle`/`DrawText`) + `hitTestRenderTree`, `FlutterApp`/`runApp`/`tapControl`, and 26 widgets (`Text`, `Icon`, `Center`, `Padding`, `SizedBox`, `Container`, `Column`, `Row`, `ElevatedButton`, `TextButton`, `OutlinedButton`, `IconButton`, `FloatingActionButton`, `AppBar`, `Scaffold`, `MaterialApp`, `Card`, `Divider`, `Checkbox`, `Switch`, `Chip`, `ListTile`, `LinearProgressIndicator`, `SnackBar`, `AlertDialog`, `BottomNavigationBar`).
- **Missing (not yet ported):** `Element` tree & reconciliation, `StatelessWidget`/`StatefulWidget`/`State.setState` classes, `InheritedWidget`, `RenderObject`/`RenderBox` subclass hierarchy, `TextField`/`TextEditingController`/`FocusNode`, `ListView`/`SingleChildScrollView`/`Slivers`, `Stack`/`Positioned`/`Expanded`/`Flexible`/`Wrap`/`Align`/`Opacity`, `Navigator`/routing, `AnimationController`/`Tween`/`Ticker`, `GestureDetector` (drag/longPress/scale), `CustomPaint`/`Path` curves, `Radio`, `Slider`, `Drawer`, `TabBar`/`TabBarView`, `ExpansionTile`, `Tooltip` overlay, `Badge`, `CircleAvatar`, `MaterialBanner`, `Semantics`/accessibility tree, `Directionality`/RTL, and `dart:async` (`Future`/`Stream`).

## Verbatim Flutter public API: language blockers (2026-12-01)

Porting `go_router`, `provider` and Material with Flutter's public API verbatim is blocked by the language, not the libraries. Probed against the compiler at a177224f5:

| Flutter API needs | Osprey today | Evidence |
| --- | --- | --- |
| `setState`, `ChangeNotifier`, `State` fields: closures mutating captured state | Rejected: `state mutation is only allowed inside an effect handler arm` | `mut count` mutated in a returned closure |
| Nullable parameters (`Widget? child`, `VoidCallback? onPressed`, `onPressed: null` disables) | No `T?`/`null`: omitted field → `constructor requires field`; `== null` → type error | `class Button { final void Function()? onPressed; }` |
| `class MyApp extends StatelessWidget` in another file/package (open hierarchy, `build` override) | Subclasses lower to a sealed sum type only within one file | [FLAVOR-DART-CLASSES] |
| `context.watch<T>()`, `Provider.of<T>` (type-indexed lookup) | Osprey matches an `any` on its exact type ([TYPE-ANY-REIFIED]) and on a generic family ([TYPE-ANY-FAMILY]): on an `Object`, `is List`, `is Map` and `is Function` lower to family arms, and `is List<int>` or `is Map<String, int>` (a collection of scalars) to an exact arm that promotes the local (`dart_erased_collection_is`). A collection of a type that has subtypes (`is List<num>`, `is List<Widget>`) and type-indexed lookup are still open ([plan](../language/any-type-matching.md)) | spec 0004 |

The [error-model plan](../safety/error-model.md) owns Dart nullability and abort migration under [FLAVOR-DART-NULLABLE], [FLAVOR-DART-THROW], [FLAVOR-DART-NULL-CHECK] and [FLAVOR-DART-ASSERT].

Today's `@osprey/flutter` is Elm-style (`ElevatedButton(label, onPressed: A)` action values into a `FlutterApp<S, A>` reducer), so its API cannot match Flutter's callbacks. Each blocker is a language feature, decided once, then the core is rebuilt on Flutter's `Widget`/`Element`/`State` model.

## Runtime type tests for verbatim Flutter tests [FLAVOR-DART-RUNTIME-TYPE]

Upstream `divider_test.dart` (first Material test to port unchanged) needs `find.byType(Divider)`, `tester.widget(find.byType(Container))` typed by its declaration, `container.decoration! as BoxDecoration` and `tester.firstRenderObject`. The subclass encoding (record-of-closures vtables, [FLAVOR-DART-SUBCLASS]) loses the concrete type, and the AST may not change. Design, Dart frontend only:

- [ ] Each vtable base gets one slot per project subclass `X` (the index knows them all): `__asX: fn() -> X?`. A constructor fills its own and every ancestor's slot; the rest are `null`.
- [ ] `w is X` tests the slot's presence; `w as X` reads it, or raises Dart's `type 'A' is not a subtype of type 'X' in type cast` through the `DartError` path `e!` uses.
- [ ] `runtimeType` is a `__typeName` slot; a type literal (`Divider`) lowers to its class name, so `find.byType` compares names exactly as Flutter compares `runtimeType`.
- [ ] A generic method whose type parameter appears in `as T`/`is T` takes a hidden cast witness per such parameter; call sites pass it from the explicit type argument or the declared type of the binding (`final Container c = tester.widget(...)`).
- [ ] `divider_test.dart` runs byte-for-byte unchanged from `~/Documents/Code/flutter-upstream/packages/flutter/test/material/`, under GC and ARC.

Non-generic vtable instances now retain their concrete class name. The cross-library regression matches stock Dart on GC and ARC for `runtimeType`, superclass and interface membership, negation, and one evaluation of the operand. The checker rejects attempts to project that metadata from erased `Object` values. Cast slots, generic witnesses and dynamic boxing remain open.

Vtable constructors preserve concrete generic superclass arguments across intermediate generic classes ([FLAVOR-DART-GENERIC-VTABLES]). Under GC and ARC, the same `Source<num>` function distinguishes values declared with `Source<double>` and `Source<num>`, including their nested generic interfaces. Its outputs match stock Dart. Divider still stops at `this is Animation<double>` because its vtable family contains concrete classes whose type arguments are supplied at construction.

Generic concrete vtable aliases, constructors, and captured receivers now retain the class parameters. Explicit and inferred constructor arguments and a generic redirecting factory produced the same output as stock Dart on GC and ARC. The compiler rejected a string passed to an explicit `int` constructor. Runtime witnesses for those constructed arguments remain open.

## Dart static types and `Object`/`dynamic` [FLAVOR-DART-STATIC-TYPES]

Verbatim `flutter_test` declares `expect(dynamic actual, dynamic matcher)` and wraps a non-`Matcher` value with `equals` at runtime (`wrapMatcher`); `go_router` passes `Object?` and `Map<String, Object?>`. Osprey has no universal type and the AST may not change, so the Dart frontend must know each expression's Dart static type, as Dart's own front end does. Owner: osprey-publish-driver.

- [ ] A Dart static-type pass over the CST: declared types of locals, fields, parameters and returns across the project index; literal and constructor types; method return types through the class hierarchy.
- [ ] `Object`/`dynamic` lower to one generated sum: `int`, `double`, `String`, `bool`, `null`, and an instance case carrying the root vtable with its `__asX` slots ([FLAVOR-DART-RUNTIME-TYPE]). The pass boxes a value where its static type flows into `Object`/`dynamic` and unboxes on `as`/`is`.
- [ ] `==` on `Object` dispatches to the class's `operator ==` slot, else identity, as Dart does; `equals(expected)` uses it.
- [ ] `expect`, `wrapMatcher`, `findsOneWidget` and the other `flutter_test` matchers are ported from `flutter_test/lib/src/matchers.dart` and `package:matcher` with their Dart signatures.

## Mobile Impeller verification [FLAVOR-DART-FLUTTER-IMPELLER]

- [ ] Compile the complete Bookstore source graph with its pinned packages. Bookstore locks `go_router` to 16.3.0. The published package's `lib/` matches the [release source](https://github.com/flutter/packages/tree/9ec29b6d23e79e8cb83a29ad29311c903d7cd07d/packages/go_router) byte for byte. With Osprey `69cf792bc`, the app's first diagnostic is at the guarded switch in `app.dart`, and the router reports diagnostics in 18 files, including `Page<void>` inside a callback typedef and the `_NamedPath` named record type. Resolve these in the Dart CST and lower to existing Osprey AST constructs.
- [ ] Run the original routing acceptance tests through Osprey. In the release checkout, `flutter test test/shell_route_system_back_test.dart test/exception_handling_test.dart` passed all 10 cases on stock Flutter 3.47.4. The full release suite reported 386 passes, two skips and one failure. `extra_codec_test.dart`'s restoration test also fails in isolation with `RestorationBucket` used after disposal.
- [ ] Use the verified backend for full Bookstore frames, including text, clipping, scrolling, input and navigation. The current targets exercise rectangle rendering in test hosts. The iOS presenter uses the Flutter engine and Dart runtime. At engine `06a2e2a110089dff50fe635cffd2a61e1b24fbcd` upstream publishes an Android standalone SDK. A standalone iOS Metal build remains open.
- [ ] Run unmodified upstream Material widget suites through Osprey and publish file-level results. The earlier 206 checks are locally written tests. The Flutter lead confirmed their provenance on TMC. Flutter SDK `9584c6713b324636289d067944a46fd6b49df14b` has 920 framework test files matching `packages/flutter/test/**/*_test.dart`, including 195 under `material/`. The divider rendering test above adds one cross-engine fixture.

Bookstore's pinned `adaptive_navigation` 0.0.10 uses `BottomNavigationBar`, `NavigationRail` and `Drawer`. The three original Flutter suites are in `flutter_test/tests/material` and pass the pinned-source comparison. Stock Flutter 3.47.4 passed all 231 cases with the upstream Skia Gold test configuration. Run `make -C src/osprey/packages flutter-adaptive-reference` with the pinned Flutter clone. Osprey's isolated `bottom_navigation_bar_test.dart` run reaches a parser error at `List<String>.generate` under both GC and ARC.

- [ ] Build the pinned `adaptive_navigation` 0.0.10 and `adaptive_breakpoints` 0.1.7 sources with Osprey. Both Pub archives match the SHA-256 digests in Bookstore's `pubspec.lock`. Their original stock Flutter tests passed all five cases, including the four window-size comparisons. Osprey lowers the comparison declarations and calls on typed static fields ([FLAVOR-DART-ORDERING]). The unchanged `adaptive_breakpoints` source now reaches unsupported `for`-`in` and `throw`. Adaptive navigation also needs constructor assertion initializers and collection `if`/`for` lowering.

A standalone Osprey `--check` of all 195 unmodified Material files at that revision returned 195 failures. The first diagnostics in `divider_test.dart` and `card_test.dart` are at a postfix null assertion followed by a cast and at a nested function declaration, respectively. The menu button theme test reaches import resolution and needs the Flutter and Flutter Test package exports. This checks frontend readiness only. Suite execution requires the project package graph and the widget test harness.

Run `make -C src/osprey/packages flutter-upstream-suites SUITE=material/divider_test.dart` to compile the original suite and its relative helpers alongside the pinned Flutter and Flutter Test libraries under GC and ARC. The frontend lowers Flutter's redirecting factory, assertion statements and the enum shorthand patterns in `animation_controller.dart:425–426` ([FLAVOR-DART-FACTORY-REDIRECT], [FLAVOR-DART-ASSERT], [FLAVOR-DART-ENUM-SHORTHAND]). Both runs stop before widget assertions at `this is Animation<double>` in `animation.dart:346`. The cascade in `animation_controller.dart:787` now parses as a write to its receiver. Its target `Simulation.tolerance` needs shared field mutation. Superclass member access and constructor tear-offs also produce diagnostics. Set `FLUTTER_SUITE_TIMEOUT` to change the 90-second timeout per backend.

Setter cascades in local initializers match stock Dart's receiver, right-hand side, setter, getter, and method evaluation order under GC and ARC. The tested ARC run exits with zero live objects ([FLAVOR-DART-CASCADE-ASSIGN]). The nested expression-block lowering crashed on the same ARC case, so the frontend rejects setter cascades outside local initializers.

The frontend recognizes unnamed constructor tear-offs and lowers supported field initializers in the declaring library ([FLAVOR-DART-CONSTRUCTOR-TEAR-OFF], [FLAVOR-DART-CONSTRUCTOR-INITIALIZERS]). Direct calls and tear-offs match stock Dart's observable initialization order, including a cross-library vtable constructor executed under GC and ARC with zero live ARC objects. The unchanged Divider run advances past the previous `_LerpedCurve.new` diagnostic to the runtime type test in `animation_style.dart:124`. Both backends still report the earlier blockers in `animation.dart` and `animation_controller.dart`, and neither emits a widget test result.

Specialized vtable methods now resolve `this is` and `this is!` for closed supertype arguments ([FLAVOR-DART-GENERIC-VTABLES]). The cross-library regression matches stock Dart under GC and ARC for matching, mismatching, negated and covariant checks. The unchanged Divider suite still needs a runtime witness where the receiver's argument is open in `Animation<T>.drive`, as well as the checked cast that follows the assertion.

Generic vtable constructors with explicit or contextually declared closed arguments now supply Boolean receiver witnesses to inherited methods ([FLAVOR-DART-GENERIC-VTABLES]). The cross-library regression matches stock Dart on GC and ARC for `double`, `int`, and `String`, including covariance and negation. The unchanged Divider run identified open type arguments in `Animation.fromValueListenable` and the unresolved SDK type in `AlwaysStoppedAnimation<Color>`. The abstract `Animation<T>.drive` body and checked cast still require lowering, and the suite completes zero cases on both backends.

Named redirecting factories now forward the target constructor's witnesses ([FLAVOR-DART-FACTORY-REDIRECT], [FLAVOR-DART-GENERIC-VTABLES]). The cross-library regression matches stock Dart on GC and ARC for explicit and contextual type arguments, an omitted default, and reordered named arguments with observable evaluation order. The unchanged Divider suite advances past the factory diagnostic in `Animation.fromValueListenable` and still stops at the type check in `Animation<T>.drive`.


The unchanged 17-file Bookstore application graph reaches unsupported runtime type tests in `lib/src/auth.dart:31`, superclass member access in `lib/src/screens/books.dart:29`, and field assignment in `books.dart:38` on the same worktree.

Flutter Test's direct-run reporter supplies the suite result. The runner requires a successful process exit, a positive completed case count, and zero failed or skipped cases on each backend. The pinned Divider suite's stock Flutter report ends with 14 passes. The original `AnimationStatus` declaration now runs under GC and ARC, and all 16 combinations of enum case and getter match stock Dart ([FLAVOR-DART-ENUM-MEMBERS], [FLAVOR-DART-SWITCH-OR]).

The runner takes tests and helpers directly from the pinned Flutter Git tree. With no `SUITE` filter it discovers all 195 Material and 393 widget suites, including nested suites. Relative source collection succeeded for all 588 suites. Divider and the nested Material Cupertino theme suite both reached the Flutter library diagnostics under GC and ARC.

- [ ] Compile the pinned Flutter and Flutter Test `lib/` trees. A `--check` of each complete source inventory with the Dec 2 compiler reported diagnostics in 616 of 695 Flutter files and 34 of 41 Flutter Test files. The run used separate manifests for each library and stopped at frontend diagnostics before dependency linking. `make -C src/osprey/packages vendored-upstreams` verifies the complete Dart source inventory and blob contents.

[Upstream standalone SDK and artifact matrix](https://github.com/flutter/flutter/blob/9584c6713b324636289d067944a46fd6b49df14b/engine/src/flutter/impeller/toolkit/interop/README.md)
