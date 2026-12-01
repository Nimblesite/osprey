// osprey: namespace=flutter
// osprey: module=Rendering

import 'painting.dart';
import 'widgets.dart';

/// Flutter box layout and render tree ([FLAVOR-DART-FLUTTER-RENDERING]).
/// Lays out a `Widget<A>` tree against `BoxConstraints`, producing positioned
/// `RenderNode`s and depth-first control bindings (matching `@osprey/native`'s
/// control-ordinal dispatch).

/// One laid-out node in the render tree.
class RenderNode {
  final String kind;
  final String label;
  final Size boxSize;
  final Offset boxOffset;
  final int controlOrdinal;
  final List<RenderNode> children;
  const RenderNode(
    this.kind,
    this.label,
    this.boxSize,
    this.boxOffset,
    this.controlOrdinal,
    this.children,
  );
}

/// Result of laying out a widget subtree: its `RenderNode` and collected actions.
class LayoutStep<A> {
  final RenderNode node;
  final List<A> bindings;
  const LayoutStep(this.node, this.bindings);
}

/// Internal accumulator for laying out flex children in order.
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
  return count * fontSize * 0.6;
}

double _textHeight(double fontSize) => fontSize * 1.4;

/// Reposition a `RenderNode` to `(dx, dy)` while keeping its size and children.
RenderNode _withOffset(RenderNode node, double dx, double dy) {
  return RenderNode(
    kind: node.kind,
    label: node.label,
    boxSize: node.boxSize,
    boxOffset: Offset(dx: dx, dy: dy),
    controlOrdinal: node.controlOrdinal,
    children: node.children,
  );
}

/// Lay out a `Widget<A>` tree within `constraints`, collecting control bindings
/// starting from `priorBindings`.
LayoutStep<A> layoutWidget<A>(
  Widget<A> widget,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  return switch (widget) {
    Text(data: final data, style: final style) => _layoutText(data, style, constraints, priorBindings),
    Icon(iconName: final iconName, iconSize: final iconSize) =>
      _layoutIcon(iconName, iconSize, constraints, priorBindings),
    Center(child: final child) => _layoutCenter(child, constraints, priorBindings),
    Padding(padding: final padding, child: final child) =>
      _layoutPadding(padding, child, constraints, priorBindings),
    SizedBox(width: final width, height: final height, child: final child) =>
      _layoutSizedBox(width, height, child, constraints, priorBindings),
    Container(backgroundColor: _, padding: final padding, child: final child) =>
      _layoutContainer(padding, child, constraints, priorBindings),
    Column(mainAxisAlignment: final mainAlign, crossAxisAlignment: _, children: final children) =>
      _layoutColumn(mainAlign, children, constraints, priorBindings),
    Row(mainAxisAlignment: final mainAlign, crossAxisAlignment: _, children: final children) =>
      _layoutRow(mainAlign, children, constraints, priorBindings),
    ElevatedButton(label: final label, onPressed: final action) =>
      _layoutButton('ElevatedButton', label, action, 120.0, 40.0, constraints, priorBindings),
    FloatingActionButton(tooltip: final tooltip, child: final child, onPressed: final action) =>
      _layoutFab(tooltip, child, action, constraints, priorBindings),
    AppBar(title: final title, backgroundColor: _) =>
      _layoutAppBar(title, constraints, priorBindings),
    Scaffold(appBar: final bar, body: final body, floatingActionButton: final fab) =>
      _layoutScaffold(bar, body, fab, constraints, priorBindings),
    MaterialApp(title: final title, theme: _, home: final home) =>
      _layoutMaterialApp(title, home, constraints, priorBindings),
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
      children: [],
    ),
    bindings: priorBindings,
  );
}

LayoutStep<A> _layoutIcon<A>(
  String iconName,
  double iconSize,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final measured = constrainSize(constraints, Size(width: iconSize, height: iconSize));
  return LayoutStep(
    node: RenderNode(
      kind: 'Icon',
      label: iconName,
      boxSize: measured,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      children: [],
    ),
    bindings: priorBindings,
  );
}

LayoutStep<A> _layoutCenter<A>(
  Widget<A> child,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final childStep = layoutWidget(
    child,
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
      children: [placed],
    ),
    bindings: childStep.bindings,
  );
}

LayoutStep<A> _layoutPadding<A>(
  EdgeInsets padding,
  Widget<A> child,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final inner = deflateConstraints(constraints, padding);
  final childStep = layoutWidget(child, inner, priorBindings);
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
      children: [placed],
    ),
    bindings: childStep.bindings,
  );
}

LayoutStep<A> _layoutSizedBox<A>(
  double width,
  double height,
  Widget<A> child,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final targetW = width > 0.0 ? width : constraints.maxWidth;
  final targetH = height > 0.0 ? height : constraints.maxHeight;
  final box = constrainSize(constraints, Size(width: targetW, height: targetH));
  final childStep = layoutWidget(child, boxConstraintsTight(box.width, box.height), priorBindings);
  return LayoutStep(
    node: RenderNode(
      kind: 'SizedBox',
      label: '',
      boxSize: box,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      children: [childStep.node],
    ),
    bindings: childStep.bindings,
  );
}

LayoutStep<A> _layoutContainer<A>(
  EdgeInsets padding,
  Widget<A> child,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final step = _layoutPadding(padding, child, constraints, priorBindings);
  return LayoutStep(
    node: RenderNode(
      kind: 'Container',
      label: '',
      boxSize: step.node.boxSize,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      children: step.node.children,
    ),
    bindings: step.bindings,
  );
}

