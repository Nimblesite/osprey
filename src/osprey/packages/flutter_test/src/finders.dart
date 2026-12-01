// osprey: namespace=flutter_test
// osprey: module=Finders

import 'package:flutter/painting.dart';
import 'package:flutter/rendering.dart';

/// A query over the laid-out Flutter render tree.
sealed class Finder {}

class FindText extends Finder {
  final String text;
  const FindText(this.text);
}

class FindTextContaining extends Finder {
  final String substring;
  const FindTextContaining(this.substring);
}

class FindByKind extends Finder {
  final String kind;
  const FindByKind(this.kind);
}

class FindByTooltip extends Finder {
  final String tooltip;
  const FindByTooltip(this.tooltip);
}

class FindByIcon extends Finder {
  final String iconName;
  const FindByIcon(this.iconName);
}

class FindAt extends Finder {
  final Offset point;
  const FindAt(this.point);
}

class FindFirst extends Finder {
  final Finder finder;
  const FindFirst(this.finder);
}

class FindLast extends Finder {
  final Finder finder;
  const FindLast(this.finder);
}

class FindDescendant extends Finder {
  final Finder ancestor;
  final Finder descendant;
  const FindDescendant(this.ancestor, this.descendant);
}

Finder findText(String text) => FindText(text: text);
Finder findTextContaining(String substring) => FindTextContaining(substring: substring);
Finder findByKind(String kind) => FindByKind(kind: kind);
Finder findByType(String kind) => FindByKind(kind: kind);
Finder findByTooltip(String tooltip) => FindByTooltip(tooltip: tooltip);
Finder findByIcon(String iconName) => FindByIcon(iconName: iconName);
Finder findAt(Offset point) => FindAt(point: point);
Finder findFirst(Finder finder) => FindFirst(finder: finder);
Finder findLast(Finder finder) => FindLast(finder: finder);

Finder findDescendant(Finder ancestor, Finder descendant) =>
    FindDescendant(ancestor: ancestor, descendant: descendant);

/// A render node together with its exact absolute screen origin.
class PlacedNode {
  final RenderNode node;
  final double absX;
  final double absY;
  const PlacedNode(this.node, this.absX, this.absY);
}

class _Entry {
  final int index;
  final PlacedNode placed;
  final List<int> ancestors;
  const _Entry(this.index, this.placed, this.ancestors);
}

List<_Entry> _collectEntries(
  RenderNode node,
  double originX,
  double originY,
  List<int> ancestors,
  List<_Entry> entries,
) {
  final index = length(entries);
  final x = originX + node.boxOffset.dx;
  final y = originY + node.boxOffset.dy;
  final placed = PlacedNode(node: node, absX: x, absY: y);
  final withSelf = listAppend(entries, _Entry(index: index, placed: placed, ancestors: ancestors));
  final childAncestors = listAppend(ancestors, index);
  return foldList(node.children, withSelf, (acc, child) {
    return _collectEntries(child, x, y, childAncestors, acc);
  });
}

List<_Entry> _entries(RenderNode root) => _collectEntries(root, 0.0, 0.0, [], []);

bool _isInside(PlacedNode placed, Offset point) {
  return point.dx >= placed.absX &&
      point.dx <= placed.absX + placed.node.boxSize.width &&
      point.dy >= placed.absY &&
      point.dy <= placed.absY + placed.node.boxSize.height;
}

bool _isTextBearing(String kind) {
  return kind == 'Text' ||
      kind == 'ElevatedButton' ||
      kind == 'TextButton' ||
      kind == 'OutlinedButton' ||
      kind == 'Chip' ||
      kind == 'SnackBarAction' ||
      kind == 'BottomNavigationBarItem';
}

bool _matchesBasic(_Entry entry, Finder finder) {
  final node = entry.placed.node;
  return switch (finder) {
    FindText(text: final text) => _isTextBearing(node.kind) && node.label == text,
    FindTextContaining(substring: final part) =>
      _isTextBearing(node.kind) && contains(node.label, part),
    FindByKind(kind: final kind) => node.kind == kind,
    FindByTooltip(tooltip: final tooltip) =>
      (node.kind == 'FloatingActionButton' || node.kind == 'IconButton') && node.label == tooltip,
    FindByIcon(iconName: final name) =>
      node.kind == 'Icon' && (node.label == name || (name == 'add' && node.label == '+')),
    FindAt(point: final point) => _isInside(entry.placed, point),
    FindFirst(finder: _) => false,
    FindLast(finder: _) => false,
    FindDescendant(ancestor: _, descendant: _) => false,
  };
}

List<int> _select(List<_Entry> entries, Finder finder) {
  return switch (finder) {
    FindFirst(finder: final inner) => _firstIndex(_select(entries, inner)),
    FindLast(finder: final inner) => _lastIndex(_select(entries, inner)),
    FindDescendant(ancestor: final ancestor, descendant: final descendant) =>
      _selectDescendants(entries, ancestor, descendant),
    _ => mapList(filterList(entries, (entry) => _matchesBasic(entry, finder)), (entry) => entry.index),
  };
}

List<int> _firstIndex(List<int> indices) {
  return switch (listGet(indices, 0)) {
    Success(value: final index) => [index],
    Error(message: _) => [],
  };
}

List<int> _lastIndex(List<int> indices) {
  final last = satSub(length(indices), 1);
  return switch (listGet(indices, last)) {
    Success(value: final index) => [index],
    Error(message: _) => [],
  };
}

bool _containsInt(List<int> values, int expected) {
  return foldList(values, false, (found, value) => found || value == expected);
}

List<int> _selectDescendants(List<_Entry> entries, Finder ancestor, Finder descendant) {
  final ancestorIndices = _select(entries, ancestor);
  final descendantIndices = _select(entries, descendant);
  final matches = filterList(entries, (entry) {
    final belowAncestor = foldList(entry.ancestors, false, (found, index) {
      return found || _containsInt(ancestorIndices, index);
    });
    return belowAncestor && _containsInt(descendantIndices, entry.index);
  });
  return mapList(matches, (entry) => entry.index);
}

/// Return all matches in depth-first order with absolute screen coordinates.
List<PlacedNode> findPlacedNodes(RenderNode root, Finder finder) {
  final entries = _entries(root);
  final selected = _select(entries, finder);
  final matches = filterList(entries, (entry) => _containsInt(selected, entry.index));
  return mapList(matches, (entry) => entry.placed);
}

/// Return only the render nodes for callers that do not need geometry.
List<RenderNode> findNodes(RenderNode root, Finder finder) {
  return mapList(findPlacedNodes(root, finder), (placed) => placed.node);
}
