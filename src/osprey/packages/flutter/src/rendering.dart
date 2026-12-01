// osprey: namespace=flutter
// osprey: module=Rendering

import 'painting.dart';
import 'widgets.dart';

/// Flutter box layout, Canvas painting, and pointer hit-testing
/// ([FLAVOR-DART-FLUTTER-RENDERING]).
/// Lays out a `Widget<A>` tree against `BoxConstraints`, paints `DrawOp`
/// canvas commands (`DrawRect`, `DrawCircle`, `DrawText`), and hit-tests raw
/// `(x, y)` pointer coordinates against laid-out boxes — zero host widget mapping.

/// One canvas drawing command produced by Flutter's paint pass (`dart:ui` Canvas).
sealed class DrawOp {}

/// Filled rectangle at `(x, y)` with size `(w, h)`, ARGB `color`, and `depth`.
class DrawRect extends DrawOp {
  final double x;
  final double y;
  final double w;
  final double h;
  final int color;
  final int depth;
  const DrawRect(this.x, this.y, this.w, this.h, this.color, this.depth);
}

/// Filled circle centered at `(cx, cy)` with `radius`, ARGB `color`, and `depth`.
class DrawCircle extends DrawOp {
  final double cx;
  final double cy;
  final double radius;
  final int color;
  final int depth;
  const DrawCircle(this.cx, this.cy, this.radius, this.color, this.depth);
}

/// Styled text run at `(x, y)` with `fontSize`, ARGB `color`, `weight`, and `depth`.
class DrawText extends DrawOp {
  final String text;
  final double x;
  final double y;
  final double fontSize;
  final int color;
  final int weight;
  final int depth;
  const DrawText(this.text, this.x, this.y, this.fontSize, this.color, this.weight, this.depth);
}

/// One laid-out node in the render tree.
class RenderNode {
  final String kind;
  final String label;
  final Size boxSize;
  final Offset boxOffset;
  final int controlOrdinal;
  final int fillColor;
  final int inkColor;
  final double fontSize;
  final int fontWeight;
  final List<RenderNode> children;
  const RenderNode(
    this.kind,
    this.label,
    this.boxSize,
    this.boxOffset,
    this.controlOrdinal,
    this.fillColor,
    this.inkColor,
    this.fontSize,
    this.fontWeight,
    this.children,
  );
}

/// Result of laying out a widget subtree: its `RenderNode` and collected actions.
class LayoutStep<A> {
  final RenderNode node;
  final List<A> bindings;
  const LayoutStep(this.node, this.bindings);
}

class _FlexAcc<A> {
  final List<RenderNode> nodes;
  final List<A> bindings;
  final double mainExtent;
  final double crossExtent;
  const _FlexAcc(this.nodes, this.bindings, this.mainExtent, this.crossExtent);
}

double _maxDouble(double a, double b) => a > b ? a : b;

double _textWidth(String data, double fontSize) {
  final count = toFloat(length(data));
  return count * fontSize * 0.58;
}

double _textHeight(double fontSize) => fontSize * 1.4;

RenderNode _withOffset(RenderNode node, double dx, double dy) {
  return RenderNode(
    kind: node.kind,
    label: node.label,
    boxSize: node.boxSize,
    boxOffset: Offset(dx: dx, dy: dy),
    controlOrdinal: node.controlOrdinal,
    fillColor: node.fillColor,
    inkColor: node.inkColor,
    fontSize: node.fontSize,
    fontWeight: node.fontWeight,
    children: node.children,
  );
}

/// Lay out a `Widget<A>` tree within `constraints`, collecting control bindings.
LayoutStep<A> layoutWidget<A>(
  Widget<A> widget,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  return _layoutWithTheme(widget, themeLight(), constraints, priorBindings);
}

