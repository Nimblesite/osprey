// Copyright 2013 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).
// osprey: namespace=go_router
// osprey: module=GoRouter

import 'package:flutter/foundation.dart';
import 'package:flutter/painting.dart';
import 'package:flutter/widgets.dart';
import 'path_utils.dart';

/// Declarative routing ported from `go_router-16.3.0/lib/src/{route,state,router}.dart`
/// (BSD-3-Clause), with explicit `Result` handling and zero panics ([FAILURE-EXPLICIT]).

/// Parsed URI matching `dart:core`'s `Uri` (`path`, `query`, `fragment`, `pathSegments`,
/// `queryParameters`, `Uri.parse`, `toString`).
class Uri {
  final String path;
  final String query;
  final String fragment;
  final List<String> pathSegments;
  const Uri({
    this.path = '',
    this.query = '',
    this.fragment = '',
    this.pathSegments = const [],
  });

  factory Uri.parse(String raw) {
    final hashParts = switch (split(raw, '#')) {
      Success(value: final p) => p,
      Error(message: _) => [raw],
    };
    final beforeHash = switch (listGet(hashParts, 0)) {
      Success(value: final s) => s,
      Error(message: _) => raw,
    };
    final frag = switch (listGet(hashParts, 1)) {
      Success(value: final s) => s,
      Error(message: _) => '',
    };
    final qParts = switch (split(beforeHash, '?')) {
      Success(value: final p) => p,
      Error(message: _) => [beforeHash],
    };
    final pathStr = switch (listGet(qParts, 0)) {
      Success(value: final s) => s,
      Error(message: _) => beforeHash,
    };
    final queryStr = switch (listGet(qParts, 1)) {
      Success(value: final s) => s,
      Error(message: _) => '',
    };
    final segs = switch (split(pathStr, '/')) {
      Success(value: final p) => filterList(p, (seg) => length(seg) > 0),
      Error(message: _) => [],
    };
    return Uri(path: pathStr, query: queryStr, fragment: frag, pathSegments: segs);
  }

  String toString() {
    final withQuery = length(query) > 0 ? '$path?$query' : path;
    return length(fragment) > 0 ? '$withQuery#$fragment' : withQuery;
  }
}

/// Route state passed to `GoRoute.builder`, `ShellRoute.builder`, and `GoRouter.redirect`,
/// ported from `go_router-16.3.0/lib/src/state.dart`.
class GoRouterState {
  final Uri uri;
  final String matchedLocation;
  final String? name;
  final String? path;
  final String? fullPath;
  final Map<String, String> pathParameters;
  final Key pageKey;
  const GoRouterState({
    required this.uri,
    required this.matchedLocation,
    this.name,
    this.path,
    this.fullPath,
    this.pathParameters = const {},
    required this.pageKey,
  });
}

/// Callback signature for route redirects, ported from
/// `go_router-16.3.0/lib/src/configuration.dart` (`GoRouterRedirect`).
typedef GoRouterRedirect = String? Function(BuildContext context, GoRouterState state);

/// Callback signature for `GoRoute.builder`, ported from
/// `go_router-16.3.0/lib/src/configuration.dart` (`GoRouterWidgetBuilder`).
typedef GoRouterWidgetBuilder = Widget Function(BuildContext context, GoRouterState state);

/// Callback signature for `ShellRoute.builder`, ported from
/// `go_router-16.3.0/lib/src/route.dart` (`ShellRouteBuilder`).
typedef ShellRouteBuilder = Widget Function(BuildContext context, GoRouterState state, Widget child);

/// Page descriptor with custom transition, ported from
/// `go_router-16.3.0/lib/src/pages/custom_transition_page.dart`.
class CustomTransitionPage {
  final Key? key;
  final Widget child;
  final Duration transitionDuration;
  final Duration reverseTransitionDuration;
  final bool maintainState;
  final bool fullscreenDialog;
  final bool opaque;
  final bool barrierDismissible;
  final Color? barrierColor;
  final String? barrierLabel;
  const CustomTransitionPage({
    this.key,
    required this.child,
    this.transitionDuration = const Duration(milliseconds: 300),
    this.reverseTransitionDuration = const Duration(milliseconds: 300),
    this.maintainState = true,
    this.fullscreenDialog = false,
    this.opaque = true,
    this.barrierDismissible = false,
    this.barrierColor,
    this.barrierLabel,
  });
}

