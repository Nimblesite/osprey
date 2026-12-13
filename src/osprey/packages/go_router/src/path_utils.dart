// Copyright 2013 The Flutter Authors. All rights reserved.
// Use of this source code is governed by a BSD-style license that can be found in the LICENSES/ directory.
// Osprey port; modifications Copyright (c) 2026 NIMBLESITE PTY LTD, Australia, MIT (see LICENSE).
// osprey: namespace=go_router
// osprey: module=PathUtils

/// Path matching, concatenation, and parameter extraction ported from
/// `go_router-16.3.0/lib/src/path_utils.dart` (BSD-3-Clause).

/// Split a path on `/` and drop empty segments.
List<String> _nonEmptySegments(String path) {
  final parts = switch (split(path, '/')) {
    Success(value: final segs) => segs,
    Failure(error: _) => [],
  };
  return filterList(parts, (segment) => length(segment) > 0);
}

/// Join non-empty segments with a leading `/`.
String _joinSegments(List<String> segments) {
  if (length(segments) == 0) {
    return '/';
  }
  return foldList(segments, '', (acc, seg) => '$acc/$seg');
}

/// Concatenates two paths, matching `go_router`'s `concatenatePaths`.
///
/// e.g. `concatenatePaths('/a', '/c/d') == '/a/c/d'`,
///      `concatenatePaths('/books/popular', 'book/:bookId') == '/books/popular/book/:bookId'`.
String concatenatePaths(String parentPath, String childPath) {
  final parentSegs = _nonEmptySegments(parentPath);
  final childSegs = _nonEmptySegments(childPath);
  final combined = foldList(childSegs, parentSegs, (acc, seg) => listAppend(acc, seg));
  return _joinSegments(combined);
}

/// Normalizes a location string, matching `go_router`'s `canonicalUri`.
/// Returns `Error` on empty location (Osprey never panics, [FAILURE-EXPLICIT]).
Result<String, String> canonicalUri(String loc) {
  if (length(loc) == 0) {
    return Failure(error: 'Location cannot be empty.');
  }
  final segments = _nonEmptySegments(loc);
  return Success(value: _joinSegments(segments));
}

/// Result of matching a route `pattern` against a concrete `location`.
class PathMatch {
  final bool matched;
  final String matchedLocation;
  final Map<String, String> pathParameters;
  const PathMatch({
    required this.matched,
    required this.matchedLocation,
    required this.pathParameters,
  });
}

PathMatch _noMatch() => PathMatch(matched: false, matchedLocation: '', pathParameters: {});

PathMatch _matchAt(
  List<String> patSegs,
  List<String> locSegs,
  int index,
  Map<String, String> params,
  List<String> matchedSegs,
) {
  return switch (listGet(patSegs, index)) {
    Failure(error: _) => PathMatch(
      matched: true,
      matchedLocation: _joinSegments(matchedSegs),
      pathParameters: params,
    ),
    Success(value: final pat) => switch (listGet(locSegs, index)) {
      Failure(error: _) => _noMatch(),
      Success(value: final seg) => _matchSegment(patSegs, locSegs, index, pat, seg, params, matchedSegs),
    },
  };
}

PathMatch _matchSegment(
  List<String> patSegs,
  List<String> locSegs,
  int index,
  String pat,
  String seg,
  Map<String, String> params,
  List<String> matchedSegs,
) {
  if (startsWith(pat, ':')) {
    final paramName = switch (substring(pat, 1, length(pat))) {
      Success(value: final name) => name,
      Failure(error: _) => pat,
    };
    final nextParams = mapSet(params, paramName, seg);
    return _matchAt(patSegs, locSegs, satAdd(index, 1), nextParams, listAppend(matchedSegs, seg));
  }
  if (pat == seg) {
    return _matchAt(patSegs, locSegs, satAdd(index, 1), params, listAppend(matchedSegs, seg));
  }
  return _noMatch();
}

/// Match `pattern` (e.g. `/books/popular/book/:bookId`) against `location`
/// (e.g. `/books/popular/book/1`). When `exact` is true, segment counts must match.
PathMatch matchRoutePattern(String pattern, String location, bool exact) {
  final patSegs = _nonEmptySegments(pattern);
  final locSegs = _nonEmptySegments(location);
  if (exact && length(patSegs) != length(locSegs)) {
    return _noMatch();
  }
  if (length(locSegs) < length(patSegs)) {
    return _noMatch();
  }
  return _matchAt(patSegs, locSegs, 0, {}, []);
}

/// Reconstruct a concrete path from `pattern` and `pathParameters`,
/// matching `go_router`'s `patternToPath`.
String patternToPath(String pattern, Map<String, String> pathParameters) {
  final segs = _nonEmptySegments(pattern);
  final filled = mapList(segs, (seg) {
    if (startsWith(seg, ':')) {
      final key = switch (substring(seg, 1, length(seg))) {
        Success(value: final name) => name,
        Failure(error: _) => seg,
      };
      return switch (mapGet(pathParameters, key)) {
        Success(value: final val) => val,
        Failure(error: _) => seg,
      };
    }
    return seg;
  });
  return _joinSegments(filled);
}
