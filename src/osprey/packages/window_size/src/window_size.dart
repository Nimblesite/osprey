// osprey: namespace=window_size
// osprey: module=WindowSize
// Ported from flutter-desktop-embedding plugins/window_size/lib/window_size.dart.

import 'package:flutter/painting.dart';

class Screen {
  final Rect frame;
  final Rect visibleFrame;
  final double scaleFactor;

  const Screen(this.frame, this.visibleFrame, this.scaleFactor);
}

void setWindowTitle(String title) {
  final _ = title;
}

void setWindowMinSize(Size size) {
  final _ = size;
}

void setWindowMaxSize(Size size) {
  final _ = size;
}

void setWindowFrame(Rect frame) {
  final _ = frame;
}

Screen? getCurrentScreen() => const Screen(
  Rect.fromLTWH(0.0, 0.0, 1280.0, 800.0),
  Rect.fromLTWH(0.0, 0.0, 1280.0, 800.0),
  1.0,
);
