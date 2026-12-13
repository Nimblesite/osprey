// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).
// osprey: namespace=flutter
// osprey: module=Rendering

import 'foundation.dart';
import 'painting.dart';
import 'widgets.dart';

export 'widgets.dart' show RenderView;

/// Canvas draw operations, Material 3 box layout, and painting for the
/// verbatim non-generic Flutter `Widget` tree ([FLAVOR-DART-FLUTTER-RENDERING]).
/// Every `RenderNode` carries its originating `Widget` (1 node per element),
/// matching Flutter's `Element.widget` model for `flutter_test` finders.

/// Canvas draw operations (`dart:ui` `Canvas` primitives).
const String _kindDecoratedBox = 'DecoratedBox';

sealed class DrawOp {}

class DrawRect extends DrawOp {
  final double x;
  final double y;
  final double width;
  final double height;
  final int color;
  const DrawRect(this.x, this.y, this.width, this.height, this.color);
}

class DrawCircle extends DrawOp {
  final double cx;
  final double cy;
  final double radius;
  final int color;
  const DrawCircle(this.cx, this.cy, this.radius, this.color);
}

class DrawText extends DrawOp {
  final double x;
  final double y;
  final String text;
  final double fontSize;
  final int color;
  const DrawText(this.x, this.y, this.text, this.fontSize, this.color);
}

/// Laid-out render box node carrying its originating `Widget` (1 node per element).
class RenderNode {
  final Widget widget;
  final String kind;
  final Offset offset;
  final Size size;
  final int color;
  final double fontSize;
  final double elevation;
  final double thickness;
  final bool enabled;
  final bool checked;
  final List<RenderNode> children;
  const RenderNode({
    required this.widget,
    required this.kind,
    this.offset = const Offset(0.0, 0.0),
    required this.size,
    this.color = 0x00000000,
    this.fontSize = 14.0,
    this.elevation = 0.0,
    this.thickness = 0.0,
    this.enabled = false,
    this.checked = false,
    this.children = const [],
  });
}

bool _isPresent<T>(T? value) => value != null;

RenderNode _shiftNode(RenderNode node, Offset delta) {
  return RenderNode(
    widget: node.widget,
    kind: node.kind,
    offset: Offset(dx: node.offset.dx + delta.dx, dy: node.offset.dy + delta.dy),
    size: node.size,
    color: node.color,
    fontSize: node.fontSize,
    elevation: node.elevation,
    thickness: node.thickness,
    enabled: node.enabled,
    checked: node.checked,
    children: node.children,
  );
}

RenderNode _emptyNode(BoxConstraints constraints) {
  return RenderNode(
    widget: SizedBox(),
    kind: 'SizedBox',
    size: constrainSize(constraints, Size(width: 0.0, height: 0.0)),
  );
}

double _estimateTextWidth(String text, double fontSize) {
  return toFloat(length(text)) * fontSize * 0.6;
}

RenderNode _layoutOptional(Widget? child, BuildContext ctx, BoxConstraints constraints) {
  return switch (child) {
    Success(value: final w) => layoutWidget(w, ctx, constraints),
    Error(message: _) => _emptyNode(constraints),
  };
}

RenderNode _layoutText(Widget w, String data, TextStyle? style, BoxConstraints constraints) {
  final s = style ?? defaultTextStyle();
  final width = _estimateTextWidth(data, s.fontSize);
  final height = s.fontSize * 1.4;
  return RenderNode(
    widget: w,
    kind: 'Text',
    size: constrainSize(constraints, Size(width: width, height: height)),
    color: s.color,
    fontSize: s.fontSize,
  );
}

RenderNode _layoutIcon(Widget w, double? size, int? color, BoxConstraints constraints) {
  final dim = size ?? 24.0;
  return RenderNode(
    widget: w,
    kind: 'Icon',
    size: constrainSize(constraints, Size(width: dim, height: dim)),
    color: color ?? Colors.black,
    fontSize: dim,
  );
}

RenderNode _layoutCenter(Widget w, String kind, Widget? child, BuildContext ctx, BoxConstraints constraints) {
  final loose = BoxConstraints.loose(Size(width: constraints.maxWidth, height: constraints.maxHeight));
  final inner = _layoutOptional(child, ctx, loose);
  final outer = constrainSize(constraints, Size(width: constraints.maxWidth, height: constraints.maxHeight));
  final dx = (outer.width - inner.size.width) * 0.5;
  final dy = (outer.height - inner.size.height) * 0.5;
  return RenderNode(
    widget: w,
    kind: kind,
    size: outer,
    children: [_shiftNode(inner, Offset(dx: dx < 0.0 ? 0.0 : dx, dy: dy < 0.0 ? 0.0 : dy))],
  );
}

