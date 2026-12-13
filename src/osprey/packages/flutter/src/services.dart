// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).
// osprey: namespace=flutter
// osprey: module=Services

import 'painting.dart';

/// Flutter platform services types, ported from
/// `packages/flutter/lib/services.dart`.

/// Describes the contrast of a theme or color palette. Names mirror
/// `dart:ui`'s `Brightness`; no engine source is copied.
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

  static const SystemUiOverlayStyle light =
      SystemUiOverlayStyle(statusBarBrightness: Brightness.dark);
  static const SystemUiOverlayStyle dark =
      SystemUiOverlayStyle(statusBarBrightness: Brightness.light);
}

/// Thrown to indicate that a platform interaction failed in the platform
/// plugin, ported from `packages/flutter/lib/src/services/message_codec.dart`.
class PlatformException {
  final String code;
  final String? message;
  final Object? details;
  final String? stacktrace;

  PlatformException({
    required this.code,
    this.message,
    this.details,
    this.stacktrace,
  });

  @override
  String toString() => 'PlatformException($code, $message, $details, $stacktrace)';
}

/// A named channel for communicating with platform plugins using asynchronous
/// method calls, ported from `packages/flutter/lib/src/services/platform_channel.dart`.
class MethodChannel {
  final String name;
  const MethodChannel(this.name);
  T? invokeMethod<T>(String method, [Object? arguments]) {
    final _ = method;
    final _ = arguments != null;
    return null;
  }
  List<T>? invokeListMethod<T>(String method, [Object? arguments]) {
    final _ = method;
    final _ = arguments != null;
    return null;
  }
  Map<K, V>? invokeMapMethod<K, V>(String method, [Object? arguments]) {
    final _ = method;
    final _ = arguments != null;
    return null;
  }
}

/// How route information updates are reported to the engine.
enum RouteInformationReportingType {
  none,
  neglect,
  navigate,
}

/// Controls specific aspects of the system navigation stack, ported from
/// `packages/flutter/lib/src/services/system_navigator.dart`.
class SystemNavigator {
  static void selectMultiEntryHistory() {}
  static void routeInformationUpdated({
    String? location,
    Object? uri,
    Object? state,
    bool replace = false,
  }) {
    final _ = location != null;
    final _ = uri != null;
    final _ = state != null;
    final _ = replace;
  }
}

/// Controls specific aspects of the operating system's graphical interface.
class SystemChrome {
  static void setSystemUIOverlayStyle(SystemUiOverlayStyle style) {
    final _ = style;
  }
}

/// Method call descriptor for platform channels.
class MethodCall {
  final String method;
  final Object? arguments;
  const MethodCall(this.method, [this.arguments]);
}

/// Abstract codec for method channel calls.
abstract class MethodCodec {
  const MethodCodec();
  Object? encodeMethodCall(MethodCall call);
}

/// JSON method codec for platform channels.
class JSONMethodCodec extends MethodCodec {
  const JSONMethodCodec();
  @override
  Object? encodeMethodCall(MethodCall call) {
    final _ = call;
    return null;
  }
}
