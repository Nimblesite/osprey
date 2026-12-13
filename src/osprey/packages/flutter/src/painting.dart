// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).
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
  static const Offset zero = Offset(0.0, 0.0);
  final double dx;
  final double dy;
  const Offset(this.dx, this.dy);
}

/// Construct an `Offset`.
Offset offset(double dx, double dy) => Offset(dx: dx, dy: dy);

/// Origin offset `(0.0, 0.0)`.
Offset offsetZero() => Offset(dx: 0.0, dy: 0.0);

/// A start and end value representing a range of values, ported from
/// `packages/flutter/lib/src/material/slider_theme.dart`.
class RangeValues {
  final double start;
  final double end;
  const RangeValues(this.start, this.end);
}

/// A 2D floating-point size `(width, height)`.
class Size {
  static const Size zero = Size(0.0, 0.0);
  final double width;
  final double height;
  const Size(this.width, this.height);
  factory Size.square(double dimension) => Size(width: dimension, height: dimension);
}

/// Construct a `Size`.
Size size(double width, double height) => Size(width: width, height: height);

/// Zero size `(0.0, 0.0)`.
Size sizeZero() => Size(width: 0.0, height: 0.0);

/// Immutable edge insets on four sides, matching Flutter's `EdgeInsets`.
class EdgeInsets {
  final double left;
  final double top;
  final double right;
  final double bottom;
  static const EdgeInsets zero = EdgeInsets(0.0, 0.0, 0.0, 0.0);
  const EdgeInsets(this.left, this.top, this.right, this.bottom);
  factory EdgeInsets.fromLTRB(double left, double top, double right, double bottom) =>
      EdgeInsets(left: left, top: top, right: right, bottom: bottom);
  factory EdgeInsets.all(double value) =>
      EdgeInsets(left: value, top: value, right: value, bottom: value);
  factory EdgeInsets.only({
    double left = 0.0,
    double top = 0.0,
    double right = 0.0,
    double bottom = 0.0,
  }) => EdgeInsets(left: left, top: top, right: right, bottom: bottom);
  factory EdgeInsets.symmetric({double vertical = 0.0, double horizontal = 0.0}) =>
      EdgeInsets(left: horizontal, top: vertical, right: horizontal, bottom: vertical);

  /// Ported from `packages/flutter/lib/src/painting/edge_insets.dart` (`EdgeInsets.inflateRect`).
  Rect inflateRect(Rect rect) => Rect.fromLTRB(
    rect.left - left,
    rect.top - top,
    rect.right + right,
    rect.bottom + bottom,
  );

  /// Ported from `packages/flutter/lib/src/painting/edge_insets.dart` (`EdgeInsets.deflateRect`).
  Rect deflateRect(Rect rect) => Rect.fromLTRB(
    rect.left + left,
    rect.top + top,
    rect.right - right,
    rect.bottom - bottom,
  );
}

/// Uniform insets on all four sides.
EdgeInsets edgeInsetsAll(double value) => EdgeInsets.all(value);

/// Symmetric horizontal and vertical insets.
EdgeInsets edgeInsetsSymmetric(double horizontal, double vertical) =>
    EdgeInsets.symmetric(horizontal: horizontal, vertical: vertical);

/// Zero insets on all sides.
EdgeInsets edgeInsetsZero() => EdgeInsets.all(0.0);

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
  normal,
  bold,
}