RenderNode _layoutPadding(Widget w, EdgeInsets padding, Widget? child, BuildContext ctx, BoxConstraints constraints) {
  final inner = _layoutOptional(child, ctx, deflateConstraints(constraints, padding));
  final width = inner.size.width + edgeInsetsHorizontal(padding);
  final height = inner.size.height + edgeInsetsVertical(padding);
  return RenderNode(
    widget: w,
    kind: 'Padding',
    size: constrainSize(constraints, Size(width: width, height: height)),
    children: [_shiftNode(inner, Offset(dx: padding.left, dy: padding.top))],
  );
}

double _clampRange(double v, double lo, double hi) => v < lo ? lo : (v > hi ? hi : v);

RenderNode _layoutSizedBox(Widget w, double? width, double? height, Widget? child, BuildContext ctx, BoxConstraints constraints) {
  final minW = switch (width) {
    Success(value: final v) => _clampRange(v, constraints.minWidth, constraints.maxWidth),
    Error(message: _) => constraints.minWidth,
  };
  final maxW = switch (width) {
    Success(value: final v) => _clampRange(v, constraints.minWidth, constraints.maxWidth),
    Error(message: _) => constraints.maxWidth,
  };
  final minH = switch (height) {
    Success(value: final v) => _clampRange(v, constraints.minHeight, constraints.maxHeight),
    Error(message: _) => constraints.minHeight,
  };
  final maxH = switch (height) {
    Success(value: final v) => _clampRange(v, constraints.minHeight, constraints.maxHeight),
    Error(message: _) => constraints.maxHeight,
  };
  final box = BoxConstraints(minWidth: minW, maxWidth: maxW, minHeight: minH, maxHeight: maxH);
  return switch (child) {
    Success(value: final c) => _wrapSized(w, layoutWidget(c, ctx, box), constraints),
    Error(message: _) => RenderNode(
      widget: w,
      kind: 'SizedBox',
      size: constrainSize(constraints, Size(width: width ?? 0.0, height: height ?? 0.0)),
    ),
  };
}

RenderNode _wrapSized(Widget w, RenderNode inner, BoxConstraints constraints) {
  return RenderNode(
    widget: w,
    kind: 'SizedBox',
    size: constrainSize(constraints, inner.size),
    children: [inner],
  );
}

RenderNode _layoutContainer(
  Widget w,
  String kind,
  int? color,
  EdgeInsets? padding,
  double? width,
  double? height,
  BoxDecoration? decoration,
  Widget? child,
  BuildContext ctx,
  BoxConstraints constraints,
) {
  final pad = padding ?? EdgeInsets.all(0.0);
  final target = BoxConstraints(
    minWidth: width ?? constraints.minWidth,
    maxWidth: width ?? constraints.maxWidth,
    minHeight: height ?? constraints.minHeight,
    maxHeight: height ?? constraints.maxHeight,
  );
  final inner = _layoutOptional(child, ctx, deflateConstraints(target, pad));
  final boxW = width ?? (inner.size.width + edgeInsetsHorizontal(pad));
  final boxH = height ?? (inner.size.height + edgeInsetsVertical(pad));
  final bg = color ?? (decoration?.color ?? Colors.transparent);
  return RenderNode(
    widget: w,
    kind: kind,
    size: constrainSize(constraints, Size(width: boxW, height: boxH)),
    color: bg,
    children: [_shiftNode(inner, Offset(dx: pad.left, dy: pad.top))],
  );
}

List<RenderNode> _layoutChildrenList(
  List<Widget> items,
  BuildContext ctx,
  BoxConstraints childBox,
  bool vertical,
  double cursor,
  int index,
  List<RenderNode> acc,
) {
  return switch (listGet(items, index)) {
    Error(message: _) => acc,
    Success(value: final item) => _layoutNextChild(items, item, ctx, childBox, vertical, cursor, index, acc),
  };
}

List<RenderNode> _layoutNextChild(
  List<Widget> items,
  Widget item,
  BuildContext ctx,
  BoxConstraints childBox,
  bool vertical,
  double cursor,
  int index,
  List<RenderNode> acc,
) {
  final laid = layoutWidget(item, ctx, childBox);
  final placed = vertical
      ? _shiftNode(laid, Offset(dx: 0.0, dy: cursor))
      : _shiftNode(laid, Offset(dx: cursor, dy: 0.0));
  final nextCursor = vertical ? cursor + laid.size.height : cursor + laid.size.width;
  return _layoutChildrenList(items, ctx, childBox, vertical, nextCursor, satAdd(index, 1), listAppend(acc, placed));
}

double _sumWidth(List<RenderNode> nodes) => foldList(nodes, 0.0, (acc, n) => acc + n.size.width);
double _sumHeight(List<RenderNode> nodes) => foldList(nodes, 0.0, (acc, n) => acc + n.size.height);
double _maxWidth(List<RenderNode> nodes) => foldList(nodes, 0.0, (acc, n) => n.size.width > acc ? n.size.width : acc);
double _maxHeight(List<RenderNode> nodes) => foldList(nodes, 0.0, (acc, n) => n.size.height > acc ? n.size.height : acc);

