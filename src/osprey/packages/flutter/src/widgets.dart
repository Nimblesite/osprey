// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).
// osprey: namespace=flutter
// osprey: module=Widgets

import 'foundation.dart';
import 'painting.dart';

export 'foundation.dart';
export 'painting.dart';

/// Verbatim Flutter widget tree, theme context, and Material 3 widgets
/// ([FLAVOR-DART-FLUTTER-WIDGETS]).

/// Material 3 color palette for a theme, matching Flutter's `ColorScheme`.
class ColorScheme {
  final int primary;
  final int onPrimary;
  final int surface;
  final int onSurface;
  final int surfaceContainerLow;
  final int surfaceContainerHighest;
  final int shadow;
  final int outlineVariant;
  final bool isDark;
  const ColorScheme({
    this.primary = 0xFF6750A4,
    this.onPrimary = 0xFFFFFFFF,
    this.surface = 0xFFFFFBFE,
    this.onSurface = 0xFF1C1B1F,
    this.surfaceContainerLow = 0xFFF7F2FA,
    this.surfaceContainerHighest = 0xFFE6E0E9,
    this.shadow = 0xFF000000,
    this.outlineVariant = 0xFFCAC4D0,
    this.isDark = false,
  });
  factory ColorScheme.light() => ColorScheme(
    primary: 0xFF6750A4,
    onPrimary: 0xFFFFFFFF,
    surface: 0xFFFFFBFE,
    onSurface: 0xFF1C1B1F,
    surfaceContainerLow: 0xFFF7F2FA,
    surfaceContainerHighest: 0xFFE6E0E9,
    shadow: 0xFF000000,
    outlineVariant: 0xFFCAC4D0,
    isDark: false,
  );
  factory ColorScheme.dark() => ColorScheme(
    primary: 0xFFD0BCFF,
    onPrimary: 0xFF381E72,
    surface: 0xFF141218,
    onSurface: 0xFFE6E0E9,
    surfaceContainerLow: 0xFF1D1B20,
    surfaceContainerHighest: 0xFF36343B,
    shadow: 0xFF000000,
    outlineVariant: 0xFF49454F,
    isDark: true,
  );
}

/// Material typography scale, ported from
/// `packages/flutter/lib/src/material/text_theme.dart`.
class TextTheme {
  final TextStyle headlineMedium;
  final TextStyle titleLarge;
  final TextStyle titleMedium;
  final TextStyle bodyLarge;
  final TextStyle bodyMedium;
  final TextStyle bodySmall;
  final TextStyle labelLarge;
  const TextTheme({
    this.headlineMedium = const TextStyle(fontSize: 28.0, color: 0xFF1C1B1F, weight: 400),
    this.titleLarge = const TextStyle(fontSize: 22.0, color: 0xFF1C1B1F, weight: 400),
    this.titleMedium = const TextStyle(fontSize: 16.0, color: 0xFF1C1B1F, weight: 500),
    this.bodyLarge = const TextStyle(fontSize: 16.0, color: 0xFF1C1B1F, weight: 400),
    this.bodyMedium = const TextStyle(fontSize: 14.0, color: 0xFF1C1B1F, weight: 400),
    this.bodySmall = const TextStyle(fontSize: 12.0, color: 0xFF1C1B1F, weight: 400),
    this.labelLarge = const TextStyle(fontSize: 14.0, color: 0xFF1C1B1F, weight: 500),
  });
}

/// Visual theme propagated through `BuildContext`, matching Flutter's `ThemeData`.
class ThemeData {
  final ColorScheme colorScheme;
  final TextTheme textTheme;
  final bool useMaterial3;
  final double defaultFontSize;
  const ThemeData({
    this.colorScheme = const ColorScheme(),
    this.textTheme = const TextTheme(),
    this.useMaterial3 = true,
    this.defaultFontSize = 14.0,
  });
  factory ThemeData.light() => ThemeData(
    colorScheme: ColorScheme.light(),
    textTheme: const TextTheme(),
    useMaterial3: true,
    defaultFontSize: 14.0,
  );
  factory ThemeData.dark() => ThemeData(
    colorScheme: ColorScheme.dark(),
    textTheme: const TextTheme(),
    useMaterial3: true,
    defaultFontSize: 14.0,
  );
  factory ThemeData.from({required ColorScheme colorScheme}) => ThemeData(
    colorScheme: colorScheme,
    textTheme: const TextTheme(),
    useMaterial3: true,
    defaultFontSize: 14.0,
  );
}

/// A widget that declares a preferred size, ported from
/// `packages/flutter/lib/src/widgets/preferred_size.dart`.
typedef PreferredSizeWidget = Widget;

/// Imperative route stack widget and helpers, ported from
/// `packages/flutter/lib/src/widgets/navigator.dart`.
class Navigator extends Widget {
  final Key? key;
  final bool requestFocus;
  final String? restorationScopeId;
  final List<Page<Object?>> pages;
  final List<Object> observers;
  final bool Function(Route<Object?>, Object?)? onPopPage;

  static NavigatorState of(BuildContext context) => NavigatorState(context);

  static NavigatorState? maybeOf(BuildContext context) => NavigatorState(context);

  static void pop(BuildContext context) {
    final _ = context;
  }

  const Navigator({
    this.key,
    this.requestFocus = true,
    this.restorationScopeId,
    this.pages = const <Page<Object?>>[],
    this.observers = const <Object>[],
    this.onPopPage,
  });
}

/// Data that might be useful in constructing a `Route`, ported from
/// `packages/flutter/lib/src/widgets/navigator.dart`.
class RouteSettings {
  final String? name;
  final Object? arguments;
  const RouteSettings({this.name, this.arguments});
}

/// Abstract route in a `Navigator`, ported from
/// `packages/flutter/lib/src/widgets/navigator.dart`.
abstract class Route<T> {
  final RouteSettings settings;
  const Route({this.settings = const RouteSettings()});
  bool get willHandlePopInternally => false;
  bool get isCurrent => true;
  T? get completed => null;
  bool didPop(Object? result) {
    final _ = result != null;
    return true;
  }
}

