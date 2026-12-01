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

/// Material 3 Card with surface color and outer margin (default 4.0).
class Card<A> extends Widget<A> {
  final int color;
  final EdgeInsets margin;
  final Widget<A> child;
  const Card(this.color, this.margin, this.child);
}

/// Material horizontal Divider (default height 16.0, thickness 1.0).
class Divider<A> extends Widget<A> {
  final double height;
  final double thickness;
  final double indent;
  final double endIndent;
  final int color;
  const Divider(this.height, this.thickness, this.indent, this.endIndent, this.color);
}

/// Material TextButton with enabled/disabled state.
class TextButton<A> extends Widget<A> {
  final String label;
  final bool enabled;
  final A onPressed;
  const TextButton(this.label, this.enabled, this.onPressed);
}

/// Material OutlinedButton with enabled/disabled state.
class OutlinedButton<A> extends Widget<A> {
  final String label;
  final bool enabled;
  final A onPressed;
  const OutlinedButton(this.label, this.enabled, this.onPressed);
}

/// Material IconButton with 48x48 minimum touch target and tooltip.
class IconButton<A> extends Widget<A> {
  final String iconName;
  final String tooltip;
  final double iconSize;
  final bool enabled;
  final A onPressed;
  const IconButton(this.iconName, this.tooltip, this.iconSize, this.enabled, this.onPressed);
}

/// Material Checkbox (48x48 touch target, 18x18 visual box).
class Checkbox<A> extends Widget<A> {
  final bool value;
  final bool enabled;
  final int activeColor;
  final A onChanged;
  const Checkbox(this.value, this.enabled, this.activeColor, this.onChanged);
}

/// Material 3 Switch (52x32 track with sliding circular thumb).
class Switch<A> extends Widget<A> {
  final bool value;
  final bool enabled;
  final int activeColor;
  final A onChanged;
  const Switch(this.value, this.enabled, this.activeColor, this.onChanged);
}

/// Material Chip (32.0 height pill with label and optional delete action).
class Chip<A> extends Widget<A> {
  final String label;
  final int backgroundColor;
  final bool deletable;
  final A onDeleted;
  const Chip(this.label, this.backgroundColor, this.deletable, this.onDeleted);
}

/// Material ListTile (56.0 single-line, 72.0 with subtitle, 48.0 dense).
class ListTile<A> extends Widget<A> {
  final String title;
  final String subtitle;
  final String leadingIcon;
  final bool selected;
  final bool enabled;
  final bool dense;
  final A onTap;
  const ListTile(
    this.title,
    this.subtitle,
    this.leadingIcon,
    this.selected,
    this.enabled,
    this.dense,
    this.onTap,
  );
}

/// Material LinearProgressIndicator (clamped 0.0..1.0 value, default minHeight 4.0).
class LinearProgressIndicator<A> extends Widget<A> {
  final double value;
  final double minHeight;
  final int color;
  final int backgroundColor;
  const LinearProgressIndicator(this.value, this.minHeight, this.color, this.backgroundColor);
}

/// Material SnackBar banner with message and optional action button.
class SnackBar<A> extends Widget<A> {
  final String content;
  final String actionLabel;
  final int backgroundColor;
  final bool hasAction;
  final A onAction;
  const SnackBar(this.content, this.actionLabel, this.backgroundColor, this.hasAction, this.onAction);
}

/// Material AlertDialog with title, body content, and action buttons.
class AlertDialog<A> extends Widget<A> {
  final String title;
  final String content;
  final List<Widget<A>> actions;
  const AlertDialog(this.title, this.content, this.actions);
}

/// Material 3 BottomNavigationBar (80.0 height, evenly distributed tab items).
class BottomNavigationBar<A> extends Widget<A> {
  final List<String> labels;
  final int currentIndex;
  final List<A> actions;
  const BottomNavigationBar(this.labels, this.currentIndex, this.actions);
}