RenderNode _layoutFlex(Widget w, String kind, List<Widget> children, bool vertical, BuildContext ctx, BoxConstraints constraints) {
  final loose = BoxConstraints.loose(Size(width: constraints.maxWidth, height: constraints.maxHeight));
  final laid = _layoutChildrenList(children, ctx, loose, vertical, 0.0, 0, []);
  final width = vertical ? _maxWidth(laid) : _sumWidth(laid);
  final height = vertical ? _sumHeight(laid) : _maxHeight(laid);
  return RenderNode(
    widget: w,
    kind: kind,
    size: constrainSize(constraints, Size(width: width, height: height)),
    children: laid,
  );
}

RenderNode _layoutButton(Widget w, String kind, bool enabled, Widget? child, int bg, BuildContext ctx, BoxConstraints constraints) {
  final pad = EdgeInsets.symmetric(horizontal: 16.0, vertical: 10.0);
  final loose = BoxConstraints.loose(Size(width: constraints.maxWidth, height: constraints.maxHeight));
  final inner = _layoutOptional(child, ctx, deflateConstraints(loose, pad));
  final width = inner.size.width + 32.0;
  final height = inner.size.height + 20.0;
  return RenderNode(
    widget: w,
    kind: kind,
    size: constrainSize(constraints, Size(width: width < 64.0 ? 64.0 : width, height: height < 40.0 ? 40.0 : height)),
    color: bg,
    enabled: enabled,
    children: [_shiftNode(inner, Offset(dx: 16.0, dy: 10.0))],
  );
}

RenderNode _layoutCard(
  Widget w,
  int? color,
  int? shadowColor,
  int? surfaceTintColor,
  double? elevation,
  ShapeBorder? shape,
  EdgeInsets? margin,
  Clip? clipBehavior,
  String variant,
  Widget? child,
  BuildContext ctx,
  BoxConstraints constraints,
) {
  final scheme = ctx.theme.colorScheme;
  final m3 = ctx.theme.useMaterial3;
  final m = margin ?? EdgeInsets.all(4.0);
  final defaultBg = m3
      ? (variant == 'filled'
          ? scheme.surfaceContainerHighest
          : (variant == 'outlined' ? scheme.surface : scheme.surfaceContainerLow))
      : scheme.surface;
  final bg = color ?? defaultBg;
  final shadow = shadowColor ?? scheme.shadow;
  final tint = surfaceTintColor ?? Colors.transparent;
  final elev = elevation ?? (!m3 || variant == 'elevated' ? 1.0 : 0.0);
  final defaultRadius = BorderRadius.all(Radius.circular(m3 ? 12.0 : 4.0));
  final defaultShape = m3 && variant == 'outlined'
      ? RoundedRectangleBorder(side: BorderSide(color: scheme.outlineVariant), borderRadius: defaultRadius)
      : RoundedRectangleBorder(borderRadius: defaultRadius);
  final effectiveShape = shape ?? defaultShape;
  final clip = clipBehavior ?? Clip.none;
  final inner = _layoutOptional(child, ctx, deflateConstraints(constraints, m));
  final matWidget = makeMaterial(bg, shadow, tint, elev, effectiveShape, clip, child);
  final mat = RenderNode(
    widget: matWidget,
    kind: 'Material',
    size: inner.size,
    color: bg,
    elevation: elev,
    children: [inner],
  );
  final padWidget = Padding(padding: m, child: matWidget);
  final padNode = RenderNode(
    widget: padWidget,
    kind: 'Padding',
    size: Size(width: inner.size.width + edgeInsetsHorizontal(m), height: inner.size.height + edgeInsetsVertical(m)),
    children: [_shiftNode(mat, Offset(dx: m.left, dy: m.top))],
  );
  return RenderNode(
    widget: w,
    kind: 'Card',
    size: constrainSize(constraints, padNode.size),
    color: bg,
    elevation: elev,
    children: [padNode],
  );
}

RenderNode _layoutDivider(
  Widget w,
  double? height,
  double? thickness,
  double? indent,
  double? endIndent,
  int? color,
  BorderRadius? radius,
  BuildContext ctx,
  BoxConstraints constraints,
) {
  final h = height ?? 16.0;
  final t = thickness ?? (ctx.theme.useMaterial3 ? 1.0 : 0.0);
  final start = indent ?? 0.0;
  final end = endIndent ?? 0.0;
  final boxSize = constrainSize(constraints, Size(width: constraints.maxWidth, height: h));
  final lineW = boxSize.width - start - end;
  final lineColor = color ?? ctx.theme.colorScheme.outlineVariant;
  final dec = BoxDecoration(
    border: Border(bottom: BorderSide(color: lineColor, width: t)),
    borderRadius: radius,
  );
  final line = RenderNode(
    widget: DecoratedBox(decoration: dec),
    kind: _kindDecoratedBox,
    offset: Offset(dx: start, dy: (boxSize.height - t) * 0.5),
    size: Size(width: lineW < 0.0 ? 0.0 : lineW, height: t),
    color: lineColor,
    thickness: t,
  );
  final container = RenderNode(
    widget: Container(
      height: t,
      margin: EdgeInsets(left: start, top: 0.0, right: end, bottom: 0.0),
      decoration: dec,
    ),
    kind: 'Container',
    size: boxSize,
    children: [line],
  );
  return RenderNode(
    widget: w,
    kind: 'Divider',
    size: boxSize,
    color: lineColor,
    thickness: t,
    children: [container],
  );
}

