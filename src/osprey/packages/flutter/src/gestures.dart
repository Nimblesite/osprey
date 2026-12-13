// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).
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

/// Whether `widget` takes a tap; with `fire`, also call its tap callback. The
/// callback is called here, where the widget is matched, so its effects stay
/// tracked ([FLAVOR-DART-FLUTTER-RENDERING]).
bool tapWidget(Widget widget, bool fire) {
  return switch (widget) {
    ElevatedButton(onPressed: final f, child: _) => _tap(f, fire),
    TextButton(onPressed: final f, child: _) => _tap(f, fire),
    CupertinoButton(child: _, onPressed: final f) => _tap(f, fire),
    FilledButton(onPressed: final f, child: _) => _tap(f, fire),
    OutlinedButton(onPressed: final f, child: _) => _tap(f, fire),
    IconButton(icon: _, onPressed: final f, tooltip: _, iconSize: _) => _tap(f, fire),
    FloatingActionButton(onPressed: final f, tooltip: _, child: _) => _tap(f, fire),
    GestureDetector(onTap: final f, child: _) => _tap(f, fire),
    _ => false,
  };
}

bool _tap(VoidCallback? callback, bool fire) {
  return switch (callback) {
    Success(value: final onTap) => fire ? _fired(onTap) : true,
    Failure(error: _) => false,
  };
}

bool _fired(VoidCallback onTap) {
  onTap();
  return true;
}

/// A walk of the laid-out tree in paint order: `next` numbers the node about
/// to be visited, `hit` is the top-most node so far that takes the tap.
class _HitScan {
  final int next;
  final int hit;
  const _HitScan(this.next, this.hit);
}

const int _noHit = -1;

/// Tap the top-most widget under `(px, py)` in the laid-out tree. `false`
/// when the pointer lands on nothing that takes a tap.
bool tapRenderTree(RenderNode root, double px, double py) {
  final target = _scanNode(root, 0.0, 0.0, px, py, const _HitScan(0, _noHit)).hit;
  final _ = _fireNode(root, target, 0);
  return target != _noHit;
}

_HitScan _scanNode(RenderNode node, double originX, double originY, double px, double py, _HitScan scan) {
  final x = originX + node.offset.dx;
  final y = originY + node.offset.dy;
  final inside = px >= x && px <= x + node.size.width && py >= y && py <= y + node.size.height;
  final hit = inside && tapWidget(node.widget, false) ? scan.next : scan.hit;
  return foldList(node.children, _HitScan(satAdd(scan.next, 1), hit), (acc, child) => _scanNode(child, x, y, px, py, acc));
}

/// Visit the tree in the order `_scanNode` numbered it and tap node `target`.
/// Answers the number of the node after this subtree.
int _fireNode(RenderNode node, int target, int index) {
  final _ = index == target ? tapWidget(node.widget, true) : false;
  return foldList(node.children, satAdd(index, 1), (next, child) => _fireNode(child, target, next));
}