LayoutStep<A> _layoutColumn<A>(
  MainAxisAlignment align,
  List<Widget<A>> children,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final childConstraints = boxConstraintsLoose(constraints.maxWidth, constraints.maxHeight);
  final initial = _FlexAcc(nodes: [], bindings: priorBindings, mainExtent: 0.0, crossExtent: 0.0);
  final acc = foldList(children, initial, (state, child) {
    final step = layoutWidget(child, childConstraints, state.bindings);
    final placed = _withOffset(step.node, 0.0, state.mainExtent);
    return _FlexAcc(
      nodes: listAppend(state.nodes, placed),
      bindings: step.bindings,
      mainExtent: state.mainExtent + step.node.boxSize.height,
      crossExtent: _maxDouble(state.crossExtent, step.node.boxSize.width),
    );
  });
  final box = constrainSize(constraints, Size(width: acc.crossExtent, height: acc.mainExtent));
  return LayoutStep(
    node: RenderNode(
      kind: 'Column',
      label: mainAxisName(align),
      boxSize: box,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      children: acc.nodes,
    ),
    bindings: acc.bindings,
  );
}

LayoutStep<A> _layoutRow<A>(
  MainAxisAlignment align,
  List<Widget<A>> children,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final childConstraints = boxConstraintsLoose(constraints.maxWidth, constraints.maxHeight);
  final initial = _FlexAcc(nodes: [], bindings: priorBindings, mainExtent: 0.0, crossExtent: 0.0);
  final acc = foldList(children, initial, (state, child) {
    final step = layoutWidget(child, childConstraints, state.bindings);
    final placed = _withOffset(step.node, state.mainExtent, 0.0);
    return _FlexAcc(
      nodes: listAppend(state.nodes, placed),
      bindings: step.bindings,
      mainExtent: state.mainExtent + step.node.boxSize.width,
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
      children: acc.nodes,
    ),
    bindings: acc.bindings,
  );
}

LayoutStep<A> _layoutButton<A>(
  String kind,
  String label,
  A action,
  double minW,
  double minH,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final ordinal = length(priorBindings);
  final nextBindings = listAppend(priorBindings, action);
  final box = constrainSize(constraints, Size(width: minW, height: minH));
  return LayoutStep(
    node: RenderNode(
      kind: kind,
      label: label,
      boxSize: box,
      boxOffset: offsetZero(),
      controlOrdinal: ordinal,
      children: [],
    ),
    bindings: nextBindings,
  );
}

LayoutStep<A> _layoutFab<A>(
  String tooltip,
  Widget<A> child,
  A action,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final ordinal = length(priorBindings);
  final withFab = listAppend(priorBindings, action);
  final childStep = layoutWidget(child, boxConstraintsLoose(56.0, 56.0), withFab);
  final box = constrainSize(constraints, Size(width: 56.0, height: 56.0));
  return LayoutStep(
    node: RenderNode(
      kind: 'FloatingActionButton',
      label: tooltip,
      boxSize: box,
      boxOffset: offsetZero(),
      controlOrdinal: ordinal,
      children: [childStep.node],
    ),
    bindings: childStep.bindings,
  );
}

LayoutStep<A> _layoutAppBar<A>(
  Widget<A> title,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final barSize = constrainSize(constraints, Size(width: constraints.maxWidth, height: 56.0));
  final titleStep = layoutWidget(title, boxConstraintsLoose(barSize.width, barSize.height), priorBindings);
  return LayoutStep(
    node: RenderNode(
      kind: 'AppBar',
      label: '',
      boxSize: barSize,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      children: [titleStep.node],
    ),
    bindings: titleStep.bindings,
  );
}

LayoutStep<A> _layoutScaffold<A>(
  Widget<A> appBar,
  Widget<A> body,
  Widget<A> fab,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final barStep = layoutWidget(appBar, boxConstraintsLoose(constraints.maxWidth, 56.0), priorBindings);
  final bodyH = constraints.maxHeight - barStep.node.boxSize.height;
  final bodyConstraints = boxConstraintsTight(constraints.maxWidth, bodyH < 0.0 ? 0.0 : bodyH);
  final bodyStep = layoutWidget(body, bodyConstraints, barStep.bindings);
  final placedBody = _withOffset(bodyStep.node, 0.0, barStep.node.boxSize.height);
  final fabStep = layoutWidget(fab, boxConstraintsLoose(56.0, 56.0), bodyStep.bindings);
  final fabX = constraints.maxWidth - 72.0;
  final fabY = constraints.maxHeight - 72.0;
  final placedFab = _withOffset(fabStep.node, fabX < 0.0 ? 0.0 : fabX, fabY < 0.0 ? 0.0 : fabY);
  final fullSize = constrainSize(constraints, Size(width: constraints.maxWidth, height: constraints.maxHeight));
  return LayoutStep(
    node: RenderNode(
      kind: 'Scaffold',
      label: '',
      boxSize: fullSize,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      children: [barStep.node, placedBody, placedFab],
    ),
    bindings: fabStep.bindings,
  );
}

LayoutStep<A> _layoutMaterialApp<A>(
  String title,
  Widget<A> home,
  BoxConstraints constraints,
  List<A> priorBindings,
) {
  final homeStep = layoutWidget(home, constraints, priorBindings);
  return LayoutStep(
    node: RenderNode(
      kind: 'MaterialApp',
      label: title,
      boxSize: homeStep.node.boxSize,
      boxOffset: offsetZero(),
      controlOrdinal: 0 - 1,
      children: [homeStep.node],
    ),
    bindings: homeStep.bindings,
  );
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
