// osprey: namespace=flutter
// osprey: module=Material

import 'foundation.dart';
import 'painting.dart';
import 'widgets.dart';
import 'rendering.dart';

/// Material application lifecycle and ergonomic widget builders ([FLAVOR-DART-FLUTTER-MATERIAL]).
/// Follows `@osprey/native`'s immutable session + control-ordinal dispatch model.

/// A Flutter application definition: initial state, pure state reducer, and widget builder.
class FlutterApp<S, A> {
  final S initialState;
  final S Function(S, A) update;
  final Widget<A> Function(BuildContext, S) build;
  final ThemeData theme;
  const FlutterApp(this.initialState, this.update, this.build, this.theme);
}

/// Live immutable Flutter session holding current state, viewport, and rendered frame.
class FlutterSession<S, A> {
  final FlutterApp<S, A> app;
  final S state;
  final Size viewportSize;
  final RenderNode root;
  final List<A> bindings;
  final int frameCount;
  const FlutterSession(
    this.app,
    this.state,
    this.viewportSize,
    this.root,
    this.bindings,
    this.frameCount,
  );
}

/// Mount `app` into a viewport of `viewportSize` and render the first frame.
FlutterSession<S, A> runApp<S, A>(FlutterApp<S, A> app, Size viewportSize) {
  final ctx = buildContext(app.theme, viewportSize);
  final tree = app.build(ctx, app.initialState);
  final constraints = boxConstraintsTight(viewportSize.width, viewportSize.height);
  final laidOut = layoutWidget(tree, constraints, []);
  return FlutterSession(
    app: app,
    state: app.initialState,
    viewportSize: viewportSize,
    root: laidOut.node,
    bindings: laidOut.bindings,
    frameCount: 1,
  );
}

/// Dispatch a tap on control `ordinal`, updating state and rebuilding the frame.
/// Refuses out-of-range ordinals with `Error` (never panics, [FAILURE-EXPLICIT]).
Result<FlutterSession<S, A>, String> tapControl<S, A>(
  FlutterSession<S, A> session,
  int ordinal,
) {
  final found = listGet(session.bindings, ordinal);
  return switch (found) {
    Error(message: _) => Error(message: 'Unknown control $ordinal'),
    Success(value: final action) => _rebuildAfterAction(session, action),
  };
}

Result<FlutterSession<S, A>, String> _rebuildAfterAction<S, A>(
  FlutterSession<S, A> session,
  A action,
) {
  final nextState = session.app.update(session.state, action);
  final ctx = buildContext(session.app.theme, session.viewportSize);
  final tree = session.app.build(ctx, nextState);
  final constraints = boxConstraintsTight(session.viewportSize.width, session.viewportSize.height);
  final laidOut = layoutWidget(tree, constraints, []);
  return Success(
    value: FlutterSession(
      app: session.app,
      state: nextState,
      viewportSize: session.viewportSize,
      root: laidOut.node,
      bindings: laidOut.bindings,
      frameCount: satAdd(session.frameCount, 1),
    ),
  );
}
