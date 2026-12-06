// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// osprey: namespace=flutter
// osprey: module=Material

import 'foundation.dart';
import 'painting.dart';
import 'widgets.dart';
import 'rendering.dart';

export 'foundation.dart';
export 'painting.dart';
export 'rendering.dart';
export 'widgets.dart';

/// Barrel exports matching `packages/flutter/lib/material.dart`.
export 'foundation.dart';
export 'painting.dart';
export 'widgets.dart';
export 'rendering.dart';

export 'foundation.dart';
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

/// Mount `app` into the default 800x600 viewport (verbatim Flutter `runApp(Widget app)`).
MountedApp runApp(Widget app) => runAppWithSize(app, Size(width: 800.0, height: 600.0));

/// Mount `app` into a viewport of `viewportSize`.
MountedApp runAppWithSize(Widget app, Size viewportSize) {
  final ctx = BuildContext(theme: ThemeData.light(), viewportSize: viewportSize);
  final constraints = BoxConstraints.tight(viewportSize);
  final root = layoutWidget(app, ctx, constraints);
  return MountedApp(app: app, viewportSize: viewportSize, root: root, frameCount: 1);
}

/// Rebuild a mounted `MountedApp` frame.
MountedApp rebuildApp(MountedApp mounted) {
  final ctx = BuildContext(theme: ThemeData.light(), viewportSize: mounted.viewportSize);
  final constraints = BoxConstraints.tight(mounted.viewportSize);
  final root = layoutWidget(mounted.app, ctx, constraints);
  return MountedApp(
    app: mounted.app,
    viewportSize: mounted.viewportSize,
    root: root,
    frameCount: satAdd(mounted.frameCount, 1),
  );
}