/// Text styling attributes.
class TextStyle {
  final double fontSize;
  final int color;
  final int weight;
  final FontWeight? fontWeight;
  const TextStyle({
    this.fontSize = 14.0,
    this.color = 0xFF000000,
    this.weight = 400,
    this.fontWeight,
  });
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

/// Different ways to clip a widget's content, matching `dart:ui`'s `Clip`.
enum Clip {
  none,
  hardEdge,
  antiAlias,
  antiAliasWithSaveLayer,
}

/// Direction in which text flows, matching `dart:ui`'s `TextDirection`.
enum TextDirection {
  rtl,
  ltr,
}

/// How much space should be occupied in the main axis, matching Flutter's `MainAxisSize`.
enum MainAxisSize {
  min,
  max,
}

/// A radius for either circular or elliptical shapes, matching `dart:ui`'s `Radius`.
class Radius {
  final double x;
  final double y;
  const Radius(this.x, this.y);
  factory Radius.circular(double radius) => Radius(x: radius, y: radius);
  factory Radius.elliptical(double x, double y) => Radius(x: x, y: y);
}

/// An immutable set of radii for each corner of a rectangle, matching `BorderRadius`.
class BorderRadius {
  final Radius topLeft;
  final Radius topRight;
  final Radius bottomLeft;
  final Radius bottomRight;
  const BorderRadius(this.topLeft, this.topRight, this.bottomLeft, this.bottomRight);
  factory BorderRadius.all(Radius radius) => BorderRadius(
    topLeft: radius,
    topRight: radius,
    bottomLeft: radius,
    bottomRight: radius,
  );
  factory BorderRadius.circular(double radius) => BorderRadius.all(Radius.circular(radius));
}

/// A side of a border of a box, matching Flutter's `BorderSide`.
class BorderSide {
  final int color;
  final double width;
  static const BorderSide none = BorderSide(color: 0xFF000000, width: 0.0);
  const BorderSide({this.color = 0xFF000000, this.width = 1.0});
}

/// A border of a box, comprised of four sides, matching Flutter's `Border`.
class Border {
  final BorderSide top;
  final BorderSide right;
  final BorderSide bottom;
  final BorderSide left;
  const Border({
    this.top = const BorderSide(width: 0.0),
    this.right = const BorderSide(width: 0.0),
    this.bottom = const BorderSide(width: 0.0),
    this.left = const BorderSide(width: 0.0),
  });
  factory Border.all({int color = 0xFF000000, double width = 1.0}) => Border(
    top: BorderSide(color: color, width: width),
    right: BorderSide(color: color, width: width),
    bottom: BorderSide(color: color, width: width),
    left: BorderSide(color: color, width: width),
  );
}

/// Base class for shape outlines, matching Flutter's `ShapeBorder`.
sealed class ShapeBorder {}

/// A rectangular border with rounded corners, matching `RoundedRectangleBorder`.
class RoundedRectangleBorder extends ShapeBorder {
  final BorderSide side;
  final BorderRadius borderRadius;
  const RoundedRectangleBorder({
    this.side = const BorderSide(width: 0.0),
    this.borderRadius = const BorderRadius(
      Radius(0.0, 0.0),
      Radius(0.0, 0.0),
      Radius(0.0, 0.0),
      Radius(0.0, 0.0),
    ),
  });
}

/// A border that fits a stadium-shaped border, matching `StadiumBorder`.
class StadiumBorder extends ShapeBorder {
  final BorderSide side;
  const StadiumBorder({this.side = const BorderSide(width: 0.0)});
}

/// An immutable description of how to paint a box, matching `BoxDecoration`.
class BoxDecoration {
  final int? color;
  final Border? border;
  final BorderRadius? borderRadius;
  const BoxDecoration({this.color, this.border, this.borderRadius});
}

/// A point within a rectangle, matching Flutter's `Alignment`.
class Alignment {
  final double x;
  final double y;
  static const Alignment topLeft = Alignment(-1.0, -1.0);
  static const Alignment topCenter = Alignment(0.0, -1.0);
  static const Alignment topRight = Alignment(1.0, -1.0);
  static const Alignment centerLeft = Alignment(-1.0, 0.0);
  static const Alignment center = Alignment(0.0, 0.0);
  static const Alignment centerRight = Alignment(1.0, 0.0);
  static const Alignment bottomLeft = Alignment(-1.0, 1.0);
  static const Alignment bottomCenter = Alignment(0.0, 1.0);
  static const Alignment bottomRight = Alignment(1.0, 1.0);
  const Alignment(this.x, this.y);
}

/// Immutable 2D floating-point rectangle, matching `dart:ui`'s `Rect`.
class Rect {
  final double left;
  final double top;
  final double right;
  final double bottom;
  const Rect(this.left, this.top, this.right, this.bottom);
  bool get isFinite => true;
  bool get isEmpty => width <= 0.0 || height <= 0.0;
  double get width => right - left;
  double get height => bottom - top;
  factory Rect.fromLTWH(double left, double top, double width, double height) =>
      Rect(left: left, top: top, right: left + width, bottom: top + height);
  factory Rect.fromLTRB(double left, double top, double right, double bottom) =>
      Rect(left: left, top: top, right: right, bottom: bottom);
  factory Rect.fromCenter({
    required Offset center,
    required double width,
    required double height,
  }) => Rect(
    left: center.dx - width / 2.0,
    top: center.dy - height / 2.0,
    right: center.dx + width / 2.0,
    bottom: center.dy + height / 2.0,
  );
  Offset get center => Offset(dx: (left + right) / 2.0, dy: (top + bottom) / 2.0);
}

/// Platform window/view surface, ported from `dart:ui`.
class FlutterView {
  final int viewId;
  const FlutterView({this.viewId = 0});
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
  const BoxConstraints({
    this.minWidth = 0.0,
    this.maxWidth = 1000000.0,
    this.minHeight = 0.0,
    this.maxHeight = 1000000.0,
  });
  factory BoxConstraints.tight(Size size) => BoxConstraints(
    minWidth: size.width,
    maxWidth: size.width,
    minHeight: size.height,
    maxHeight: size.height,
  );
  factory BoxConstraints.loose(Size size) => BoxConstraints(
    minWidth: 0.0,
    maxWidth: size.width,
    minHeight: 0.0,
    maxHeight: size.height,
  );
  factory BoxConstraints.tightFor({double? width, double? height}) => BoxConstraints(
    minWidth: width ?? 0.0,
    maxWidth: width ?? 1000000.0,
    minHeight: height ?? 0.0,
    maxHeight: height ?? 1000000.0,
  );
  factory BoxConstraints.expand({double? width, double? height}) => BoxConstraints(
    minWidth: width ?? 1000000.0,
    maxWidth: width ?? 1000000.0,
    minHeight: height ?? 1000000.0,
    maxHeight: height ?? 1000000.0,
  );
}

/// Tight constraints forcing exact `(width, height)`.
BoxConstraints boxConstraintsTight(double width, double height) =>
    BoxConstraints(minWidth: width, maxWidth: width, minHeight: height, maxHeight: height);

/// How a flexible child is inscribed into the available space, ported from
/// `packages/flutter/lib/src/rendering/flex.dart`.
enum FlexFit {
  tight,
  loose,
}

/// How to size the non-positioned children of a `Stack`, ported from
/// `packages/flutter/lib/src/rendering/stack.dart`.
enum StackFit {
  loose,
  expand,
  passthrough,
}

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

/// Platform channel buffer queue stub, ported from `dart:ui`.
class ChannelBuffers {
  const ChannelBuffers();
  void push(String name, Object? data, void Function(Object?)? callback) {
    final _ = name;
    final _ = data != null;
    final _ = callback != null;
  }
}

/// Global channel buffer singleton, ported from `dart:ui`.
final ChannelBuffers channelBuffers = const ChannelBuffers();
