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

  static SystemUiOverlayStyle get light => const SystemUiOverlayStyle(
    systemNavigationBarColor: Color(0xFF000000),
    systemNavigationBarIconBrightness: Brightness.light,
    statusBarIconBrightness: Brightness.light,
    statusBarBrightness: Brightness.dark,
  );

  static SystemUiOverlayStyle get dark => const SystemUiOverlayStyle(
    systemNavigationBarColor: Color(0xFF000000),
    systemNavigationBarIconBrightness: Brightness.light,
    statusBarIconBrightness: Brightness.dark,
    statusBarBrightness: Brightness.light,
  );

  const SystemUiOverlayStyle({
    this.systemNavigationBarColor,
    this.systemNavigationBarDividerColor,
    this.systemNavigationBarIconBrightness,
    this.statusBarColor,
    this.statusBarBrightness,
    this.statusBarIconBrightness,
  });
}