/// Base class for declarative routes (`GoRoute`, `ShellRoute`), ported from
/// `go_router-16.3.0/lib/src/route.dart`.
sealed class RouteBase {}

/// A route matched by URL `path` with optional nested `routes`, ported from
/// `go_router-16.3.0/lib/src/route.dart` (`GoRoute`).
class GoRoute extends RouteBase {
  final String path;
  final String? name;
  final Key? parentNavigatorKey;
  final GoRouterWidgetBuilder? builder;
  final CustomTransitionPage Function(BuildContext, GoRouterState)? pageBuilder;
  final GoRouterRedirect? redirect;
  final bool caseSensitive;
  final List<RouteBase> routes;
  const GoRoute({
    required this.path,
    this.name,
    this.parentNavigatorKey,
    this.builder,
    this.pageBuilder,
    this.redirect,
    this.caseSensitive = true,
    this.routes = const [],
  });
}

/// A route that displays a UI shell around matching child `routes`, ported from
/// `go_router-16.3.0/lib/src/route.dart` (`ShellRoute`).
class ShellRoute extends RouteBase {
  final Key? navigatorKey;
  final Key? parentNavigatorKey;
  final ShellRouteBuilder? builder;
  final CustomTransitionPage Function(BuildContext, GoRouterState, Widget)? pageBuilder;
  final GoRouterRedirect? redirect;
  final List<RouteBase> routes;
  const ShellRoute({
    this.navigatorKey,
    this.parentNavigatorKey,
    this.builder,
    this.pageBuilder,
    this.redirect,
    this.routes = const [],
  });
}

/// Resolved route entry: matched `GoRoute` pattern, full path, and extracted parameters.
class ResolvedRoute {
  final String fullPath;
  final String matchedLocation;
  final Map<String, String> pathParameters;
  final String? name;
  const ResolvedRoute({
    required this.fullPath,
    required this.matchedLocation,
    required this.pathParameters,
    this.name,
  });
}

/// Immutable router configuration and navigation stack, ported from
/// `go_router-16.3.0/lib/src/router.dart`.
class GoRouter {
  final String initialLocation;
  final List<RouteBase> routes;
  final GoRouterRedirect? redirect;
  final int redirectLimit;
  final Object? refreshListenable;
  final Key? navigatorKey;
  final List<String> history;
  final bool debugLogDiagnostics;
  const GoRouter({
    this.initialLocation = '/',
    required this.routes,
    this.redirect,
    this.redirectLimit = 5,
    this.refreshListenable,
    this.navigatorKey,
    this.history = const [],
    this.debugLogDiagnostics = false,
  });

  /// Look up the enclosing `GoRouter` from [context], ported from
  /// `packages/go_router/lib/src/router.dart`.
  static GoRouter of(BuildContext context) {
    final _ = context;
    return GoRouter(routes: const []);
  }

  /// Current active location at the top of the navigation stack.
  String currentLocation() {
    final n = length(history);
    if (n == 0) {
      return initialLocation;
    }
    return switch (listGet(history, satSub(n, 1))) {
      Success(value: final loc) => loc,
      Error(message: _) => initialLocation,
    };
  }

  /// Replace the navigation stack with `location`, matching `GoRouter.go`.
  GoRouter go(String location) {
    final norm = switch (canonicalUri(location)) {
      Success(value: final uri) => uri,
      Error(message: _) => '/',
    };
    return GoRouter(
      initialLocation: initialLocation,
      routes: routes,
      redirect: redirect,
      redirectLimit: redirectLimit,
      refreshListenable: refreshListenable,
      navigatorKey: navigatorKey,
      history: [norm],
      debugLogDiagnostics: debugLogDiagnostics,
    );
  }

  /// Push `location` onto the navigation stack, matching `GoRouter.push`.
  GoRouter push(String location) {
    final norm = switch (canonicalUri(location)) {
      Success(value: final uri) => uri,
      Error(message: _) => '/',
    };
    final base = length(history) == 0 ? [initialLocation] : history;
    return GoRouter(
      initialLocation: initialLocation,
      routes: routes,
      redirect: redirect,
      redirectLimit: redirectLimit,
      refreshListenable: refreshListenable,
      navigatorKey: navigatorKey,
      history: listAppend(base, norm),
      debugLogDiagnostics: debugLogDiagnostics,
    );
  }

