// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// osprey: namespace=flutter
// osprey: module=Services

import 'painting.dart';

/// Flutter platform services types, ported from
/// `packages/flutter/lib/services.dart`.

/// Describes the contrast of a theme or color palette, ported from
/// `dart:ui` (`Brightness`).
enum Brightness {
  dark,
  light,
}

/// Specifies a preference for the style of the system overlays, ported from
/// `packages/flutter/lib/src/services/system_chrome.dart`.
class SystemUiOverlayStyle {
  final Color? systemNavigationBarColor;
  final Color? systemNavigationBarDividerColor;
  final Brightness? systemNavigationBarIconBrightness;
  final Color? statusBarColor;
  final Brightness? statusBarBrightness;
  final Brightness? statusBarIconBrightness;

  const SystemUiOverlayStyle({
    this.systemNavigationBarColor,
    this.systemNavigationBarDividerColor,
    this.systemNavigationBarIconBrightness,
    this.statusBarColor,
    this.statusBarBrightness,
    this.statusBarIconBrightness,
  });
}