/// Controller for hero animations between routes, ported from
/// `packages/flutter/lib/src/widgets/heroes.dart`.
class HeroController {
  const HeroController();
}

/// Imperative navigator state handle, ported from
/// `packages/flutter/lib/src/widgets/navigator.dart`.
class NavigatorState {
  final BuildContext context;
  const NavigatorState(this.context);
  void push<T>(Route<T> route) {
    final _ = route;
  }
  bool canPop() => false;
  void pop([Object? result]) {
    final _ = result != null;
  }
  bool maybePop([Object? result]) {
    final _ = result != null;
    return false;
  }
}

/// Material adaptive page that builds a `MaterialPageRoute`, ported from
/// `packages/flutter/lib/src/material/page.dart`.
class MaterialPage<T> extends Page<T> {
  final Widget child;
  final bool maintainState;
  final bool fullscreenDialog;
  final bool allowSnapshotting;
  const MaterialPage({
    required this.child,
    this.maintainState = true,
    this.fullscreenDialog = false,
    this.allowSnapshotting = true,
    super.key,
    super.name,
    super.arguments,
    super.restorationId,
  });
  @override
  Route<T> createRoute(BuildContext context) => MaterialPageRoute<T>(
    builder: (ctx) => child,
    settings: this,
  );
}

/// Modal route that replaces the entire screen, ported from
/// `packages/flutter/lib/src/widgets/pages.dart`.
abstract class PageRoute<T> extends Route<T> {
  const PageRoute({super.settings});
}

/// Modal route that blocks interaction with previous routes, ported from
/// `packages/flutter/lib/src/widgets/routes.dart`.
abstract class ModalRoute<T> extends PageRoute<T> {
  const ModalRoute({super.settings});
  static ModalRoute<Object?>? of(BuildContext context) {
    final _ = context;
    return null;
  }
}

/// Material adaptive page route, ported from
/// `packages/flutter/lib/src/material/page.dart`.
class MaterialPageRoute<T> extends PageRoute<T> {
  final Widget Function(BuildContext) builder;
  const MaterialPageRoute({required this.builder, super.settings});
}

/// Describes the configuration of a `Route`, ported from
/// `packages/flutter/lib/src/widgets/navigator.dart`.
abstract class Page<T> extends RouteSettings {
  final Key? key;
  final String? restorationId;
  const Page({this.key, super.name, super.arguments, this.restorationId});
  Route<T> createRoute(BuildContext context);
}

/// Ambient media query data lookup, ported from
/// `packages/flutter/lib/src/widgets/media_query.dart`.
class MediaQuery {
  static Size sizeOf(BuildContext context) => context.viewportSize;
}

/// Easing curve descriptor, ported from
/// `packages/flutter/lib/src/animation/curves.dart`.
class Curve {
  final String name;
  const Curve(this.name);
}

/// Common Material easing curves, ported from
/// `packages/flutter/lib/src/animation/curves.dart`.
class Curves {
  static const Curve easeIn = Curve('easeIn');
  static const Curve easeOut = Curve('easeOut');
  static const Curve easeInOut = Curve('easeInOut');
  static const Curve linear = Curve('linear');
}

/// Transforms a double animation with a `Curve`, ported from
/// `packages/flutter/lib/src/animation/tween.dart`.
class CurveTween {
  final Curve curve;
  const CurveTween({required this.curve});
}

/// Minimal animation handle, ported from
/// `packages/flutter/lib/src/animation/animation.dart`.
class Animation<T> {
  final T value;
  const Animation(this.value);
  Animation<double> drive(CurveTween tween) {
    final _ = tween;
    return const Animation<double>(1.0);
  }
}

/// Animates the opacity of a widget, ported from
/// `packages/flutter/lib/src/widgets/transitions.dart`.
class FadeTransition extends Widget {
  final Animation<double> opacity;
  final Widget? child;
  const FadeTransition({required this.opacity, this.child});
}

/// A piece of routing information, ported from
/// `packages/flutter/lib/src/widgets/router.dart`.
class RouteInformation {
  final Uri uri;
  final Object? state;
  const RouteInformation({required this.uri, this.state});
}

/// Parses `RouteInformation` into a configuration of type `T`, ported from
/// `packages/flutter/lib/src/widgets/router.dart`.
abstract class RouteInformationParser<T> {
  const RouteInformationParser();
  T parseRouteInformation(RouteInformation routeInformation);
  RouteInformation? restoreRouteInformation(T configuration) => null;
}

/// Provides `RouteInformation` updates to a `Router`, ported from
/// `packages/flutter/lib/src/widgets/router.dart`.
abstract class RouteInformationProvider extends ChangeNotifier {
  final RouteInformation value;
  RouteInformationProvider({required this.value});
  void routerReportsNewRouteInformation(RouteInformation routeInformation) {
    final _ = routeInformation;
  }
}

/// Dispatches system back button events, ported from
/// `packages/flutter/lib/src/widgets/router.dart`.
abstract class BackButtonDispatcher {
  const BackButtonDispatcher();
  bool invokeCallback() => false;
}

/// Delegate that builds the widget tree for a `Router`, ported from
/// `packages/flutter/lib/src/widgets/router.dart`.
abstract class RouterDelegate<T> extends Listenable {
  const RouterDelegate();
  Widget build(BuildContext context);
  bool popRoute();
  void setNewRoutePath(T configuration);
  T? get currentConfiguration => null;
}

/// Root back button dispatcher, ported from
/// `packages/flutter/lib/src/widgets/router.dart`.
class RootBackButtonDispatcher extends BackButtonDispatcher {
  const RootBackButtonDispatcher();
}

/// Root of the render tree bound to a `FlutterView`, ported from
/// `packages/flutter/lib/src/rendering/view.dart`.
class RenderView {
  final FlutterView? flutterView;
  bool automaticSystemUiAdjustment;
  RenderView({this.flutterView, this.automaticSystemUiAdjustment = true});
}

