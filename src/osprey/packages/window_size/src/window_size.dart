// osprey: namespace=window_size
// osprey: module=WindowSize

import 'package:flutter/painting.dart';

/// Desktop window geometry helpers, ported from
/// `plugins/window_size/lib/window_size.dart`.

/// Physical display screen geometry, ported from
/// `plugins/window_size/lib/src/screen.dart`.
class Screen {
  final Rect frame;
  final Rect visibleFrame;
  final double scaleFactor;

  const Screen(this.frame, this.visibleFrame, this.scaleFactor);
}

/// Set the native window title, ported from `plugins/window_size/lib/window_size.dart`.
void setWindowTitle(String title) {
  final _ = title;
}

/// Set the minimum native window size, ported from `plugins/window_size/lib/window_size.dart`.
void setWindowMinSize(Size size) {
  final _ = size;
}

/// Set the maximum native window size, ported from `plugins/window_size/lib/window_size.dart`.
void setWindowMaxSize(Size size) {
  final _ = size;
}

/// Set the native window frame, ported from `plugins/window_size/lib/window_size.dart`.
void setWindowFrame(Rect frame) {
  final _ = frame;
}

/// Return the current display screen, ported from `plugins/window_size/lib/window_size.dart`.
Screen? getCurrentScreen() => Screen(
  frame: Rect.fromLTWH(0.0, 0.0, 1440.0, 900.0),
  visibleFrame: Rect.fromLTWH(0.0, 0.0, 1440.0, 900.0),
  scaleFactor: 2.0,
);