RenderNode _layoutVerticalDivider(
  Widget w,
  double? width,
  double? thickness,
  double? indent,
  double? endIndent,
  int? color,
  BorderRadius? radius,
  BuildContext ctx,
  BoxConstraints constraints,
) {
  final divW = width ?? 16.0;
  final t = thickness ?? (ctx.theme.useMaterial3 ? 1.0 : 0.0);
  final start = indent ?? 0.0;
  final end = endIndent ?? 0.0;
  final boxSize = constrainSize(constraints, Size(width: divW, height: constraints.maxHeight));
  final lineH = boxSize.height - start - end;
  final lineColor = color ?? ctx.theme.colorScheme.outlineVariant;
  final dec = BoxDecoration(
    border: Border(left: BorderSide(color: lineColor, width: t)),
    borderRadius: radius,
  );
  final line = RenderNode(
    widget: DecoratedBox(decoration: dec),
    kind: _kindDecoratedBox,
    offset: Offset(dx: (boxSize.width - t) * 0.5, dy: start),
    size: Size(width: t, height: lineH < 0.0 ? 0.0 : lineH),
    color: lineColor,
    thickness: t,
  );
  final container = RenderNode(
    widget: Container(
      width: t,
      margin: EdgeInsets(left: 0.0, top: start, right: 0.0, bottom: end),
      decoration: dec,
    ),
    kind: 'Container',
    size: boxSize,
    children: [line],
  );
  return RenderNode(
    widget: w,
    kind: 'VerticalDivider',
    size: boxSize,
    color: lineColor,
    thickness: t,
    children: [container],
  );
}

RenderNode _layoutScaffold(
  Widget w,
  Widget? appBar,
  Widget? body,
  Widget? fab,
  Widget? bottomNav,
  BuildContext ctx,
  BoxConstraints constraints,
) {
  final width = constraints.maxWidth;
  final height = constraints.maxHeight;
  final hasBar = _isPresent(appBar);
  final hasNav = _isPresent(bottomNav);
  final barH = hasBar ? 56.0 : 0.0;
  final navH = hasNav ? 56.0 : 0.0;
  final bodyH = height - barH - navH;
  final kids0 = hasBar ? [_layoutOptional(appBar, ctx, BoxConstraints.tight(Size(width: width, height: barH)))] : [];
  final bodyNode = _shiftNode(
    _layoutOptional(body, ctx, BoxConstraints.loose(Size(width: width, height: bodyH < 0.0 ? 0.0 : bodyH))),
    Offset(dx: 0.0, dy: barH),
  );
  final kids1 = listAppend(kids0, bodyNode);
  final kids2 = _isPresent(fab)
      ? listAppend(kids1, _shiftNode(_layoutOptional(fab, ctx, BoxConstraints.loose(Size(width: width, height: height))), Offset(dx: width - 72.0, dy: height - navH - 72.0)))
      : kids1;
  final kids3 = hasNav
      ? listAppend(kids2, _shiftNode(_layoutOptional(bottomNav, ctx, BoxConstraints.tight(Size(width: width, height: navH))), Offset(dx: 0.0, dy: height - navH)))
      : kids2;
  return RenderNode(
    widget: w,
    kind: 'Scaffold',
    size: Size(width: width, height: height),
    color: ctx.theme.colorScheme.surface,
    children: kids3,
  );
}

RenderNode _wrapChild(Widget w, String kind, RenderNode child) {
  return RenderNode(widget: w, kind: kind, size: child.size, children: [child]);
}

RenderNode _wrapMaterial(Widget w, MaterialProps mp, BuildContext ctx, BoxConstraints constraints) {
  final inner = _layoutOptional(mp.child, ctx, constraints);
  return RenderNode(
    widget: w,
    kind: 'Material',
    size: inner.size,
    color: mp.color ?? ctx.theme.colorScheme.surface,
    elevation: mp.elevation,
    children: [inner],
  );
}