/// Platform dispatcher metadata, ported from `dart:ui`.
class PlatformDispatcher {
  final FlutterView? implicitView;
  const PlatformDispatcher({this.implicitView});
  String get defaultRouteName => '/';
}

/// Framework binding initializer stub.
class WidgetsFlutterBinding {
  static WidgetsBinding ensureInitialized() => WidgetsBinding.instance;
}

/// Widgets framework binding singleton, ported from
/// `packages/flutter/lib/src/widgets/binding.dart`.
class WidgetsBinding {
  const WidgetsBinding();
  static final WidgetsBinding instance = WidgetsBinding();
  PlatformDispatcher get platformDispatcher => const PlatformDispatcher();
  List<RenderView> get renderViews => const <RenderView>[];
  void addPostFrameCallback(void Function(Duration) callback) {
    final _ = callback;
  }
  void scheduleFrame() {}
  void addObserver(Object observer) {
    final _ = observer;
  }
  void removeObserver(Object observer) {
    final _ = observer;
  }
}

/// Configuration bundle passed to `Router.withConfig` / `MaterialApp.router`,
/// ported from `packages/flutter/lib/src/widgets/router.dart`.
class RouterConfig<T> {
  final RouteInformationProvider? routeInformationProvider;
  final RouteInformationParser<T>? routeInformationParser;
  final RouterDelegate<T> routerDelegate;
  final BackButtonDispatcher? backButtonDispatcher;
  const RouterConfig({
    this.routeInformationProvider,
    this.routeInformationParser,
    required this.routerDelegate,
    this.backButtonDispatcher,
  });
}

/// Display a Material dialog above the current contents of the app, ported from
/// `packages/flutter/lib/src/material/dialog.dart`.
T? showDialog<T>({
  required BuildContext context,
  required Widget Function(BuildContext) builder,
}) {
  final _ = builder(context);
  return null;
}

/// Inherited build context passed to widget `build` methods, ported from
/// `packages/flutter/lib/src/widgets/framework.dart`.
abstract class BuildContext {
  final ThemeData theme;
  final Size viewportSize;
  final bool mounted;
  final Widget? widget;
  const BuildContext(this.theme, this.viewportSize, {this.mounted = true, this.widget});
  Widget? dependOnInheritedWidgetOfExactType(String typeName) {
    final _ = typeName;
    return null;
  }
  Element? getElementForInheritedWidgetOfExactType(String typeName) {
    final _ = typeName;
    return null;
  }
  Widget? findAncestorWidgetOfExactType(String typeName) {
    final _ = typeName;
    return null;
  }
  Object? findAncestorStateOfType(String typeName) {
    final _ = typeName;
    return null;
  }
}

/// Default `BuildContext` for `State.context` outside `build`.
BuildContext stateDefaultContext() => Element(ThemeData.light(), const Size(390.0, 844.0));

/// Instantiation of a `Widget` at a location in the tree, ported from
/// `packages/flutter/lib/src/widgets/framework.dart`.
class Element extends BuildContext {
  const Element(super.theme, super.viewportSize, {super.mounted = true, super.widget});
}

/// Registers a restorable property with `RestorationMixin` (no-op shim).
void registerForRestoration(Object property, String restorationId) {
  final _ = property;
  final _ = restorationId;
}

/// Base class for restorable state properties, ported from
/// `packages/flutter/lib/src/widgets/restoration_properties.dart`.
abstract class RestorableProperty<T> {
  const RestorableProperty();
  T get value => createDefaultValue();
  set value(T newValue) {
    final _ = newValue;
  }
  T createDefaultValue();
  T fromPrimitives(Object? data);
  void initWithValue(T value);
  Object? toPrimitives();
  void addListener(void Function() listener) {
    final _ = listener;
  }
  void removeListener(void Function() listener) {
    final _ = listener;
  }
  void notifyListeners() {}
  void dispose() {}
}

/// Theme lookup matching Flutter's `Theme.of(context)`.
class Theme {
  static ThemeData of(BuildContext context) => context.theme;
}

/// Semantic icon descriptor matching Flutter's `IconData`.
class IconData {
  final String name;
  final int codePoint;
  const IconData(this.name, this.codePoint);
}

/// Built-in Material icon constants matching Flutter's `Icons`.
class Icons {
  static const IconData add = IconData('add', 0xe047);
  static const IconData remove = IconData('remove', 0xe516);
  static const IconData refresh = IconData('refresh', 0xe514);
  static const IconData home = IconData('home', 0xe318);
  static const IconData settings = IconData('settings', 0xe57f);
  static const IconData check = IconData('check', 0xe156);
  static const IconData close = IconData('close', 0xe16a);
  static const IconData book = IconData('book', 0xe0ef);
  static const IconData person = IconData('person', 0xe491);
  static const IconData arrow_back = IconData('arrow_back', 0xe092);
  static const IconData menu = IconData('menu', 0xe3dc);
  static const IconData search = IconData('search', 0xe567);
  static const IconData delete = IconData('delete', 0xe1b9);
  static const IconData edit = IconData('edit', 0xe21a);
  static const IconData favorite = IconData('favorite', 0xe25b);
  static const IconData info = IconData('info', 0xe33c);
  static const IconData warning = IconData('warning', 0xe6cb);
  static const IconData people = IconData('people', 0xe486);
  static const IconData new_releases = IconData('new_releases', 0xe41d);
  static const IconData list = IconData('list', 0xe384);
}

/// Signature for a function that creates a widget, ported from
/// `packages/flutter/lib/src/widgets/framework.dart`.
typedef WidgetBuilder = Widget Function(BuildContext context);

/// Input field value matching `packages/flutter/lib/src/services/text_input.dart`.
class TextEditingValue {
  final String text;
  static const TextEditingValue empty = TextEditingValue();
  const TextEditingValue({this.text = ''});
}

/// Controller for an editable text field, ported from
/// `packages/flutter/lib/src/widgets/editable_text.dart`.
class TextEditingController {
  final TextEditingValue value;
  const TextEditingController({this.value = const TextEditingValue()});
}