LayoutStep<A> _layoutWithTheme<A>(
  Widget<A> widget,
  ThemeData theme,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  return switch (widget) {
    Text(data: final data, style: final style) => _layoutText(data, style, constraints, priorBindings),
    Icon(iconName: final iconName, iconSize: final iconSize) =>
      _layoutIcon(iconName, iconSize, theme, constraints, priorBindings),
    Center(child: final child) => _layoutCenter(child, theme, constraints, priorBindings),
    Padding(padding: final padding, child: final child) =>
      _layoutPadding(padding, child, theme, constraints, priorBindings),
    SizedBox(width: final width, height: final height, child: final child) =>
      _layoutSizedBox(width, height, child, theme, constraints, priorBindings),
    Container(backgroundColor: final bg, padding: final padding, child: final child) =>
      _layoutContainer(bg, padding, child, theme, constraints, priorBindings),
    Column(mainAxisAlignment: final mainAlign, crossAxisAlignment: _, children: final children) =>
      _layoutColumn(mainAlign, children, theme, constraints, priorBindings),
    Row(mainAxisAlignment: final mainAlign, crossAxisAlignment: _, children: final children) =>
      _layoutRow(mainAlign, children, theme, constraints, priorBindings),
    ElevatedButton(label: final label, onPressed: final action) =>
      _layoutButton(label, action, theme, constraints, priorBindings),
    FloatingActionButton(tooltip: final tooltip, child: final child, onPressed: final action) =>
      _layoutFab(tooltip, child, action, theme, constraints, priorBindings),
    AppBar(title: final title, backgroundColor: final bg) =>
      _layoutAppBar(title, bg, theme, constraints, priorBindings),
    Scaffold(appBar: final bar, body: final body, floatingActionButton: final fab) =>
      _layoutScaffold(bar, body, fab, theme, constraints, priorBindings),
    MaterialApp(title: final title, theme: final appTheme, home: final home) =>
      _layoutMaterialApp(title, appTheme, home, constraints, priorBindings),
  };
}

LayoutStep<A> _layoutText<A>(
  String data,
  TextStyle style,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final measured = constrainSize(
    constraints,
    Size(width: _textWidth(data, style.fontSize), height: _textHeight(style.fontSize)),
  );
  return LayoutStep(
    node: RenderNode(
      kind: 'Text',
      label: data,
      boxSize: measured,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      fillColor: Colors.transparent,
      inkColor: style.color,
      fontSize: style.fontSize,
      fontWeight: style.weight,
      children: [],
    ),
    bindings: priorBindings,
  );
}

LayoutStep<A> _layoutIcon<A>(
  String iconName,
  double iconSize,
  ThemeData theme,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final measured = constrainSize(constraints, Size(width: iconSize, height: iconSize));
  final glyph = iconName == Icons.add ? '+' : iconName;
  return LayoutStep(
    node: RenderNode(
      kind: 'Icon',
      label: glyph,
      boxSize: measured,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      fillColor: Colors.transparent,
      inkColor: theme.colorScheme.onPrimary,
      fontSize: iconSize,
      fontWeight: 700,
      children: [],
    ),
    bindings: priorBindings,
  );
}

LayoutStep<A> _layoutCenter<A>(
  Widget<A> child,
  ThemeData theme,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final childStep = _layoutWithTheme(
    child,
    theme,
    boxConstraintsLoose(constraints.maxWidth, constraints.maxHeight),
    priorBindings,
  );
  final box = constrainSize(
    constraints,
    Size(width: constraints.maxWidth, height: constraints.maxHeight),
  );
  final dx = (box.width - childStep.node.boxSize.width) / 2.0;
  final dy = (box.height - childStep.node.boxSize.height) / 2.0;
  final placed = _withOffset(childStep.node, dx < 0.0 ? 0.0 : dx, dy < 0.0 ? 0.0 : dy);
  return LayoutStep(
    node: RenderNode(
      kind: 'Center',
      label: '',
      boxSize: box,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      fillColor: Colors.transparent,
      inkColor: Colors.transparent,
      fontSize: 0.0,
      fontWeight: 400,
      children: [placed],
    ),
    bindings: childStep.bindings,
  );
}

LayoutStep<A> _layoutPadding<A>(
  EdgeInsets padding,
  Widget<A> child,
  ThemeData theme,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final inner = deflateConstraints(constraints, padding);
  final childStep = _layoutWithTheme(child, theme, inner, priorBindings);
  final totalW = childStep.node.boxSize.width + edgeInsetsHorizontal(padding);
  final totalH = childStep.node.boxSize.height + edgeInsetsVertical(padding);
  final box = constrainSize(constraints, Size(width: totalW, height: totalH));
  final placed = _withOffset(childStep.node, padding.left, padding.top);
  return LayoutStep(
    node: RenderNode(
      kind: 'Padding',
      label: '',
      boxSize: box,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      fillColor: Colors.transparent,
      inkColor: Colors.transparent,
      fontSize: 0.0,
      fontWeight: 400,
      children: [placed],
    ),
    bindings: childStep.bindings,
  );
}