/// Lay out any verbatim Flutter `Widget` under `ctx` and `constraints`.
RenderNode layoutWidget(Widget widget, BuildContext ctx, BoxConstraints constraints) {
  return switch (widget) {
    Stateless(typeName: final tn, build: final b) => _wrapChild(widget, tn, layoutWidget(b(ctx), ctx, constraints)),
    InheritedScope(typeName: final tn, data: _, child: final ch) => _wrapChild(widget, tn, layoutWidget(ch, ctx, constraints)),
    Builder(builder: final b) => _wrapChild(widget, 'Builder', layoutWidget(b(ctx), ctx, constraints)),
    Text(data: final d, style: final s, textDirection: _) => _layoutText(widget, d, s, constraints),
    SelectableText(data: final d, style: final s) => _layoutText(widget, d, s, constraints),
    Icon(icon: _, size: final sz, color: final c) => _layoutIcon(widget, sz, c, constraints),
    FadeTransition(opacity: _, child: final ch) => _layoutOptional(ch, ctx, constraints),
    Center(child: final ch) => _layoutCenter(widget, 'Center', ch, ctx, constraints),
    Align(alignment: _, child: final ch) => _layoutCenter(widget, 'Align', ch, ctx, constraints),
    Padding(padding: final p, child: final ch) => _layoutPadding(widget, p, ch, ctx, constraints),
    SizedBox(key: _, width: final w, height: final h, child: final ch) => _layoutSizedBox(widget, w, h, ch, ctx, constraints),
    Placeholder(color: final c, strokeWidth: _, fallbackWidth: final fw, fallbackHeight: final fh, child: _) => RenderNode(
      widget: widget,
      kind: 'Placeholder',
      size: constrainSize(constraints, Size(width: fw, height: fh)),
      color: c,
    ),
    ConstrainedBox(constraints: final c, child: final ch) => _wrapChild(widget, 'ConstrainedBox', _layoutOptional(ch, ctx, c)),
    Expanded(flex: _, child: final ch) => _wrapChild(widget, 'Expanded', layoutWidget(ch, ctx, constraints)),
    Container(color: final c, padding: final p, margin: _, width: final w, height: final h, decoration: final d, alignment: _, constraints: _, child: final ch) =>
      _layoutContainer(widget, 'Container', c, p, w, h, d, ch, ctx, constraints),
    DecoratedBox(decoration: final d, child: final ch) => _layoutContainer(widget, _kindDecoratedBox, d.color, null, null, null, d, ch, ctx, constraints),
    Directionality(textDirection: _, child: final ch) => _wrapChild(widget, 'Directionality', layoutWidget(ch, ctx, constraints)),
    SafeArea(child: final ch) => _wrapChild(widget, 'SafeArea', layoutWidget(ch, ctx, constraints)),
    SingleChildScrollView(child: final ch) => _wrapChild(widget, 'SingleChildScrollView', _layoutOptional(ch, ctx, constraints)),
    Column(mainAxisAlignment: _, mainAxisSize: _, crossAxisAlignment: _, textDirection: _, spacing: _, children: final cs) => _layoutFlex(widget, 'Column', cs, true, ctx, constraints),
    Row(mainAxisAlignment: _, mainAxisSize: _, crossAxisAlignment: _, textDirection: _, spacing: _, children: final cs) => _layoutFlex(widget, 'Row', cs, false, ctx, constraints),
    Flex(direction: final dir, mainAxisAlignment: _, mainAxisSize: _, crossAxisAlignment: _, textDirection: _, clipBehavior: _, spacing: _, children: final cs) =>
      _layoutFlex(widget, 'Flex', cs, dir == Axis.vertical, ctx, constraints),
    Flexible(flex: _, fit: _, child: final ch) => _wrapChild(widget, 'Flexible', layoutWidget(ch, ctx, constraints)),
    Stack(alignment: _, textDirection: _, fit: _, clipBehavior: _, children: final cs) => _layoutFlex(widget, 'Stack', cs, true, ctx, constraints),
    Positioned(left: _, top: _, right: _, bottom: _, width: _, height: _, child: final ch) => _wrapChild(widget, 'Positioned', layoutWidget(ch, ctx, constraints)),
    ColoredBox(color: final c, child: final ch) => _layoutContainer(widget, 'ColoredBox', c.value, null, null, null, null, ch, ctx, constraints),
    GestureDetector(onTap: _, child: final ch) => _wrapChild(widget, 'GestureDetector', _layoutOptional(ch, ctx, constraints)),
    ListView(children: final cs) => _layoutFlex(widget, 'ListView', cs, true, ctx, constraints),
    Card(color: final c, shadowColor: final sc, surfaceTintColor: final st, elevation: final e, shape: final sh, margin: final m, clipBehavior: final cb, variant: final v, child: final ch) =>
      _layoutCard(widget, c, sc, st, e, sh, m, cb, v, ch, ctx, constraints),
    Divider(height: final h, thickness: final t, indent: final ind, endIndent: final end, color: final c, radius: final r) =>
      _layoutDivider(widget, h, t, ind, end, c, r, ctx, constraints),
    VerticalDivider(width: final w, thickness: final t, indent: final ind, endIndent: final end, color: final c, radius: final r) =>
      _layoutVerticalDivider(widget, w, t, ind, end, c, r, ctx, constraints),
    ElevatedButton(onPressed: final op, child: final ch) => _layoutButton(widget, 'ElevatedButton', _isPresent(op), ch, ctx.theme.colorScheme.primary, ctx, constraints),
    TextButton(onPressed: final op, child: final ch) => _layoutButton(widget, 'TextButton', _isPresent(op), ch, Colors.transparent, ctx, constraints),
    CupertinoButton(child: final ch, onPressed: final op) => _layoutButton(widget, 'CupertinoButton', _isPresent(op), ch, Colors.transparent, ctx, constraints),
    FilledButton(onPressed: final op, child: final ch) => _layoutButton(widget, 'FilledButton', _isPresent(op), ch, ctx.theme.colorScheme.primary, ctx, constraints),
    OutlinedButton(onPressed: final op, child: final ch) => _layoutButton(widget, 'OutlinedButton', _isPresent(op), ch, Colors.transparent, ctx, constraints),
    IconButton(icon: final ic, onPressed: final op, tooltip: _, iconSize: _) => RenderNode(
      widget: widget,
      kind: 'IconButton',
      size: constrainSize(constraints, Size(width: 48.0, height: 48.0)),
      enabled: _isPresent(op),
      children: [layoutWidget(ic, ctx, BoxConstraints.loose(Size(width: 48.0, height: 48.0)))],
    ),
    FloatingActionButton(onPressed: final op, tooltip: _, child: final ch) => RenderNode(
      widget: widget,
      kind: 'FloatingActionButton',
      size: constrainSize(constraints, Size(width: 56.0, height: 56.0)),
      color: ctx.theme.colorScheme.primary,
      enabled: _isPresent(op),
      children: [_layoutOptional(ch, ctx, BoxConstraints.loose(Size(width: 56.0, height: 56.0)))],
    ),
    Checkbox(value: final v, onChanged: final oc, activeColor: final ac) => RenderNode(
      widget: widget,
      kind: 'Checkbox',
      size: constrainSize(constraints, Size(width: 48.0, height: 48.0)),
      color: ac ?? ctx.theme.colorScheme.primary,
      enabled: _isPresent(oc),
      checked: v,
    ),
    Switch(value: final v, onChanged: final oc, activeColor: final ac) => RenderNode(
      widget: widget,
      kind: 'Switch',
      size: constrainSize(constraints, Size(width: 52.0, height: 32.0)),
      color: ac ?? ctx.theme.colorScheme.primary,
      enabled: _isPresent(oc),
      checked: v,
    ),
    Chip(label: final lbl, backgroundColor: final bg, onDeleted: final od) => RenderNode(
      widget: widget,
      kind: 'Chip',
      size: constrainSize(constraints, Size(width: 96.0, height: 32.0)),
      color: bg ?? ctx.theme.colorScheme.surfaceContainerHighest,
      enabled: _isPresent(od),
      children: [layoutWidget(lbl, ctx, BoxConstraints.loose(Size(width: 96.0, height: 32.0)))],
    ),
    ListTile(leading: final ld, title: final t, subtitle: final sub, trailing: final tr, selected: final sel, enabled: final en, dense: final dn, onTap: final ot) => RenderNode(
      widget: widget,
      kind: 'ListTile',
      size: constrainSize(constraints, Size(width: constraints.maxWidth, height: dn ? 48.0 : (_isPresent(sub) ? 72.0 : 56.0))),
      color: sel ? ctx.theme.colorScheme.primary : Colors.transparent,
      enabled: en && _isPresent(ot),
      checked: sel,
      children: [
        _layoutOptional(ld, ctx, BoxConstraints.loose(Size(width: 48.0, height: 48.0))),
        _layoutOptional(t, ctx, BoxConstraints.loose(Size(width: constraints.maxWidth, height: 48.0))),
        _layoutOptional(sub, ctx, BoxConstraints.loose(Size(width: constraints.maxWidth, height: 24.0))),
        _layoutOptional(tr, ctx, BoxConstraints.loose(Size(width: 48.0, height: 48.0))),
      ],
    ),
    LinearProgressIndicator(value: final v, color: final c, backgroundColor: final bg, minHeight: final mh) =>
      _layoutLinearProgress(widget, v, c, bg, mh, ctx, constraints),
    CircularProgressIndicator(value: _, color: final c, backgroundColor: _) => RenderNode(
      widget: widget,
      kind: 'CircularProgressIndicator',
      size: constrainSize(constraints, Size(width: 36.0, height: 36.0)),
      color: c ?? ctx.theme.colorScheme.primary,
    ),
    TextField(controller: _, decoration: _, obscureText: _, onChanged: _) => RenderNode(
      widget: widget,
      kind: 'TextField',
      size: constrainSize(constraints, Size(width: constraints.maxWidth, height: 56.0)),
    ),
    Dialog(backgroundColor: _, elevation: _, shadowColor: _, surfaceTintColor: _, insetPadding: final pad, clipBehavior: _, shape: _, alignment: _, child: final ch) =>
      _layoutPadding(widget, pad ?? EdgeInsets.symmetric(horizontal: 40.0, vertical: 24.0), ch, ctx, constraints),
    SnackBar(content: final c, actionLabel: _, onAction: final oa) => RenderNode(
      widget: widget,
      kind: 'SnackBar',
      size: constrainSize(constraints, Size(width: constraints.maxWidth, height: 48.0)),
      color: 0xFF323232,
      enabled: _isPresent(oa),
      children: [layoutWidget(c, ctx, BoxConstraints.loose(Size(width: constraints.maxWidth, height: 48.0)))],
    ),
    AlertDialog(title: final t, content: final c, actions: final acts) => RenderNode(
      widget: widget,
      kind: 'AlertDialog',
      size: constrainSize(constraints, Size(width: 280.0, height: 180.0)),
      color: ctx.theme.colorScheme.surface,
      children: listAppend(listAppend([_layoutOptional(t, ctx, constraints)], _layoutOptional(c, ctx, constraints)), _layoutFlex(widget, 'Row', acts, false, ctx, constraints)),
    ),
    BottomNavigationBar(items: _, currentIndex: _, onTap: _, type: _) => RenderNode(
      widget: widget,
      kind: 'BottomNavigationBar',
      size: constrainSize(constraints, Size(width: constraints.maxWidth, height: 56.0)),
      color: ctx.theme.colorScheme.surface,
    ),
    Spacer(flex: _) => RenderNode(
      widget: widget,
      kind: 'Spacer',
      size: constrainSize(constraints, Size(width: 0.0, height: 0.0)),
    ),
    Drawer(child: final ch) => RenderNode(
      widget: widget,
      kind: 'Drawer',
      size: constrainSize(constraints, Size(width: 304.0, height: constraints.maxHeight)),
      color: ctx.theme.colorScheme.surface,
      children: [_layoutOptional(ch, ctx, BoxConstraints.loose(Size(width: 304.0, height: constraints.maxHeight)))],
    ),
    NavigationRail(destinations: _, selectedIndex: _, onDestinationSelected: _, leading: _, trailing: _, extended: final ext) => RenderNode(
      widget: widget,
      kind: 'NavigationRail',
      size: constrainSize(constraints, Size(width: ext ? 256.0 : 72.0, height: constraints.maxHeight)),
      color: ctx.theme.colorScheme.surface,
    ),
    Tab(text: _, icon: final ic) => RenderNode(
      widget: widget,
      kind: 'Tab',
      size: constrainSize(constraints, Size(width: 96.0, height: 48.0)),
      children: [_layoutOptional(ic, ctx, BoxConstraints.loose(Size(width: 48.0, height: 48.0)))],
    ),
    TabBar(tabs: final ts, currentIndex: _, onTap: _, controller: _) => _layoutFlex(widget, 'TabBar', ts, false, ctx, constraints),
    AppBar(
      key: _,
      leading: _,
      automaticallyImplyLeading: _,
      title: final t,
      actions: _,
      flexibleSpace: _,
      bottom: _,
      elevation: _,
      shadowColor: _,
      shape: _,
      backgroundColor: final bg,
      iconTheme: _,
      actionsIconTheme: _,
      primary: _,
      centerTitle: _,
      excludeHeaderSemantics: _,
      titleSpacing: _,
      toolbarOpacity: _,
      bottomOpacity: _,
      toolbarHeight: _,
      leadingWidth: _,
      toolbarTextStyle: _,
      titleTextStyle: _,
      systemOverlayStyle: _,
    ) => RenderNode(
      widget: widget,
      kind: 'AppBar',
      size: constrainSize(constraints, Size(width: constraints.maxWidth, height: 56.0)),
      color: bg ?? ctx.theme.colorScheme.primary,
      children: [_shiftNode(_layoutOptional(t, ctx, BoxConstraints.loose(Size(width: constraints.maxWidth - 32.0, height: 56.0))), Offset(dx: 16.0, dy: 16.0))],
    ),
    Scaffold(
      key: _,
      appBar: final ab,
      body: final b,
      floatingActionButton: final f,
      bottomNavigationBar: final bn,
      drawer: _,
      endDrawer: _,
      bottomSheet: _,
      backgroundColor: _,
      resizeToAvoidBottomInset: _,
      primary: _,
      extendBody: _,
      extendBodyBehindAppBar: _,
      drawerScrimColor: _,
      drawerEdgeDragWidth: _,
      drawerEnableOpenDragGesture: _,
      endDrawerEnableOpenDragGesture: _,
      persistentFooterButtons: _,
      floatingActionButtonLocation: _,
      floatingActionButtonAnimator: _,
      drawerDragStartBehavior: _,
    ) =>
      _layoutScaffold(widget, ab, b, f, bn, ctx, constraints),
    HeroControllerScope(controller: _, child: final ch) => _wrapChild(widget, 'HeroControllerScope', layoutWidget(ch, ctx, constraints)),
    PopScope(canPop: _, child: final ch) => _wrapChild(widget, 'PopScope', layoutWidget(ch, ctx, constraints)),
    Semantics(container: _, explicitChildNodes: _, scopesRoute: _, link: _, child: final ch) => _layoutOptional(ch, ctx, constraints),
    TickerMode(enabled: _, child: final ch) => _wrapChild(widget, 'TickerMode', layoutWidget(ch, ctx, constraints)),
    Offstage(offstage: final off, child: final ch) => off ? _emptyNode(constraints) : _layoutOptional(ch, ctx, constraints),
    IndexedStack(index: final idx, children: final chs) => switch (idx) {
      Success(value: final i) => switch (listGet(chs, i)) {
        Success(value: final shown) => layoutWidget(shown, ctx, constraints),
        Error(message: _) => _emptyNode(constraints),
      },
      Error(message: _) => _emptyNode(constraints),
    },
    MaterialApp(title: _, theme: final th, home: final h, routerConfig: _) => RenderNode(
      widget: widget,
      kind: 'MaterialApp',
      size: Size(width: constraints.maxWidth, height: constraints.maxHeight),
      children: [_layoutOptional(h, Element(th ?? ctx.theme, ctx.viewportSize), constraints)],
    ),
    _ => switch (unwrapMaterial(widget)) {
      Success(value: final mp) => _wrapMaterial(widget, mp, ctx, constraints),
      Error(message: _) => _emptyNode(constraints),
    },
  };
}