/// Input field decoration matching Flutter's `InputDecoration`.
class InputDecoration {
  final String? labelText;
  final String? hintText;
  const InputDecoration({this.labelText, this.hintText});
}

/// Destination item for `BottomNavigationBar`.
class BottomNavigationBarItem {
  final Widget icon;
  final String label;
  const BottomNavigationBarItem({required this.icon, required this.label});
}

/// Immutable Flutter widget tree (verbatim non-generic `Widget`).
sealed class Widget {}

/// Lowered target for any `class Foo extends StatelessWidget`.
class Stateless extends Widget {
  final String typeName;
  final Widget Function(BuildContext) build;
  const Stateless(this.typeName, this.build);
}

/// Lowered target for any `class Foo extends InheritedWidget` / `InheritedNotifier`.
class InheritedScope extends Widget {
  final String typeName;
  final Object? data;
  final Widget child;
  const InheritedScope(this.typeName, this.data, this.child);
}

/// Abstract base class for user-defined stateless widgets.
abstract class StatelessWidget extends Widget {
  final Key? key;
  const StatelessWidget({this.key});
  Widget build(BuildContext context);
  void debugFillProperties(DiagnosticPropertiesBuilder properties) {
    final _ = properties;
  }
}

/// Abstract base class for user-defined stateful widgets.
abstract class StatefulWidget extends Widget {
  final Key? key;
  const StatefulWidget({this.key});
  void debugFillProperties(DiagnosticPropertiesBuilder properties) {
    final _ = properties;
  }
}

/// Abstract base class for widgets that propagate information down the tree.
abstract class InheritedWidget extends Widget {
  final Key? key;
  final Widget child;
  const InheritedWidget({this.key, required this.child});
  bool updateShouldNotify(InheritedWidget oldWidget);
  void debugFillProperties(DiagnosticPropertiesBuilder properties) {
    final _ = properties;
  }
}

/// An inherited widget for a `Listenable` notifier, ported from
/// `packages/flutter/lib/src/widgets/inherited_notifier.dart`.
abstract class InheritedNotifier<T> extends InheritedWidget {
  final T? notifier;
  const InheritedNotifier({super.key, this.notifier, required super.child});
  @override
  bool updateShouldNotify(InheritedNotifier<T> oldWidget) => false;
}

/// A widget that delegates its build to a callback, ported from
/// `packages/flutter/lib/src/widgets/basic.dart` (`Builder`).
class Builder extends Widget {
  final Widget Function(BuildContext) builder;
  const Builder({required this.builder});
}

/// A run of text with a single style, matching Flutter's `Text`.
class Text extends Widget {
  final String data;
  final TextStyle? style;
  final TextDirection? textDirection;
  const Text(this.data, {this.style, this.textDirection});
}

/// A run of selectable text, ported from `packages/flutter/lib/src/material/selectable_text.dart`.
class SelectableText extends Widget {
  final String data;
  final TextStyle? style;
  const SelectableText(this.data, {this.style});
}

/// A graphical icon widget, matching Flutter's `Icon`.
class Icon extends Widget {
  final IconData icon;
  final double? size;
  final int? color;
  const Icon(this.icon, {this.size, this.color});
}

/// Centers its child within itself, matching Flutter's `Center`.
class Center extends Widget {
  final Widget? child;
  const Center({this.child});
}

/// Aligns its child within itself, matching Flutter's `Align`.
class Align extends Widget {
  final Alignment alignment;
  final Widget? child;
  const Align({this.alignment = const Alignment(0.0, 0.0), this.child});
}

/// Insets its child by `padding`, matching Flutter's `Padding`.
class Padding extends Widget {
  final EdgeInsets padding;
  final Widget? child;
  const Padding({required this.padding, this.child});
}

/// A box with a specified size, matching Flutter's `SizedBox`.
class SizedBox extends Widget {
  final Key? key;
  final double? width;
  final double? height;
  final Widget? child;
  const SizedBox({this.key, this.width, this.height, this.child});
  factory SizedBox.expand({Key? key, Widget? child}) =>
      SizedBox(key: key, width: 1000000.0, height: 1000000.0, child: child);
  factory SizedBox.shrink({Key? key, Widget? child}) =>
      SizedBox(key: key, width: 0.0, height: 0.0, child: child);
  factory SizedBox.fromSize({Key? key, Size? size, Widget? child}) =>
      SizedBox(key: key, width: size?.width, height: size?.height, child: child);
  factory SizedBox.square({Key? key, double? dimension, Widget? child}) =>
      SizedBox(key: key, width: dimension, height: dimension, child: child);
}

/// A widget that draws a box representing where other widgets will one day be added.
class Placeholder extends Widget {
  final int color;
  final double strokeWidth;
  final double fallbackWidth;
  final double fallbackHeight;
  final Widget? child;
  const Placeholder({
    this.color = 0xFF455A64,
    this.strokeWidth = 2.0,
    this.fallbackWidth = 400.0,
    this.fallbackHeight = 400.0,
    this.child,
  });
}

/// Imposes additional `BoxConstraints` on its child.
class ConstrainedBox extends Widget {
  final BoxConstraints constraints;
  final Widget? child;
  const ConstrainedBox({required this.constraints, this.child});
}

/// Expands a child of a `Row` or `Column`, matching Flutter's `Expanded`.
class Expanded extends Widget {
  final int flex;
  final Widget child;
  const Expanded({this.flex = 1, required this.child});
}

/// Convenience widget combining painting, positioning, and sizing.
class Container extends Widget {
  final int? color;
  final EdgeInsets? padding;
  final EdgeInsets? margin;
  final double? width;
  final double? height;
  final BoxDecoration? decoration;
  final Alignment? alignment;
  final BoxConstraints? constraints;
  final Widget? child;
  const Container({
    this.color,
    this.padding,
    this.margin,
    this.width,
    this.height,
    this.decoration,
    this.alignment,
    this.constraints,
    this.child,
  });
}

