# osprey: flavor=python
# osprey: namespace=fastapi
# osprey: module=Paths
"""Ordered path matching and greedy captures. [FASTAPI-HTTP-PARAMETERS]"""
from fastapi import Results as B
__all__ = ['bind', 'matches']

NO_MATCH = 'Path does not match'
"""The refusal of a path that leaves segments over or contradicts the pattern."""

def name_of(segment):
    return B.mapped(mapError(checkedSub(len(segment), 2), lambda e: toString(e)), lambda size: take(drop(segment, 1), size))


def parameter(segment):
    return startsWith(segment, '{') and endsWith(segment, '}')

def greedy(segment):
    return parameter(segment) and endsWith(segment, ':path}')

def bind(pattern, path):
    """Match a route pattern to a decoded path and return its named captures.

    # Examples
    ```osprey
    from fastapi import Paths

    def capture(pattern, path, name):
        match Paths.bind(pattern, path):
            case Success(value=params):
                return toString(mapGet(params, name))
            case Failure:
                return "no match"

    print(f"[{capture('/users/{id}', '/users/42', 'id')}] [{capture('/users/{id}', '/posts/9', 'id')}] [{capture('/static/{path:path}', '/static/a/b.js', 'path')}]")
    ```
    ```output
    [Success(42)] [no match] [Success(a/b.js)]
    ```
    """
    return andThen(split(pattern, '/'), lambda patterns: andThen(split(path, '/'), lambda segments: walk(patterns, segments, {})))

def walk(patterns, segments, params):
    match patterns:
        case []:
            return Success(value=params) if len(segments) == 0 else Failure(error=NO_MATCH)
        case [head, *tail]:
            if greedy(head) and len(tail) == 0 and (len(segments) > 0):
                return andThen(name_of(head), lambda name: B.mapped(indexOf(name, ':'), lambda index: mapSet(params, take(name, index), join(segments, '/'))))
            else:
                return segment(head, tail, segments, params)

def segment(pattern, patterns, segments, params):
    match segments:
        case []:
            return Failure(error=NO_MATCH)
        case [head, *tail]:
            if parameter(pattern):
                return andThen(name_of(pattern), lambda name: walk(patterns, tail, mapSet(params, name, head))) if head != '' else Failure(error='Empty path segment')
            else:
                return walk(patterns, tail, params) if pattern == head else Failure(error=NO_MATCH)

def matches(pattern, path):
    """Whether the pattern matches the complete decoded path.

    # Examples
    ```osprey
    from fastapi import Paths
    print(f"[{Paths.matches('/users/{id}', '/users/42')}] [{Paths.matches('/users/{id}', '/users/42/posts')}] [{Paths.matches('/static/{path:path}', '/static/a/b.js')}]")
    ```
    ```output
    [true] [false] [true]
    ```
    """
    match bind(pattern, path):
        case Success():
            return True
        case Failure:
            return False
