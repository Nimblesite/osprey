// Copyright 2014 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).
// osprey: namespace=flutter_test
// osprey: module=Finders

import 'package:flutter/painting.dart';
import 'package:flutter/rendering.dart';
import 'package:flutter/widgets.dart';

/// Verbatim Flutter `Finder` and `CommonFinders` (`find.*`) matching directly
/// against each element's `RenderNode.widget`, mirroring
/// `packages/flutter_test/lib/src/finders.dart`.

/// A query over the laid-out Flutter element/render tree.
sealed class Finder {
  Finder get first => FindFirst(finder: this);
  Finder get last => FindLast(finder: this);
  Finder at(int index) => FindAtIndex(finder: this, index: index);
}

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
  final IconData icon;
  const FindByIcon(this.icon);
}

class FindAt extends Finder {
  final Offset point;
  const FindAt(this.point);
}

class FindAtIndex extends Finder {
  final Finder finder;
  final int index;
  const FindAtIndex(this.finder, this.index);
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
  final Finder of;
  final Finder matching;
  const FindDescendant(this.of, this.matching);
}

class FindAncestor extends Finder {
  final Finder of;
  final Finder matching;
  const FindAncestor(this.of, this.matching);
}

/// Verbatim Flutter `CommonFinders` class, instantiated once as `find`,
/// matching `packages/flutter_test/lib/src/finders.dart`.
class CommonFinders {
  final int _unused;
  const CommonFinders(this._unused);

  Finder text(String text) => FindText(text: text);
  Finder textContaining(String pattern) => FindTextContaining(substring: pattern);
  Finder byType(String typeName) => FindByKind(kind: typeName);
  Finder byIcon(IconData icon) => FindByIcon(icon: icon);
  Finder byTooltip(String message) => FindByTooltip(tooltip: message);
  Finder descendant({required Finder of, required Finder matching}) =>
      FindDescendant(of: of, matching: matching);
  Finder ancestor({required Finder of, required Finder matching}) =>
      FindAncestor(of: of, matching: matching);
  Finder widgetWithText(String widgetType, String text) =>
      FindAncestor(of: FindText(text: text), matching: FindByKind(kind: widgetType));
  Finder widgetWithIcon(String widgetType, IconData icon) =>
      FindAncestor(of: FindByIcon(icon: icon), matching: FindByKind(kind: widgetType));
}

/// Top-level `find` instance, matching Flutter's `const CommonFinders find`.
final CommonFinders find = CommonFinders(0);

/// A render node together with its exact absolute screen origin.
class PlacedNode {
  final RenderNode node;
  final double absX;
  final double absY;
  const PlacedNode(this.node, this.absX, this.absY);
}

class _Entry {
  final int nodeIndex;
  final PlacedNode placed;
  final List<int> ancestors;
  const _Entry(this.nodeIndex, this.placed, this.ancestors);
}

List<_Entry> _collectEntries(
  RenderNode node,
  double originX,
  double originY,
  List<int> ancestors,
  List<_Entry> entries,
) {
  final index = length(entries);
  final x = originX + node.offset.dx;
  final y = originY + node.offset.dy;
  final placed = PlacedNode(node: node, absX: x, absY: y);
  final withSelf = listAppend(entries, _Entry(nodeIndex: index, placed: placed, ancestors: ancestors));
  final childAncestors = listAppend(ancestors, index);
  return foldList(node.children, withSelf, (acc, child) {
    return _collectEntries(child, x, y, childAncestors, acc);
  });
}

List<_Entry> _entries(RenderNode root) => _collectEntries(root, 0.0, 0.0, [], []);

bool _isInside(PlacedNode placed, Offset point) {
  return point.dx >= placed.absX &&
      point.dx <= placed.absX + placed.node.size.width &&
      point.dy >= placed.absY &&
      point.dy <= placed.absY + placed.node.size.height;
}

/// Mirrors Flutter's `_MatchTextFinder` matching `Text.data` directly on `candidate.widget`.
bool _matchesTextExact(RenderNode candidate, String expected) =>
    switch (candidate.widget) {
      Text(data: final data, style: _, textDirection: _) => data == expected,
      _ => false,
    };

/// Mirrors Flutter's `find.textContaining` matching `Text.data` directly on `candidate.widget`.
bool _matchesTextContains(RenderNode candidate, String part) =>
    switch (candidate.widget) {
      Text(data: final data, style: _, textDirection: _) => contains(data, part),
      _ => false,
    };