/// Paints a `BoxDecoration` around its child.
class DecoratedBox extends Widget {
  final BoxDecoration decoration;
  final Widget? child;
  const DecoratedBox({required this.decoration, this.child});
}

/// Determines the ambient `TextDirection`, matching Flutter's `Directionality`.
class Directionality extends Widget {
  final TextDirection textDirection;
  final Widget child;
  const Directionality({required this.textDirection, required this.child});
}

/// Insets its child to avoid operating system intrusions.
class SafeArea extends Widget {
  final Widget child;
  const SafeArea({required this.child});
}

/// A box in which a single widget can be scrolled.
class SingleChildScrollView extends Widget {
  final Widget? child;
  const SingleChildScrollView({this.child});
}

/// Displays its children in a vertical array, matching Flutter's `Column`.
class Column extends Widget {
  final MainAxisAlignment mainAxisAlignment;
  final MainAxisSize mainAxisSize;
  final CrossAxisAlignment crossAxisAlignment;
  final TextDirection? textDirection;
  final double spacing;
  final List<Widget> children;
  const Column({
    this.mainAxisAlignment = MainAxisAlignment.start,
    this.mainAxisSize = MainAxisSize.max,
    this.crossAxisAlignment = CrossAxisAlignment.center,
    this.textDirection,
    this.spacing = 0.0,
    this.children = const [],
  });
}

/// Displays its children in a horizontal array, matching Flutter's `Row`.
class Row extends Widget {
  final MainAxisAlignment mainAxisAlignment;
  final MainAxisSize mainAxisSize;
  final CrossAxisAlignment crossAxisAlignment;
  final TextDirection? textDirection;
  final double spacing;
  final List<Widget> children;
  const Row({
    this.mainAxisAlignment = MainAxisAlignment.start,
    this.mainAxisSize = MainAxisSize.max,
    this.crossAxisAlignment = CrossAxisAlignment.center,
    this.textDirection,
    this.spacing = 0.0,
    this.children = const [],
  });
}

/// Displays its children in a one-dimensional array, ported from
/// `packages/flutter/lib/src/widgets/basic.dart` (`Flex`).
class Flex extends Widget {
  final Axis direction;
  final MainAxisAlignment mainAxisAlignment;
  final MainAxisSize mainAxisSize;
  final CrossAxisAlignment crossAxisAlignment;
  final TextDirection? textDirection;
  final Clip clipBehavior;
  final double spacing;
  final List<Widget> children;
  const Flex({
    required this.direction,
    this.mainAxisAlignment = MainAxisAlignment.start,
    this.mainAxisSize = MainAxisSize.max,
    this.crossAxisAlignment = CrossAxisAlignment.center,
    this.textDirection,
    this.clipBehavior = Clip.none,
    this.spacing = 0.0,
    this.children = const [],
  });
}

/// Controls how a child of a `Row`, `Column`, or `Flex` flexes, ported from
/// `packages/flutter/lib/src/widgets/basic.dart` (`Flexible`).
class Flexible extends Widget {
  final int flex;
  final FlexFit fit;
  final Widget child;
  const Flexible({this.flex = 1, this.fit = FlexFit.loose, required this.child});
}

/// Positions its children relative to the edges of its box, ported from
/// `packages/flutter/lib/src/widgets/basic.dart` (`Stack`).
class Stack extends Widget {
  final Alignment alignment;
  final TextDirection? textDirection;
  final StackFit fit;
  final Clip clipBehavior;
  final List<Widget> children;
  const Stack({
    this.alignment = const Alignment(-1.0, -1.0),
    this.textDirection,
    this.fit = StackFit.loose,
    this.clipBehavior = Clip.hardEdge,
    this.children = const [],
  });
}

/// Controls where a child of a `Stack` is positioned, ported from
/// `packages/flutter/lib/src/widgets/basic.dart` (`Positioned`).
class Positioned extends Widget {
  final double? left;
  final double? top;
  final double? right;
  final double? bottom;
  final double? width;
  final double? height;
  final Widget child;
  const Positioned({
    this.left,
    this.top,
    this.right,
    this.bottom,
    this.width,
    this.height,
    required this.child,
  });
}

/// Paints its area with a specified `Color`, ported from
/// `packages/flutter/lib/src/widgets/basic.dart` (`ColoredBox`).
class ColoredBox extends Widget {
  final Color color;
  final Widget? child;
  const ColoredBox({required this.color, this.child});
}

/// Detects gestures on its child, ported from
/// `packages/flutter/lib/src/widgets/gesture_detector.dart`.
class GestureDetector extends Widget {
  final VoidCallback? onTap;
  final Widget? child;
  const GestureDetector({this.onTap, this.child});
}

/// A scrollable list of widgets arranged linearly, matching Flutter's `ListView`.
class ListView extends Widget {
  final List<Widget> children;
  const ListView({this.children = const []});
  factory ListView.builder({
    required int itemCount,
    required Widget Function(BuildContext, int) itemBuilder,
  }) {
    final ctx = Element(ThemeData.light(), Size(width: 800.0, height: 600.0));
    return ListView(
      children: [for (int i = 0; i < itemCount; i++) itemBuilder(ctx, i)],
    );
  }
}

/// A flexible space that can be used to adjust spacing in a `Row` or `Column`,
/// ported from `packages/flutter/lib/src/widgets/spacer.dart`.
class Spacer extends Widget {
  final int flex;
  const Spacer({this.flex = 1});
}

/// A Material Design panel that slides in horizontally from the edge of a
/// `Scaffold`, ported from `packages/flutter/lib/src/material/drawer.dart`.
class Drawer extends Widget {
  final Widget? child;
  const Drawer({this.child});
}

/// Destination item inside a `NavigationRail`, ported from
/// `packages/flutter/lib/src/material/navigation_rail.dart`.
class NavigationRailDestination {
  final Widget icon;
  final Widget? selectedIcon;
  final Widget label;
  const NavigationRailDestination({
    required this.icon,
    this.selectedIcon,
    required this.label,
  });
}

