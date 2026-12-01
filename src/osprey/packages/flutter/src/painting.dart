// osprey: namespace=flutter
// osprey: module=Painting

/// Flutter painting and geometry primitives: colors, offsets, sizes, insets,
/// typography and box constraints ([FLAVOR-DART-FLUTTER-PAINTING]).

/// Packed ARGB color value (`0xAARRGGBB`), matching Flutter's `Color`.
class Color {
  final int value;
  const Color(this.value);
}

/// Construct a color from packed ARGB integer.
Color colorValue(int argb) => Color(value: argb);

/// Standard Material color palette constants.
class Colors {
  static const int transparent = 0x00000000;
  static const int black = 0xFF000000;
  static const int white = 0xFFFFFFFF;
  static const int blue = 0xFF2196F3;
  static const int deepPurple = 0xFF673AB7;
  static const int red = 0xFFF44336;
  static const int green = 0xFF4CAF50;
  static const int grey = 0xFF9E9E9E;
  static const int lightSurface = 0xFFFFFBFE;
  static const int darkSurface = 0xFF1C1B1F;
}

/// A 2D floating-point offset `(dx, dy)`.
class Offset {
  final double dx;
  final double dy;
  const Offset(this.dx, this.dy);
}

/// Construct an `Offset`.
Offset offset(double dx, double dy) => Offset(dx: dx, dy: dy);

/// Origin offset `(0.0, 0.0)`.
Offset offsetZero() => Offset(dx: 0.0, dy: 0.0);

/// A 2D floating-point size `(width, height)`.
class Size {
  final double width;
  final double height;
  const Size(this.width, this.height);
}

/// Construct a `Size`.
Size size(double width, double height) => Size(width: width, height: height);

/// Zero size `(0.0, 0.0)`.
Size sizeZero() => Size(width: 0.0, height: 0.0);

/// Immutable edge insets on four sides.
class EdgeInsets {
  final double left;
  final double top;
  final double right;
  final double bottom;
  const EdgeInsets(this.left, this.top, this.right, this.bottom);
}

/// Uniform insets on all four sides.
EdgeInsets edgeInsetsAll(double value) =>
    EdgeInsets(left: value, top: value, right: value, bottom: value);

/// Symmetric horizontal and vertical insets.
EdgeInsets edgeInsetsSymmetric(double horizontal, double vertical) =>
    EdgeInsets(left: horizontal, top: vertical, right: horizontal, bottom: vertical);

/// Zero insets on all sides.
EdgeInsets edgeInsetsZero() => EdgeInsets(left: 0.0, top: 0.0, right: 0.0, bottom: 0.0);

/// Horizontal sum of insets (`left + right`).
double edgeInsetsHorizontal(EdgeInsets e) => e.left + e.right;

/// Vertical sum of insets (`top + bottom`).
double edgeInsetsVertical(EdgeInsets e) => e.top + e.bottom;

/// Font weight scale matching Flutter's `FontWeight`.
enum FontWeight {
  w400,
  w500,
  w600,
  w700,
}

/// Text styling attributes.
class TextStyle {
  final double fontSize;
  final int color;
  final int weight;
  const TextStyle(this.fontSize, this.color, this.weight);
}

/// Default body text style (14.0, black, w400).
TextStyle defaultTextStyle() => TextStyle(fontSize: 14.0, color: Colors.black, weight: 400);

/// Custom text style constructor.
TextStyle textStyle(double fontSize, int color, int weight) =>
    TextStyle(fontSize: fontSize, color: color, weight: weight);

/// Main-axis flex distribution, matching Flutter's `MainAxisAlignment`.
enum MainAxisAlignment {
  start,
  center,
  end,
  spaceBetween,
}

/// Cross-axis flex distribution, matching Flutter's `CrossAxisAlignment`.
enum CrossAxisAlignment {
  start,
  center,
  end,
  stretch,
}

/// Primary axis of a flex container.
enum Axis {
  horizontal,
  vertical,
}

/// MainAxisAlignment constructors for cross-module Dart callers.
MainAxisAlignment mainAxisStart() => MainAxisAlignment.start;
MainAxisAlignment mainAxisCenter() => MainAxisAlignment.center;
MainAxisAlignment mainAxisEnd() => MainAxisAlignment.end;
MainAxisAlignment mainAxisSpaceBetween() => MainAxisAlignment.spaceBetween;

/// CrossAxisAlignment constructors for cross-module Dart callers.
CrossAxisAlignment crossAxisStart() => CrossAxisAlignment.start;
CrossAxisAlignment crossAxisCenter() => CrossAxisAlignment.center;
CrossAxisAlignment crossAxisEnd() => CrossAxisAlignment.end;
CrossAxisAlignment crossAxisStretch() => CrossAxisAlignment.stretch;

/// Label for `MainAxisAlignment`.
String mainAxisName(MainAxisAlignment alignment) {
  return switch (alignment) {
    MainAxisAlignment.start => 'start',
    MainAxisAlignment.center => 'center',
    MainAxisAlignment.end => 'end',
    MainAxisAlignment.spaceBetween => 'spaceBetween',
  };
}

/// Immutable box layout constraints, matching Flutter's `BoxConstraints`.
class BoxConstraints {
  final double minWidth;
  final double maxWidth;
  final double minHeight;
  final double maxHeight;
  const BoxConstraints(this.minWidth, this.maxWidth, this.minHeight, this.maxHeight);
}

/// Tight constraints forcing exact `(width, height)`.
BoxConstraints boxConstraintsTight(double width, double height) =>
    BoxConstraints(minWidth: width, maxWidth: width, minHeight: height, maxHeight: height);

/// Loose constraints from `0` up to `(maxWidth, maxHeight)`.
BoxConstraints boxConstraintsLoose(double maxWidth, double maxHeight) =>
    BoxConstraints(minWidth: 0.0, maxWidth: maxWidth, minHeight: 0.0, maxHeight: maxHeight);

double _clampDouble(double value, double low, double high) {
  if (value < low) {
    return low;
  }
  if (value > high) {
    return high;
  }
  return value;
}

/// Clamp `candidate` to satisfy `constraints`.
Size constrainSize(BoxConstraints constraints, Size candidate) {
  final w = _clampDouble(candidate.width, constraints.minWidth, constraints.maxWidth);
  final h = _clampDouble(candidate.height, constraints.minHeight, constraints.maxHeight);
  return Size(width: w, height: h);
}

/// Shrink constraints by `insets` without dropping below zero.
BoxConstraints deflateConstraints(BoxConstraints constraints, EdgeInsets insets) {
  final dh = edgeInsetsHorizontal(insets);
  final dv = edgeInsetsVertical(insets);
  final maxW = constraints.maxWidth - dh;
  final maxH = constraints.maxHeight - dv;
  final minW = constraints.minWidth - dh;
  final minH = constraints.minHeight - dv;
  final clampedMaxW = maxW < 0.0 ? 0.0 : maxW;
  final clampedMaxH = maxH < 0.0 ? 0.0 : maxH;
  final clampedMinW = _clampDouble(minW, 0.0, clampedMaxW);
  final clampedMinH = _clampDouble(minH, 0.0, clampedMaxH);
  return BoxConstraints(
    minWidth: clampedMinW,
    maxWidth: clampedMaxW,
    minHeight: clampedMinH,
    maxHeight: clampedMaxH,
  );
}
