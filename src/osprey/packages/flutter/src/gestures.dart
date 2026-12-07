// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// osprey: namespace=flutter
// osprey: module=Gestures

import 'foundation.dart';
import 'widgets.dart';
import 'rendering.dart';

/// Flutter gesture recognition types, ported from
/// `packages/flutter/lib/gestures.dart`.

/// Configuration of offset passed to `DragStartDetails`, ported from
/// `packages/flutter/lib/src/gestures/recognizer.dart`.
enum DragStartBehavior {
  down,
  start,
}

/// The callback `widget` answers a tap with, or `null` when it takes none
/// ([FLAVOR-DART-FLUTTER-RENDERING]).
VoidCallback? tapCallbackOf(Widget widget) {
  return switch (widget) {
    ElevatedButton(onPressed: final f, child: _) => f,
    TextButton(onPressed: final f, child: _) => f,
    FilledButton(onPressed: final f, child: _) => f,
    OutlinedButton(onPressed: final f, child: _) => f,
    IconButton(icon: _, onPressed: final f, tooltip: _, iconSize: _) => f,
    FloatingActionButton(onPressed: final f, tooltip: _, child: _) => f,
    GestureDetector(onTap: final f, child: _) => f,
    _ => null,
  };
}

/// The tap callback of the top-most widget under `(px, py)` in the laid-out
/// tree, or `null` when the pointer lands on nothing that takes a tap.
VoidCallback? hitTestRenderTree(RenderNode root, double px, double py) {
  return _hitTestNode(root, 0.0, 0.0, px, py);
}

VoidCallback? _hitTestNode(RenderNode node, double originX, double originY, double px, double py) {
  final x = originX + node.offset.dx;
  final y = originY + node.offset.dy;
  final inside = px >= x && px <= x + node.size.width && py >= y && py <= y + node.size.height;
  final VoidCallback? own = inside ? tapCallbackOf(node.widget) : null;
  return foldList(node.children, own, (found, child) {
    final VoidCallback? hit = _hitTestNode(child, x, y, px, py);
    return switch (hit) {
      Success(value: _) => hit,
      Error(message: _) => found,
    };
  });
}
