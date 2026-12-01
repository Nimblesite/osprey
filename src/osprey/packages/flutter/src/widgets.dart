// osprey: namespace=flutter
// osprey: module=Widgets

import 'painting.dart';

/// Core Flutter widget tree, theme context, and semantic icons ([FLAVOR-DART-FLUTTER-WIDGETS]).

/// Material color palette for a theme.
class ColorScheme {
  final int primary;
  final int onPrimary;
  final int surface;
  final int onSurface;
  final bool isDark;
  const ColorScheme(this.primary, this.onPrimary, this.surface, this.onSurface, this.isDark);
}

/// Light Material color scheme.
ColorScheme lightColorScheme() => ColorScheme(
  primary: Colors.deepPurple,
  onPrimary: Colors.white,
  surface: Colors.lightSurface,
  onSurface: Colors.black,
  isDark: false,
);

/// Dark Material color scheme.
ColorScheme darkColorScheme() => ColorScheme(
  primary: Colors.blue,
  onPrimary: Colors.white,
  surface: Colors.darkSurface,
  onSurface: Colors.white,
  isDark: true,
);

/// Visual theme propagated through `BuildContext`.
class ThemeData {
  final ColorScheme colorScheme;
  final double defaultFontSize;
  const ThemeData(this.colorScheme, this.defaultFontSize);
}

/// Default light `ThemeData`.
ThemeData themeLight() => ThemeData(colorScheme: lightColorScheme(), defaultFontSize: 14.0);

/// Default dark `ThemeData`.
ThemeData themeDark() => ThemeData(colorScheme: darkColorScheme(), defaultFontSize: 14.0);

/// Inherited build context passed to widget builders.
class BuildContext {
  final ThemeData theme;
  final Size viewportSize;
  const BuildContext(this.theme, this.viewportSize);
}

/// Construct a `BuildContext` for a viewport and theme.
BuildContext buildContext(ThemeData theme, Size viewportSize) =>
    BuildContext(theme: theme, viewportSize: viewportSize);

/// Semantic icon descriptor matching Flutter's `IconData`.
class IconData {
  final String name;
  final int codePoint;
  const IconData(this.name, this.codePoint);
}

/// Built-in Material icon names.
class Icons {
  static const String add = 'add';
  static const String remove = 'remove';
  static const String refresh = 'refresh';
  static const String home = 'home';
  static const String settings = 'settings';
  static const String check = 'check';
  static const String close = 'close';
}

/// Immutable Flutter widget tree parameterized by typed action `A`
/// (following `@osprey/native`'s `Node<A>` typed control-binding architecture).
sealed class Widget<A> {}

/// Text leaf widget.
class Text<A> extends Widget<A> {
  final String data;
  final TextStyle style;
  const Text(this.data, this.style);
}

/// Semantic icon leaf widget.
class Icon<A> extends Widget<A> {
  final String iconName;
  final double iconSize;
  const Icon(this.iconName, this.iconSize);
}

/// Centers its child within the available constraints.
class Center<A> extends Widget<A> {
  final Widget<A> child;
  const Center(this.child);
}

/// Insets its child by `padding`.
class Padding<A> extends Widget<A> {
  final EdgeInsets padding;
  final Widget<A> child;
  const Padding(this.padding, this.child);
}

/// Box with explicit width and height (zero means unconstrained).
class SizedBox<A> extends Widget<A> {
  final double width;
  final double height;
  final Widget<A> child;
  const SizedBox(this.width, this.height, this.child);
}

/// Styled container with padding and background color.
class Container<A> extends Widget<A> {
  final int backgroundColor;
  final EdgeInsets padding;
  final Widget<A> child;
  const Container(this.backgroundColor, this.padding, this.child);
}

/// Vertical flex layout.
class Column<A> extends Widget<A> {
  final MainAxisAlignment mainAxisAlignment;
  final CrossAxisAlignment crossAxisAlignment;
  final List<Widget<A>> children;
  const Column(this.mainAxisAlignment, this.crossAxisAlignment, this.children);
}

/// Horizontal flex layout.
class Row<A> extends Widget<A> {
  final MainAxisAlignment mainAxisAlignment;
  final CrossAxisAlignment crossAxisAlignment;
  final List<Widget<A>> children;
  const Row(this.mainAxisAlignment, this.crossAxisAlignment, this.children);
}

/// Material elevated button bound to typed action `A`.
class ElevatedButton<A> extends Widget<A> {
  final String label;
  final A onPressed;
  const ElevatedButton(this.label, this.onPressed);
}

/// Material floating action button bound to typed action `A`.
class FloatingActionButton<A> extends Widget<A> {
  final String tooltip;
  final Widget<A> child;
  final A onPressed;
  const FloatingActionButton(this.tooltip, this.child, this.onPressed);
}

/// Material top app bar.
class AppBar<A> extends Widget<A> {
  final Widget<A> title;
  final int backgroundColor;
  const AppBar(this.title, this.backgroundColor);
}

/// Material page scaffold with app bar, body, and floating action button.
class Scaffold<A> extends Widget<A> {
  final Widget<A> appBar;
  final Widget<A> body;
  final Widget<A> floatingActionButton;
  const Scaffold(this.appBar, this.body, this.floatingActionButton);
}

/// Top-level Material application widget.
class MaterialApp<A> extends Widget<A> {
  final String title;
  final ThemeData theme;
  final Widget<A> home;
  const MaterialApp(this.title, this.theme, this.home);
}