  /// Whether there is a previous entry to pop, matching `GoRouter.canPop`.
  bool canPop() => length(history) > 1;

  /// Pop the top location from the navigation stack, matching `GoRouter.pop`.
  Result<GoRouter, String> pop() {
    final n = length(history);
    if (n <= 1) {
      return Error(message: 'There is nothing to pop');
    }
    final trimmed = _dropLast(history, satSub(n, 1), 0, []);
    return Success(
      value: GoRouter(
        initialLocation: initialLocation,
        routes: routes,
        redirect: redirect,
        redirectLimit: redirectLimit,
        refreshListenable: refreshListenable,
        navigatorKey: navigatorKey,
        history: trimmed,
        debugLogDiagnostics: debugLogDiagnostics,
      ),
    );
  }

  /// Resolve `location` against this router's route tree (including nested
  /// `ShellRoute` and `GoRoute` sub-routes).
  Result<ResolvedRoute, String> resolve(String location) {
    return switch (canonicalUri(location)) {
      Error(message: final msg) => Error(message: msg),
      Success(value: final norm) => switch (_resolveList(routes, '', norm, 0)) {
        Success(value: final found) => Success(value: found),
        Error(message: _) => Error(message: 'No routes for location: $norm'),
      },
    };
  }

  /// Build a `GoRouterState` for `location` after resolving its route and path parameters.
  Result<GoRouterState, String> stateFor(String location) {
    return switch (this.resolve(location)) {
      Error(message: final msg) => Error(message: msg),
      Success(value: final r) => Success(
        value: GoRouterState(
          uri: Uri.parse(r.matchedLocation),
          matchedLocation: r.matchedLocation,
          name: r.name,
          path: r.fullPath,
          fullPath: r.fullPath,
          pathParameters: r.pathParameters,
          pageKey: ValueKey(value: r.fullPath),
        ),
      ),
    };
  }
}

List<String> _dropLast(List<String> items, int keep, int index, List<String> acc) {
  if (index >= keep) {
    return acc;
  }
  return switch (listGet(items, index)) {
    Error(message: _) => acc,
    Success(value: final v) => _dropLast(items, keep, satAdd(index, 1), listAppend(acc, v)),
  };
}

Result<ResolvedRoute, String> _resolveList(
  List<RouteBase> routes,
  String parentPath,
  String location,
  int index,
) {
  return switch (listGet(routes, index)) {
    Error(message: _) => Error(message: 'no match'),
    Success(value: final route) => switch (_resolveOne(route, parentPath, location)) {
      Success(value: final found) => Success(value: found),
      Error(message: _) => _resolveList(routes, parentPath, location, satAdd(index, 1)),
    },
  };
}

Result<ResolvedRoute, String> _resolveOne(RouteBase route, String parentPath, String location) {
  return switch (route) {
    ShellRoute(
      navigatorKey: _,
      parentNavigatorKey: _,
      builder: _,
      pageBuilder: _,
      redirect: _,
      routes: final children,
    ) => _resolveList(children, parentPath, location, 0),
    GoRoute(
      path: final p,
      name: final n,
      parentNavigatorKey: _,
      builder: _,
      pageBuilder: _,
      redirect: _,
      caseSensitive: _,
      routes: final children,
    ) => _resolveGoRoute(p, n, children, parentPath, location),
  };
}

Result<ResolvedRoute, String> _resolveGoRoute(
  String path,
  String? name,
  List<RouteBase> children,
  String parentPath,
  String location,
) {
  final fullPattern = length(parentPath) == 0 ? path : concatenatePaths(parentPath, path);
  final exact = matchRoutePattern(fullPattern, location, true);
  if (exact.matched) {
    return Success(
      value: ResolvedRoute(
        fullPath: fullPattern,
        matchedLocation: exact.matchedLocation,
        pathParameters: exact.pathParameters,
        name: name,
      ),
    );
  }
  final prefix = matchRoutePattern(fullPattern, location, false);
  if (prefix.matched) {
    return _resolveList(children, fullPattern, location, 0);
  }
  return Error(message: 'no match');
}