LayoutStep<A> _layoutSizedBox<A>(
  double width,
  double height,
  Widget<A> child,
  ThemeData theme,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final targetW = width > 0.0 ? width : constraints.maxWidth;
  final targetH = height > 0.0 ? height : constraints.maxHeight;
  final box = constrainSize(constraints, Size(width: targetW, height: targetH));
  final childStep = _layoutWithTheme(child, theme, boxConstraintsTight(box.width, box.height), priorBindings);
  return LayoutStep(
    node: RenderNode(
      kind: 'SizedBox',
      label: '',
      boxSize: box,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      fillColor: Colors.transparent,
      inkColor: Colors.transparent,
      fontSize: 0.0,
      fontWeight: 400,
      children: [childStep.node],
    ),
    bindings: childStep.bindings,
  );
}

LayoutStep<A> _layoutContainer<A>(
  int backgroundColor,
  EdgeInsets padding,
  Widget<A> child,
  ThemeData theme,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final step = _layoutPadding(padding, child, theme, constraints, priorBindings);
  return LayoutStep(
    node: RenderNode(
      kind: 'Container',
      label: '',
      boxSize: step.node.boxSize,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      fillColor: backgroundColor,
      inkColor: Colors.transparent,
      fontSize: 0.0,
      fontWeight: 400,
      children: step.node.children,
    ),
    bindings: step.bindings,
  );
}

LayoutStep<A> _layoutColumn<A>(
  MainAxisAlignment align,
  List<Widget<A>> children,
  ThemeData theme,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final childConstraints = boxConstraintsLoose(constraints.maxWidth, constraints.maxHeight);
  final initial = _FlexAcc(nodes: [], bindings: priorBindings, mainExtent: 0.0, crossExtent: 0.0);
  final acc = foldList(children, initial, (state, child) {
    final step = _layoutWithTheme(child, theme, childConstraints, state.bindings);
    final gap = state.mainExtent > 0.0 ? 16.0 : 0.0;
    final y = state.mainExtent + gap;
    final placed = _withOffset(step.node, 0.0, y);
    return _FlexAcc(
      nodes: listAppend(state.nodes, placed),
      bindings: step.bindings,
      mainExtent: y + step.node.boxSize.height,
      crossExtent: _maxDouble(state.crossExtent, step.node.boxSize.width),
    );
  });
  final centered = mapList(acc.nodes, (child) {
    final dx = (acc.crossExtent - child.boxSize.width) / 2.0;
    return _withOffset(child, dx < 0.0 ? 0.0 : dx, child.boxOffset.dy);
  });
  final box = constrainSize(constraints, Size(width: acc.crossExtent, height: acc.mainExtent));
  return LayoutStep(
    node: RenderNode(
      kind: 'Column',
      label: mainAxisName(align),
      boxSize: box,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      fillColor: Colors.transparent,
      inkColor: Colors.transparent,
      fontSize: 0.0,
      fontWeight: 400,
      children: centered,
    ),
    bindings: acc.bindings,
  );
}

LayoutStep<A> _layoutRow<A>(
  MainAxisAlignment align,
  List<Widget<A>> children,
  ThemeData theme,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final childConstraints = boxConstraintsLoose(constraints.maxWidth, constraints.maxHeight);
  final initial = _FlexAcc(nodes: [], bindings: priorBindings, mainExtent: 0.0, crossExtent: 0.0);
  final acc = foldList(children, initial, (state, child) {
    final step = _layoutWithTheme(child, theme, childConstraints, state.bindings);
    final gap = state.mainExtent > 0.0 ? 12.0 : 0.0;
    final x = state.mainExtent + gap;
    final placed = _withOffset(step.node, x, 0.0);
    return _FlexAcc(
      nodes: listAppend(state.nodes, placed),
      bindings: step.bindings,
      mainExtent: x + step.node.boxSize.width,
      crossExtent: _maxDouble(state.crossExtent, step.node.boxSize.height),
    );
  });
  final box = constrainSize(constraints, Size(width: acc.mainExtent, height: acc.crossExtent));
  return LayoutStep(
    node: RenderNode(
      kind: 'Row',
      label: mainAxisName(align),
      boxSize: box,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      fillColor: Colors.transparent,
      inkColor: Colors.transparent,
      fontSize: 0.0,
      fontWeight: 400,
      children: acc.nodes,
    ),
    bindings: acc.bindings,
  );
}

LayoutStep<A> _layoutButton<A>(
  String label,
  A action,
  ThemeData theme,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final ordinal = length(priorBindings);
  final nextBindings = listAppend(priorBindings, action);
  final w = _maxDouble(96.0, _textWidth(label, 16.0) + 28.0);
  final box = constrainSize(constraints, Size(width: w, height: 44.0));
  return LayoutStep(
    node: RenderNode(
      kind: 'ElevatedButton',
      label: label,
      boxSize: box,
      boxOffset: offsetZero(),
      controlOrdinal: ordinal,
      fillColor: theme.colorScheme.primary,
      inkColor: theme.colorScheme.onPrimary,
      fontSize: 16.0,
      fontWeight: 600,
      children: [],
    ),
    bindings: nextBindings,
  );
}

