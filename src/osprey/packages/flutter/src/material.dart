// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// osprey: namespace=flutter
// osprey: module=Material

import 'foundation.dart';
import 'gestures.dart';
import 'painting.dart';
import 'widgets.dart';
import 'rendering.dart';

/// Barrel exports matching `packages/flutter/lib/material.dart`.
export 'foundation.dart';
export 'gestures.dart';
export 'painting.dart';
export 'widgets.dart';
export 'rendering.dart';

/// Material application lifecycle and mounted session ([FLAVOR-DART-FLUTTER-MATERIAL]).

/// Live mounted Flutter application frame.
class MountedApp {
  final Widget app;
  final Size viewportSize;
  final RenderNode root;
  final int frameCount;
  const MountedApp({
    required this.app,
    required this.viewportSize,
    required this.root,
    this.frameCount = 1,
  });
}

/// The binding `runApp` attaches the root widget to, as Flutter's
/// `WidgetsBinding.attachRootWidget` does. The host that owns the surface
/// reads it back with `rootWidget()` and lays it out at the surface's size.
class RootBinding extends ChangeNotifier {
  Widget attachedRoot = const SizedBox();

  Widget rootWidget() => attachedRoot;

  void attachRootWidget(Widget app) {
    attachedRoot = app;
  }
}

/// Inflate `app` and attach it to the screen (verbatim Flutter `runApp(Widget app)`).
void runApp(Widget app) {
  attachRootWidget(app);
}

/// Mount `app` into a viewport of `viewportSize`.
MountedApp runAppWithSize(Widget app, Size viewportSize) {
  final ctx = Element(ThemeData.light(), viewportSize);
  final constraints = BoxConstraints.tight(viewportSize);
  final root = layoutWidget(app, ctx, constraints);
  return MountedApp(app: app, viewportSize: viewportSize, root: root, frameCount: 1);
}

/// Rebuild a mounted `MountedApp` frame.
MountedApp rebuildApp(MountedApp mounted) {
  final ctx = Element(ThemeData.light(), mounted.viewportSize);
  final constraints = BoxConstraints.tight(mounted.viewportSize);
  final root = layoutWidget(mounted.app, ctx, constraints);
  return MountedApp(
    app: mounted.app,
    viewportSize: mounted.viewportSize,
    root: root,
    frameCount: satAdd(mounted.frameCount, 1),
  );
}