/// Mirrors Flutter's `_IconWidgetFinder` matching `Icon.icon` directly on `candidate.widget`.
bool _matchesIcon(RenderNode candidate, IconData expected) =>
    switch (candidate.widget) {
      Icon(icon: final ic, size: _, color: _) => ic.codePoint == expected.codePoint,
      _ => false,
    };

bool _matchesString(String? value, String expected) => switch (value) {
  Success(value: final text) => text == expected,
  Error(message: _) => false,
};

/// Mirrors Flutter's `_TooltipWidgetFinder` matching tooltip widgets on `candidate.widget`.
bool _matchesTooltip(RenderNode candidate, String expected) =>
    switch (candidate.widget) {
      FloatingActionButton(onPressed: _, tooltip: final tip, child: _) =>
        _matchesString(tip, expected),
      IconButton(icon: _, onPressed: _, tooltip: final tip, iconSize: _) =>
        _matchesString(tip, expected),
      _ => false,
    };

bool _matchesBasic(_Entry entry, Finder finder) {
  final node = entry.placed.node;
  return switch (finder) {
    FindText(text: final text) => _matchesTextExact(node, text),
    FindTextContaining(substring: final part) => _matchesTextContains(node, part),
    FindByKind(kind: final kind) => node.kind == kind,
    FindByTooltip(tooltip: final tooltip) => _matchesTooltip(node, tooltip),
    FindByIcon(icon: final icon) => _matchesIcon(node, icon),
    FindAt(point: final point) => _isInside(entry.placed, point),
    FindAtIndex(finder: _, index: _) => false,
    FindFirst(finder: _) => false,
    FindLast(finder: _) => false,
    FindDescendant(of: _, matching: _) => false,
    FindAncestor(of: _, matching: _) => false,
  };
}

List<int> _select(List<_Entry> entries, Finder finder) {
  return switch (finder) {
    FindFirst(finder: final inner) => _atIndex(_select(entries, inner), 0),
    FindLast(finder: final inner) => _lastIndex(_select(entries, inner)),
    FindAtIndex(finder: final inner, index: final i) => _atIndex(_select(entries, inner), i),
    FindDescendant(of: final ancestor, matching: final descendant) =>
      _selectDescendants(entries, ancestor, descendant),
    FindAncestor(of: final descendant, matching: final ancestor) =>
      _selectAncestors(entries, descendant, ancestor),
    _ => mapList(filterList(entries, (entry) => _matchesBasic(entry, finder)), (entry) => entry.nodeIndex),
  };
}

List<int> _atIndex(List<int> indices, int i) {
  return switch (listGet(indices, i)) {
    Success(value: final index) => [index],
    Error(message: _) => [],
  };
}

List<int> _lastIndex(List<int> indices) {
  return _atIndex(indices, satSub(length(indices), 1));
}

bool _containsInt(List<int> values, int expected) {
  return foldList(values, false, (found, value) => found || value == expected);
}

List<int> _selectDescendants(List<_Entry> entries, Finder ancestor, Finder descendant) {
  final ancestorIndices = _select(entries, ancestor);
  final descendantIndices = _select(entries, descendant);
  final matches = filterList(entries, (entry) {
    final below = foldList(entry.ancestors, false, (found, idx) => found || _containsInt(ancestorIndices, idx));
    return below && _containsInt(descendantIndices, entry.nodeIndex);
  });
  return mapList(matches, (entry) => entry.nodeIndex);
}

List<int> _selectAncestors(List<_Entry> entries, Finder descendant, Finder ancestor) {
  final descIndices = _select(entries, descendant);
  final ancIndices = _select(entries, ancestor);
  final descEntries = filterList(entries, (entry) => _containsInt(descIndices, entry.nodeIndex));
  final matches = filterList(entries, (entry) {
    final isAnc = _containsInt(ancIndices, entry.nodeIndex);
    final aboveDesc = foldList(descEntries, false, (found, d) => found || _containsInt(d.ancestors, entry.nodeIndex));
    return isAnc && aboveDesc;
  });
  return mapList(matches, (entry) => entry.nodeIndex);
}

/// Evaluate `finder` against `root` and return all matched `PlacedNode`s.
List<PlacedNode> findPlacedNodes(RenderNode root, Finder finder) {
  final all = _entries(root);
  final selected = _select(all, finder);
  return foldList(selected, [], (acc, idx) {
    return switch (listGet(all, idx)) {
      Success(value: final entry) => listAppend(acc, entry.placed),
      Error(message: _) => acc,
    };
  });
}

/// Evaluate `finder` against `root` and return all matched `RenderNode`s.
List<RenderNode> findNodes(RenderNode root, Finder finder) {
  return mapList(findPlacedNodes(root, finder), (placed) => placed.node);
}