LayoutStep<A> _layoutFab<A>(
  String tooltip,
  Widget<A> child,
  A action,
  ThemeData theme,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final ordinal = length(priorBindings);
  final withFab = listAppend(priorBindings, action);
  final childStep = _layoutWithTheme(child, theme, boxConstraintsLoose(56.0, 56.0), withFab);
  final box = constrainSize(constraints, Size(width: 56.0, height: 56.0));
  final cx = (box.width - childStep.node.boxSize.width) / 2.0;
  final cy = (box.height - childStep.node.boxSize.height) / 2.0;
  final placed = _withOffset(childStep.node, cx, cy);
  return LayoutStep(
    node: RenderNode(
      kind: 'FloatingActionButton',
      label: tooltip,
      boxSize: box,
      boxOffset: offsetZero(),
      controlOrdinal: ordinal,
      fillColor: theme.colorScheme.primary,
      inkColor: theme.colorScheme.onPrimary,
      fontSize: 28.0,
      fontWeight: 700,
      children: [placed],
    ),
    bindings: childStep.bindings,
  );
}

LayoutStep<A> _layoutAppBar<A>(
  Widget<A> title,
  int backgroundColor,
  ThemeData theme,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final barSize = constrainSize(constraints, Size(width: constraints.maxWidth, height: 64.0));
  final titleStep = _layoutWithTheme(title, theme, boxConstraintsLoose(barSize.width - 32.0, barSize.height), priorBindings);
  final ty = (barSize.height - titleStep.node.boxSize.height) / 2.0;
  final placedTitle = _withOffset(titleStep.node, 16.0, ty < 0.0 ? 0.0 : ty);
  return LayoutStep(
    node: RenderNode(
      kind: 'AppBar',
      label: '',
      boxSize: barSize,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      fillColor: backgroundColor,
      inkColor: theme.colorScheme.onPrimary,
      fontSize: 20.0,
      fontWeight: 700,
      children: [placedTitle],
    ),
    bindings: titleStep.bindings,
  );
}

LayoutStep<A> _layoutScaffold<A>(
  Widget<A> appBar,
  Widget<A> body,
  Widget<A> fab,
  ThemeData theme,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final barStep = _layoutWithTheme(appBar, theme, boxConstraintsTight(constraints.maxWidth, 64.0), priorBindings);
  final bodyH = constraints.maxHeight - barStep.node.boxSize.height;
  final bodyConstraints = boxConstraintsTight(constraints.maxWidth, bodyH < 0.0 ? 0.0 : bodyH);
  final bodyStep = _layoutWithTheme(body, theme, bodyConstraints, barStep.bindings);
  final placedBody = _withOffset(bodyStep.node, 0.0, barStep.node.boxSize.height);
  final fabStep = _layoutWithTheme(fab, theme, boxConstraintsTight(56.0, 56.0), bodyStep.bindings);
  final fabX = constraints.maxWidth - 76.0;
  final fabY = constraints.maxHeight - 88.0;
  final placedFab = _withOffset(fabStep.node, fabX < 0.0 ? 0.0 : fabX, fabY < 0.0 ? 0.0 : fabY);
  final fullSize = constrainSize(constraints, Size(width: constraints.maxWidth, height: constraints.maxHeight));
  return LayoutStep(
    node: RenderNode(
      kind: 'Scaffold',
      label: '',
      boxSize: fullSize,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      fillColor: theme.colorScheme.surface,
      inkColor: theme.colorScheme.onSurface,
      fontSize: 0.0,
      fontWeight: 400,
      children: [barStep.node, placedBody, placedFab],
    ),
    bindings: fabStep.bindings,
  );
}

LayoutStep<A> _layoutMaterialApp<A>(
  String title,
  ThemeData appTheme,
  Widget<A> home,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final homeStep = _layoutWithTheme(home, appTheme, constraints, priorBindings);
  return LayoutStep(
    node: RenderNode(
      kind: 'MaterialApp',
      label: title,
      boxSize: homeStep.node.boxSize,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      fillColor: appTheme.colorScheme.surface,
      inkColor: appTheme.colorScheme.onSurface,
      fontSize: 0.0,
      fontWeight: 400,
      children: [homeStep.node],
    ),
    bindings: homeStep.bindings,
  );
}