RenderNode _layoutLinearProgress(
  Widget widget,
  double? value,
  int? color,
  int? backgroundColor,
  double? minHeight,
  BuildContext ctx,
  BoxConstraints constraints,
) {
  final h = minHeight ?? 4.0;
  final w = constraints.maxWidth;
  final barColor = color ?? ctx.theme.colorScheme.primary;
  final bgColor = backgroundColor ?? ctx.theme.colorScheme.surfaceContainerHighest;
  final clamped = switch (value) {
    Success(value: final v) => v < 0.0 ? 0.0 : (v > 1.0 ? 1.0 : v),
    Error(message: _) => 0.5,
  };
  final bar = RenderNode(
    widget: widget,
    kind: 'ProgressBar',
    size: Size(width: w * clamped, height: h),
    color: barColor,
  );
  return RenderNode(
    widget: widget,
    kind: 'LinearProgressIndicator',
    size: constrainSize(constraints, Size(width: w, height: h)),
    color: bgColor,
    children: [bar],
  );
}

/// Paint a `RenderNode` tree into a flat list of `DrawOp` canvas commands.
List<DrawOp> paintRenderTree(RenderNode root) => _paintNode(root, 0.0, 0.0, []);

List<DrawOp> _paintNode(RenderNode node, double ox, double oy, List<DrawOp> acc) {
  final x = ox + node.offset.dx;
  final y = oy + node.offset.dy;
  // A Text node's colour is its glyph colour, never a background.
  final afterBg = node.color != Colors.transparent && node.kind != 'Text'
      ? listAppend(acc, DrawRect(x: x, y: y, width: node.size.width, height: node.size.height, color: node.color))
      : acc;
  final afterText = switch (node.widget) {
    Text(data: final d, style: _, textDirection: _) => length(d) > 0
        ? listAppend(afterBg, DrawText(x: x, y: y, text: d, fontSize: node.fontSize, color: node.color))
        : afterBg,
    _ => afterBg,
  };
  return foldList(node.children, afterText, (ops, child) => _paintNode(child, x, y, ops));
}

/// Hand each `DrawOp` to the host canvas's primitive builder in paint order
/// (the `dart:ui` `Canvas` sink). The last argument is the paint-order depth.
List<T> mapDrawOps<T>(
  List<DrawOp> ops,
  T Function(double, double, double, double, int, int) onRect,
  T Function(double, double, double, int, int) onCircle,
  T Function(String, double, double, double, int, int) onText,
) {
  return foldList(ops, <T>[], (shapes, op) {
    final depth = listLength(shapes);
    return listAppend(shapes, switch (op) {
      DrawRect(x: final x, y: final y, width: final w, height: final h, color: final c) =>
        onRect(x, y, w, h, c, depth),
      DrawCircle(cx: final cx, cy: final cy, radius: final r, color: final c) =>
        onCircle(cx, cy, r, c, depth),
      DrawText(x: final x, y: final y, text: final t, fontSize: final sz, color: final c) =>
        onText(t, x, y, sz, c, depth),
    });
  });
}