/// A Material Design navigation rail, ported from
/// `packages/flutter/lib/src/material/navigation_rail.dart`.
class NavigationRail extends Widget {
  final List<NavigationRailDestination> destinations;
  final int? selectedIndex;
  final void Function(int)? onDestinationSelected;
  final Widget? leading;
  final Widget? trailing;
  final bool extended;
  const NavigationRail({
    required this.destinations,
    this.selectedIndex,
    this.onDestinationSelected,
    this.leading,
    this.trailing,
    this.extended = false,
  });
}

/// Defines how a `BottomNavigationBar` lays out its items, ported from
/// `packages/flutter/lib/src/material/bottom_navigation_bar.dart`.
enum BottomNavigationBarType {
  fixed,
  shifting,
}

/// The various kinds of material in Material Design, ported from
/// `packages/flutter/lib/src/material/material.dart`.
enum MaterialType {
  canvas,
  card,
  circle,
  button,
  transparency,
}

/// A piece of Material surface, ported from `packages/flutter/lib/src/material/material.dart`.
class Material extends Widget {
  final MaterialType type;
  final int? color;
  final int? shadowColor;
  final int? surfaceTintColor;
  final double elevation;
  final TextStyle? textStyle;
  final BorderRadius? borderRadius;
  final ShapeBorder? shape;
  final bool borderOnForeground;
  final Clip clipBehavior;
  final Duration animationDuration;
  final Widget? child;
  const Material({
    this.type = MaterialType.canvas,
    this.color,
    this.shadowColor,
    this.surfaceTintColor,
    this.elevation = 0.0,
    this.textStyle,
    this.borderRadius,
    this.shape,
    this.borderOnForeground = true,
    this.clipBehavior = Clip.none,
    this.animationDuration = const Duration(milliseconds: 200),
    this.child,
  });
}

/// A Material Design card, matching Flutter's `Card` (elevated, filled, outlined).
class Card extends Widget {
  final int? color;
  final int? shadowColor;
  final int? surfaceTintColor;
  final double? elevation;
  final ShapeBorder? shape;
  final EdgeInsets? margin;
  final Clip? clipBehavior;
  final String variant;
  final Widget? child;
  const Card({
    this.color,
    this.shadowColor,
    this.surfaceTintColor,
    this.elevation,
    this.shape,
    this.margin,
    this.clipBehavior,
    this.variant = 'elevated',
    this.child,
  });
  static Widget filled({
    int? color,
    int? shadowColor,
    int? surfaceTintColor,
    double? elevation,
    ShapeBorder? shape,
    EdgeInsets? margin,
    Clip? clipBehavior,
    Widget? child,
  }) => Card(
    color: color,
    shadowColor: shadowColor,
    surfaceTintColor: surfaceTintColor,
    elevation: elevation ?? 0.0,
    shape: shape,
    margin: margin,
    clipBehavior: clipBehavior,
    variant: 'filled',
    child: child,
  );
  static Widget outlined({
    int? color,
    int? shadowColor,
    int? surfaceTintColor,
    double? elevation,
    ShapeBorder? shape,
    EdgeInsets? margin,
    Clip? clipBehavior,
    Widget? child,
  }) => Card(
    color: color,
    shadowColor: shadowColor,
    surfaceTintColor: surfaceTintColor,
    elevation: elevation ?? 0.0,
    shape: shape,
    margin: margin,
    clipBehavior: clipBehavior,
    variant: 'outlined',
    child: child,
  );
}

/// A thin horizontal line with padding, matching Flutter's `Divider`.
class Divider extends Widget {
  final double? height;
  final double? thickness;
  final double? indent;
  final double? endIndent;
  final int? color;
  final BorderRadius? radius;
  const Divider({
    this.height,
    this.thickness,
    this.indent,
    this.endIndent,
    this.color,
    this.radius,
  });

  /// Creates a `BorderSide` for a divider, matching Flutter's `Divider.createBorderSide`.
  static BorderSide createBorderSide(BuildContext? context, {int? color, double? width}) {
    final fallbackColor = switch (context) {
      Success(value: final c) => c.theme.colorScheme.outlineVariant,
      Error(message: _) => Colors.black,
    };
    final effectiveColor = color ?? fallbackColor;
    final effectiveWidth = width ??
        switch (context) {
          Success(value: final c) => c.theme.useMaterial3 ? 1.0 : 0.0,
          Error(message: _) => 0.0,
        };
    return BorderSide(color: effectiveColor, width: effectiveWidth);
  }
}

/// A thin vertical line with padding on either side, matching Flutter's `VerticalDivider`.
class VerticalDivider extends Widget {
  final double? width;
  final double? thickness;
  final double? indent;
  final double? endIndent;
  final int? color;
  final BorderRadius? radius;
  const VerticalDivider({
    this.width,
    this.thickness,
    this.indent,
    this.endIndent,
    this.color,
    this.radius,
  });
}

/// A Material Design elevated button, matching Flutter's `ElevatedButton`.
class ElevatedButton extends Widget {
  final VoidCallback? onPressed;
  final Widget? child;
  const ElevatedButton({required this.onPressed, required this.child});
}

/// A Material Design text button, matching Flutter's `TextButton`.
class TextButton extends Widget {
  final VoidCallback? onPressed;
  final Widget child;
  const TextButton({required this.onPressed, required this.child});
}

/// An iOS-style button, matching Flutter's `CupertinoButton`
/// (`packages/flutter/lib/src/cupertino/button.dart`). It is laid out and
/// tapped as the leaf button it is, like `TextButton`.
class CupertinoButton extends Widget {
  final Widget child;
  final VoidCallback? onPressed;
  const CupertinoButton({required this.child, this.onPressed});
}

/// A Material 3 filled button, matching Flutter's `FilledButton`.
class FilledButton extends Widget {
  final VoidCallback? onPressed;
  final Widget? child;
  const FilledButton({required this.onPressed, required this.child});
}

/// A Material Design outlined button, matching Flutter's `OutlinedButton`.
class OutlinedButton extends Widget {
  final VoidCallback? onPressed;
  final Widget child;
  const OutlinedButton({required this.onPressed, required this.child});
}