/// Paint `node` and its descendants into a flat `List<DrawOp>` canvas stream.
List<DrawOp> paintRenderTree(RenderNode root) {
  return _paintNode(root, 0.0, 0.0, 0, []);
}

List<DrawOp> _paintNode(
  RenderNode node,
  double originX,
  double originY,
  int depth,
  List<DrawOp> ops,
) {
  final x = originX + node.boxOffset.dx;
  final y = originY + node.boxOffset.dy;
  final w = node.boxSize.width;
  final h = node.boxSize.height;
  final withSelf = _paintSelf(node, x, y, w, h, depth, ops);
  return foldList(node.children, withSelf, (acc, child) => _paintNode(child, x, y, satAdd(depth, 1), acc));
}

List<DrawOp> _paintSelf(
  RenderNode node,
  double x,
  double y,
  double w,
  double h,
  int depth,
  List<DrawOp> ops,
) {
  if (node.kind == 'FloatingActionButton') {
    final r = w / 2.0;
    return listAppend(ops, DrawCircle(cx: x + r, cy: y + r, radius: r, color: node.fillColor, depth: depth));
  }
  if (node.kind == 'ElevatedButton') {
    final bg = listAppend(ops, DrawRect(x: x, y: y, w: w, h: h, color: node.fillColor, depth: depth));
    return listAppend(
      bg,
      DrawText(
        text: node.label,
        x: x + w / 2.0,
        y: y + h / 2.0,
        fontSize: node.fontSize,
        color: node.inkColor,
        weight: node.fontWeight,
        depth: satAdd(depth, 1),
      ),
    );
  }
  if (node.kind == 'Text' || node.kind == 'Icon') {
    return listAppend(
      ops,
      DrawText(
        text: node.label,
        x: x + w / 2.0,
        y: y + h / 2.0,
        fontSize: node.fontSize,
        color: node.inkColor,
        weight: node.fontWeight,
        depth: depth,
      ),
    );
  }
  if (node.fillColor != Colors.transparent) {
    return listAppend(ops, DrawRect(x: x, y: y, w: w, h: h, color: node.fillColor, depth: depth));
  }
  return ops;
}

/// Hit-test a pointer position `(px, py)` against the laid-out `RenderNode` tree.
/// Returns the control ordinal of the top-most interactive widget hit, or `-1`.
int hitTestRenderTree(RenderNode root, double px, double py) {
  return _hitTestNode(root, 0.0, 0.0, px, py);
}

int _hitTestNode(RenderNode node, double originX, double originY, double px, double py) {
  final x = originX + node.boxOffset.dx;
  final y = originY + node.boxOffset.dy;
  final childHit = foldList(node.children, 0 - 1, (found, child) {
    final hit = _hitTestNode(child, x, y, px, py);
    return hit >= 0 ? hit : found;
  });
  if (childHit >= 0) {
    return childHit;
  }
  final inside = px >= x && px <= x + node.boxSize.width && py >= y && py <= y + node.boxSize.height;
  if (inside && node.controlOrdinal >= 0) {
    return node.controlOrdinal;
  }
  return 0 - 1;
}

/// Map each `DrawOp` canvas command through host primitive builders (`dart:ui` Canvas sink).
List<T> mapDrawOps<T>(
  List<DrawOp> ops,
  T Function(double, double, double, double, int, int) onRect,
  T Function(double, double, double, int, int) onCircle,
  T Function(String, double, double, double, int, int, int) onText,
) {
  return mapList(ops, (op) {
    return switch (op) {
      DrawRect(x: final x, y: final y, w: final w, h: final h, color: final c, depth: final d) =>
        onRect(x, y, w, h, c, d),
      DrawCircle(cx: final cx, cy: final cy, radius: final r, color: final c, depth: final d) =>
        onCircle(cx, cy, r, c, d),
      DrawText(
        text: final t,
        x: final x,
        y: final y,
        fontSize: final sz,
        color: final c,
        weight: final wt,
        depth: final d,
      ) =>
        onText(t, x, y, sz, c, wt, d),
    };
  });
}

/// Flatten all text labels in depth-first render order, separated by `|`.
String collectRenderTexts(RenderNode node) {
  final own = node.kind == 'Text' ? node.label : '';
  final childJoined = foldList(node.children, own, (acc, child) {
    final sub = collectRenderTexts(child);
    if (sub == '') {
      return acc;
    }
    if (acc == '') {
      return sub;
    }
    return '$acc|$sub';
  });
  return childJoined;
}

/// Count total nodes in the laid-out render tree.
int countRenderNodes(RenderNode node) {
  return foldList(node.children, 1, (acc, child) => satAdd(acc, countRenderNodes(child)));
}
