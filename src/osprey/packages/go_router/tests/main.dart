// osprey: flavor=dart

import 'package:go_router/path_utils.dart';
import 'package:go_router/go_router.dart';

/// E2E test suite for `@osprey/go_router` covering upstream `path_utils` and
/// the full Bookstore route hierarchy (`/sign-in`, `/books/popular`,
/// `/books/popular/book/:bookId`, `/books/new`, `/books/all`, `/authors`,
/// `/authors/author/:authorId`, `/settings`).

const String _popularPath = '/books/popular';
const String _bookDetailSegment = 'book/:bookId';

GoRouter _bookstoreRouter() {
  return GoRouter(
    initialLocation: _popularPath,
    routes: [
      ShellRoute(
        routes: [
          ShellRoute(
            routes: [
              GoRoute(
                path: _popularPath,
                routes: [GoRoute(path: _bookDetailSegment)],
              ),
              GoRoute(
                path: '/books/new',
                routes: [GoRoute(path: _bookDetailSegment)],
              ),
              GoRoute(
                path: '/books/all',
                routes: [GoRoute(path: _bookDetailSegment)],
              ),
            ],
          ),
          GoRoute(
            path: '/authors',
            routes: [GoRoute(path: 'author/:authorId')],
          ),
          GoRoute(path: '/settings'),
        ],
      ),
      GoRoute(path: '/sign-in'),
    ],
  );
}

String _paramOr(Map<String, String> params, String key) {
  return switch (mapGet(params, key)) {
    Success(value: final v) => v,
    Failure(error: _) => '<missing>',
  };
}

void main() {
  final joined = concatenatePaths(_popularPath, _bookDetailSegment);
  final filled = patternToPath('/books/popular/book/:bookId', {'bookId': '42'});
  final r0 = _bookstoreRouter();
  final r1 = r0.go('/sign-in');
  final r2 = r1.go(_popularPath).push('/books/popular/book/1').push('/authors/author/7');
  final resolvedBook = switch (r2.stateFor('/books/popular/book/1')) {
    Success(value: final s) => '${s.fullPath}:${_paramOr(s.pathParameters, 'bookId')}',
    Failure(error: final e) => 'ERR:$e',
  };
  final resolvedAuthor = switch (r2.stateFor('/authors/author/7')) {
    Success(value: final s) => '${s.fullPath}:${_paramOr(s.pathParameters, 'authorId')}',
    Failure(error: final e) => 'ERR:$e',
  };
  final missing = switch (r2.resolve('/does-not-exist')) {
    Success(value: _) => 'UNEXPECTED',
    Failure(error: _) => '404',
  };
  final popped = switch (r2.pop()) {
    Success(value: final next) => next.currentLocation(),
    Failure(error: final e) => 'ERR:$e',
  };
  print('joined=$joined filled=$filled cur=${r2.currentLocation()} book=$resolvedBook author=$resolvedAuthor missing=$missing popped=$popped');
}