/// A Material Design icon button, matching Flutter's `IconButton`.
class IconButton extends Widget {
  final Widget icon;
  final VoidCallback? onPressed;
  final String? tooltip;
  final double? iconSize;
  const IconButton({
    required this.icon,
    required this.onPressed,
    this.tooltip,
    this.iconSize,
  });
}

/// A Material Design floating action button.
class FloatingActionButton extends Widget {
  final VoidCallback? onPressed;
  final String? tooltip;
  final Widget? child;
  const FloatingActionButton({required this.onPressed, this.tooltip, this.child});
}

/// A Material Design checkbox, matching Flutter's `Checkbox`.
class Checkbox extends Widget {
  final bool value;
  final void Function(bool?)? onChanged;
  final int? activeColor;
  const Checkbox({required this.value, required this.onChanged, this.activeColor});
}

/// A Material Design switch, matching Flutter's `Switch`.
class Switch extends Widget {
  final bool value;
  final void Function(bool)? onChanged;
  final int? activeColor;
  const Switch({required this.value, required this.onChanged, this.activeColor});
}

/// A Material Design chip, matching Flutter's `Chip`.
class Chip extends Widget {
  final Widget label;
  final int? backgroundColor;
  final VoidCallback? onDeleted;
  const Chip({required this.label, this.backgroundColor, this.onDeleted});
}

/// A single fixed-height row, matching Flutter's `ListTile`.
class ListTile extends Widget {
  final Widget? leading;
  final Widget? title;
  final Widget? subtitle;
  final Widget? trailing;
  final bool selected;
  final bool enabled;
  final bool dense;
  final VoidCallback? onTap;
  const ListTile({
    this.leading,
    this.title,
    this.subtitle,
    this.trailing,
    this.selected = false,
    this.enabled = true,
    this.dense = false,
    this.onTap,
  });
}

/// A Material Design linear progress indicator.
class LinearProgressIndicator extends Widget {
  final double? value;
  final int? color;
  final int? backgroundColor;
  final double? minHeight;
  const LinearProgressIndicator({
    this.value,
    this.color,
    this.backgroundColor,
    this.minHeight,
  });
}

/// A Material Design circular progress indicator.
class CircularProgressIndicator extends Widget {
  final double? value;
  final int? color;
  final int? backgroundColor;
  const CircularProgressIndicator({this.value, this.color, this.backgroundColor});
}

/// A Material Design text field, matching Flutter's `TextField`.
class TextField extends Widget {
  final TextEditingController? controller;
  final InputDecoration? decoration;
  final bool obscureText;
  final void Function(String)? onChanged;
  const TextField({this.controller, this.decoration, this.obscureText = false, this.onChanged});
}

/// A Material Design dialog, ported from `packages/flutter/lib/src/material/dialog.dart`.
class Dialog extends Widget {
  final int? backgroundColor;
  final double? elevation;
  final int? shadowColor;
  final int? surfaceTintColor;
  final EdgeInsets? insetPadding;
  final Clip? clipBehavior;
  final ShapeBorder? shape;
  final Alignment? alignment;
  final Widget? child;
  const Dialog({
    this.backgroundColor,
    this.elevation,
    this.shadowColor,
    this.surfaceTintColor,
    this.insetPadding,
    this.clipBehavior,
    this.shape,
    this.alignment,
    this.child,
  });
}

/// A lightweight message with an optional action, matching Flutter's `SnackBar`.
class SnackBar extends Widget {
  final Widget content;
  final String? actionLabel;
  final VoidCallback? onAction;
  const SnackBar({required this.content, this.actionLabel, this.onAction});
}

/// A Material Design alert dialog, matching Flutter's `AlertDialog`.
class AlertDialog extends Widget {
  final Widget? title;
  final Widget? content;
  final List<Widget> actions;
  const AlertDialog({this.title, this.content, this.actions = const []});
}

/// A Material Design bottom navigation bar.
class BottomNavigationBar extends Widget {
  final List<BottomNavigationBarItem> items;
  final int currentIndex;
  final void Function(int)? onTap;
  final BottomNavigationBarType? type;
  const BottomNavigationBar({
    required this.items,
    this.currentIndex = 0,
    this.onTap,
    this.type,
  });
}

/// A Material Design tab, matching Flutter's `Tab`.
class Tab extends Widget {
  final String? text;
  final Widget? icon;
  const Tab({this.text, this.icon});
}

/// A Material Design tab bar, matching Flutter's `TabBar`.
class TabBar extends Widget {
  final List<Widget> tabs;
  final int currentIndex;
  final void Function(int)? onTap;
  final TabController? controller;
  const TabBar({required this.tabs, this.currentIndex = 0, this.onTap, this.controller});
}

/// A Material Design app bar, matching Flutter's `AppBar`.
class AppBar extends Widget {
  final Key? key;
  final Widget? leading;
  final bool automaticallyImplyLeading;
  final Widget? title;
  final List<Widget> actions;
  final Widget? flexibleSpace;
  final Widget? bottom;
  final double? elevation;
  final Color? shadowColor;
  final ShapeBorder? shape;
  final int? backgroundColor;
  final Object? iconTheme;
  final Object? actionsIconTheme;
  final bool primary;
  final bool? centerTitle;
  final bool excludeHeaderSemantics;
  final double? titleSpacing;
  final double toolbarOpacity;
  final double bottomOpacity;
  final double? toolbarHeight;
  final double? leadingWidth;
  final TextStyle? toolbarTextStyle;
  final TextStyle? titleTextStyle;
  final Object? systemOverlayStyle;
  const AppBar({
    this.key,
    this.leading,
    this.automaticallyImplyLeading = true,
    this.title,
    this.actions = const [],
    this.flexibleSpace,
    this.bottom,
    this.elevation,
    this.shadowColor,
    this.shape,
    this.backgroundColor,
    this.iconTheme,
    this.actionsIconTheme,
    this.primary = true,
    this.centerTitle,
    this.excludeHeaderSemantics = false,
    this.titleSpacing,
    this.toolbarOpacity = 1.0,
    this.bottomOpacity = 1.0,
    this.toolbarHeight,
    this.leadingWidth,
    this.toolbarTextStyle,
    this.titleTextStyle,
    this.systemOverlayStyle,
  });
}

