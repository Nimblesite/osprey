// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).
// osprey: namespace=flutter_test
// osprey: module=TestHarness

import 'package:flutter/material.dart';
import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';

/// Per-matcher recorded paint stroke expectation.
class _PaintStrokeEntry {
  final int id;
  final double strokeWidth;
  const _PaintStrokeEntry(this.id, this.strokeWidth);
}

/// Look up the latest recorded stroke width for [id], or -1.0 if none.
double _findPaintStroke(List<_PaintStrokeEntry> entries, int id) {
  for (final e in entries) {
    if (e.id == id) {
      return e.strokeWidth;
    }
  }
  return -1.0;
}

/// Stateful algebraic-effect harness for verbatim Flutter `testWidgets`
/// ([FLAVOR-DART-FLUTTER-TEST]).
class _HarnessState extends ChangeNotifier {
  // Written out, not laid out: a field initializer runs before this state's
  // own handler exists, and layout calls widget callbacks that may reach it.
  MountedApp current = const MountedApp(
    app: SizedBox(width: 0.0, height: 0.0),
    viewportSize: Size(800.0, 600.0),
    root: RenderNode(
      widget: SizedBox(width: 0.0, height: 0.0),
      kind: 'SizedBox',
      size: Size(800.0, 600.0),
    ),
  );
  Size viewport = Size(width: 800.0, height: 600.0);
  double devicePixelRatio = 1.0;
  int nextPaintId = 1;
  List<_PaintStrokeEntry> paintStrokes = [];
  bool failed = false;
  String firstMsg = '';

  MountedApp harnessGetMounted() => current;

  void harnessSetMounted(MountedApp next) {
    current = next;
  }

  Size harnessGetViewport() => viewport;

  void harnessSetViewport(Size next) {
    viewport = next;
  }

  double harnessGetDevicePixelRatio() => devicePixelRatio;

  void harnessSetDevicePixelRatio(double next) {
    devicePixelRatio = next;
  }

  int harnessAllocPaintMatcher() {
    final id = nextPaintId;
    nextPaintId = nextPaintId + 1;
    return id;
  }

  void harnessRecordPaintStroke(int id, double strokeWidth) {
    paintStrokes = listPrepend(
      paintStrokes,
      _PaintStrokeEntry(id: id, strokeWidth: strokeWidth),
    );
  }

  double harnessLookupPaintStroke(int id) => _findPaintStroke(paintStrokes, id);

  void harnessFail(String msg) {
    if (!failed) {
      failed = true;
      firstMsg = msg;
    }
  }

  bool harnessDidFail() => failed;

  String harnessFailureMsg() => firstMsg;
}

/// Assert structural equality of two values; records failure on mismatch.
void expectEquals<T>(T actual, T expected) {
  if (!structuralEquals(actual, expected)) {
    harnessFail('expectEquals failed');
  }
}

/// Run `callback` inside a fresh `_HarnessState` effect handler and report PASS/FAIL.
void runTestCase(String description, void Function() callback) {
  final _ = _HarnessState_run(() {
    callback();
    if (harnessDidFail()) {
      print('FAIL: $description -> ${harnessFailureMsg()}');
    } else {
      print('PASS: $description');
    }
  });
}
