// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// osprey: namespace=flutter
// osprey: module=Cupertino

import 'foundation.dart';
import 'painting.dart';
import 'widgets.dart';

export 'foundation.dart';
export 'painting.dart';
export 'widgets.dart';

/// Cupertino widgets and pages ported from `packages/flutter/lib/cupertino.dart`.

/// Coordinates hero transitions between routes.
class HeroController {
  const HeroController();
}

/// Top-level Cupertino application widget.
class CupertinoApp extends StatelessWidget {
  final Widget? home;
  const CupertinoApp({this.home});
  static HeroController createCupertinoHeroController() => const HeroController();

  @override
  Widget build(BuildContext context) {
    final _ = context;
    return home ?? const SizedBox();
  }
}

/// A Cupertino-styled page for the Navigator pages API.
class CupertinoPage<T> extends Page<T> {
  final Widget child;
  const CupertinoPage({
    required this.child,
    super.key,
    super.name,
    super.arguments,
    super.restorationId,
  });

  @override
  Route<T> createRoute(BuildContext context) => MaterialPageRoute<T>(
    builder: (_) => child,
    settings: RouteSettings(name: name, arguments: arguments),
  );
}

/// Cupertino navigation bar widget.
class CupertinoNavigationBar extends StatelessWidget {
  final Widget? middle;
  const CupertinoNavigationBar({this.middle});

  @override
  Widget build(BuildContext context) {
    final _ = context;
    return AppBar(title: middle);
  }
}

/// Cupertino page scaffold widget.
class CupertinoPageScaffold extends StatelessWidget {
  final Widget? navigationBar;
  final Widget child;
  const CupertinoPageScaffold({this.navigationBar, required this.child});

  @override
  Widget build(BuildContext context) {
    final _ = context;
    return Scaffold(appBar: navigationBar, body: child);
  }
}

/// Cupertino button widget.
class CupertinoButton extends StatelessWidget {
  final VoidCallback? onPressed;
  final Widget child;
  const CupertinoButton({required this.child, this.onPressed});

  @override
  Widget build(BuildContext context) {
    final _ = context;
    return TextButton(onPressed: onPressed, child: child);
  }
}