/// Implements the basic Material Design visual layout structure.
class Scaffold extends Widget {
  final Key? key;
  final Widget? appBar;
  final Widget? body;
  final Widget? floatingActionButton;
  final Widget? bottomNavigationBar;
  final Widget? drawer;
  final Widget? endDrawer;
  final Widget? bottomSheet;
  final Color? backgroundColor;
  final bool? resizeToAvoidBottomInset;
  final bool primary;
  final bool extendBody;
  final bool extendBodyBehindAppBar;
  final Color? drawerScrimColor;
  final double? drawerEdgeDragWidth;
  final bool drawerEnableOpenDragGesture;
  final bool endDrawerEnableOpenDragGesture;
  final List<Widget>? persistentFooterButtons;
  final Object? floatingActionButtonLocation;
  final Object? floatingActionButtonAnimator;
  final Object? drawerDragStartBehavior;
  const Scaffold({
    this.key,
    this.appBar,
    this.body,
    this.floatingActionButton,
    this.bottomNavigationBar,
    this.drawer,
    this.endDrawer,
    this.bottomSheet,
    this.backgroundColor,
    this.resizeToAvoidBottomInset,
    this.primary = true,
    this.extendBody = false,
    this.extendBodyBehindAppBar = false,
    this.drawerScrimColor,
    this.drawerEdgeDragWidth,
    this.drawerEnableOpenDragGesture = true,
    this.endDrawerEnableOpenDragGesture = true,
    this.persistentFooterButtons,
    this.floatingActionButtonLocation,
    this.floatingActionButtonAnimator,
    this.drawerDragStartBehavior,
  });
}

/// Top-level Material Design application widget.
class MaterialApp extends Widget {
  final String title;
  final ThemeData? theme;
  final Widget? home;
  final Object? routerConfig;
  const MaterialApp({this.title = '', this.theme, this.home, this.routerConfig});
  static HeroController createMaterialHeroController() => const HeroController();
  factory MaterialApp.router({
    String title = '',
    ThemeData? theme,
    Object? routerConfig,
    Widget Function(BuildContext, Widget?)? builder,
  }) {
    final _ = builder != null;
    return MaterialApp(title: title, theme: theme, routerConfig: routerConfig);
  }
}

/// Supplies a `HeroController` to descendant `Navigator`s.
class HeroControllerScope extends Widget {
  final HeroController? controller;
  final Widget child;
  const HeroControllerScope({this.controller, required this.child});
  factory HeroControllerScope.none({required Widget child}) =>
      HeroControllerScope(controller: null, child: child);
}

/// Manages back navigation gestures, ported from `widgets/pop_scope.dart`.
class PopScope extends Widget {
  final bool canPop;
  final Widget child;
  const PopScope({this.canPop = true, required this.child});
}

/// Annotates the widget tree with accessibility semantics.
class Semantics extends Widget {
  final bool container;
  final bool explicitChildNodes;
  final bool scopesRoute;
  final bool? link;
  final Widget? child;
  const Semantics({
    this.container = false,
    this.explicitChildNodes = false,
    this.scopesRoute = false,
    this.link,
    this.child,
  });
}

/// Enables or disables tickers for a subtree.
class TickerMode extends Widget {
  final bool enabled;
  final Widget child;
  const TickerMode({required this.enabled, required this.child});
}

/// Lays out a child as if visible while hiding it when `offstage` is true.
class Offstage extends Widget {
  final bool offstage;
  final Widget? child;
  const Offstage({this.offstage = true, this.child});
}

/// Displays a single child from a list of children by `index`.
class IndexedStack extends Widget {
  final int? index;
  final List<Widget> children;
  const IndexedStack({this.index = 0, this.children = const <Widget>[]});
}

/// Construct a `Material` widget from `rendering.dart` without colliding with
/// the `flutter::Material` module name inside `namespace=flutter`.
Widget makeMaterial(
  int? color,
  int? shadowColor,
  int? surfaceTintColor,
  double elevation,
  ShapeBorder? shape,
  Clip clipBehavior,
  Widget? child,
) {
  return Material(
    color: color,
    shadowColor: shadowColor,
    surfaceTintColor: surfaceTintColor,
    elevation: elevation,
    shape: shape,
    clipBehavior: clipBehavior,
    child: child,
  );
}

/// Extracted fields of a `Material` widget for `rendering.dart` (avoids
/// `flutter::Material` module name collision inside `namespace=flutter`).
class MaterialProps {
  final int? color;
  final double elevation;
  final Widget? child;
  const MaterialProps(this.color, this.elevation, this.child);
}

/// Unwrap a `Material` widget variant into `MaterialProps`.
MaterialProps? unwrapMaterial(Widget widget) {
  return switch (widget) {
    Material(
      type: _,
      color: final c,
      shadowColor: _,
      surfaceTintColor: _,
      elevation: final e,
      textStyle: _,
      borderRadius: _,
      shape: _,
      borderOnForeground: _,
      clipBehavior: _,
      animationDuration: _,
      child: final ch,
    ) =>
      Success(value: MaterialProps(color: c, elevation: e, child: ch)),
    _ => null,
  };
}

/// Mixin providing a single Ticker for `State`, ported from
/// `packages/flutter/lib/src/widgets/ticker_provider.dart`.
abstract class SingleTickerProviderStateMixin {
  const SingleTickerProviderStateMixin();
}

/// Coordinates tab selection between a `TabBar` and a `TabBarView`, ported from
/// `packages/flutter/lib/src/material/tab_controller.dart`.
class TabController extends ChangeNotifier {
  final int length;
  final int index;

  const TabController({int initialIndex = 0, required this.length}) : index = initialIndex;
}
