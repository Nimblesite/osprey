# osprey: flavor=python
# osprey: namespace=fastapi
# osprey: module=Routing
"""Ordered immutable routes and path capture. [FASTAPI-HTTP-ROUTING]"""
from typing import Callable
from fastapi import Models as M
from fastapi import Responses as R
from fastapi import Errors as E
from fastapi import Paths
from fastapi import Urls
from fastapi import Results as B
from fastapi import Params

__all__ = ["route", "path_of", "dispatch", "include_router"]


def route(method, path, handler: Callable[[M.Request], M.Response]):
    """Register a typed request handler for a method and route pattern.

    # Examples
    ```osprey
    from fastapi import Routing
    from fastapi import Responses
    route = Routing.route("GET", "/health", lambda request: Responses.not_found())
    print(f"[{route.method}] [{route.path}]")
    ```
    ```output
    [GET] [/health]
    ```
    """
    return M.Route(method=method, path=path, handler=handler)


def path_of(url):
    """The raw URL path without its query string.

    # Examples
    ```osprey
    from fastapi import Routing
    from fastapi import Responses
    print(f"[{Routing.path_of('/items?tag=a')}] [{Routing.path_of('/plain')}]")
    ```
    ```output
    [/items] [/plain]
    ```
    """
    return Urls.path_of(url)


def include_router(routes, prefix: str, children):
    """Append child routes under a prefix while preserving their declaration order.

    # Examples
    ```osprey
    from fastapi import Routing
    from fastapi import Responses
    children = [Routing.route("GET", "/users", lambda request: Responses.not_found()), Routing.route("GET", "/items", lambda request: Responses.not_found())]
    mounted = Routing.include_router([], "/api", children)
    print(f"[{len(mounted)}] [{toString(mapList(mounted, lambda route: route.path))}]")
    ```
    ```output
    [2] [["/api/users", "/api/items"]]
    ```
    """
    return listConcat(routes, mapList(children, lambda child: route(child.method, prefix + child.path, child.handler)))


def dispatch(routes, request):
    """Decode the URL, select an ordered route and invoke its typed handler.

    # Examples
    ```osprey
    from fastapi import Routing
    from fastapi import Responses
    from fastapi import Responses as R
    from fastapi import Models as M

    def health(_request):
        return R.json_response(200, '{"status":"ok"}', "")

    routes = [Routing.route("GET", "/health", health)]

    def verdict(method, url):
        reply = Routing.dispatch(routes, M.Request(method=method, url=url, headers="", body="", path_params={}))
        return f"{reply.status_code} {reply.content}"

    print(f"[{verdict('GET', '/health?q=1')}] [{verdict('GET', '/missing')}] [{verdict('POST', '/health')}]")
    ```
    ```output
    [200 {"status":"ok"}] [404 {"detail":"Not Found"}] [405 {"detail":"Method Not Allowed"}]
    ```
    """
    match Urls.decode(path_of(request.url), False):
        case Success(value=path):
            return select(routes, request, path)
        case Failure(error=message):
            return E.exception_response(E.exception(400, message, ""))


def select(routes, request, path):
    exact = foldList(routes, [], lambda matches, candidate: append_match(matches, candidate, path))
    selected = filterList(exact, lambda candidate: candidate.first.method == request.method)
    match listGet(selected, 0):
        case Success(value=matched):
            return matched.first.handler(M.Request(method=request.method, url=request.url, headers=request.headers, body=request.body, path_params=matched.second))
        case Failure:
            return unmatched(routes, mapList(exact, lambda matched: matched.first), path, request)


def append_match(matches, candidate, path):
    """Keep captures from the successful match; dispatch never parses the path twice."""
    match Paths.bind(candidate.path, path):
        case Success(value=params):
            return listConcat(matches, [M.Pair(first=candidate, second=params)])
        case Failure:
            return matches



def unmatched(routes, exact, path, request):
    match listGet(exact, 0):
        case Success(value=candidate):
            return R.method_not_allowed(candidate.method)
        case Failure:
            alternates = filterList(routes, lambda candidate: Paths.matches(candidate.path + "/", path) or Paths.matches(candidate.path, path + "/"))
            match listGet(alternates, 0):
                case Success(value=_candidate):
                    return redirect_request(request)
                case Failure:
                    return R.not_found()


def redirect_path(url):
    path = Urls.path_of(url)
    query = drop(url, len(path))
    if endsWith(path, "/"):
        return B.mapped(mapError(checkedSub(len(path), 1), lambda e: toString(e)), lambda size: take(path, size) + query)
    else:
        return Success(value=path + "/" + query)


def redirect_request(request):
    match redirect_path(request.url):
        case Success(value=path):
            match Params.header(request, "Host"):
                case Success(value=host):
                    return R.redirect(f"http://{host}{path}")
                case Failure:
                    return R.redirect(path)
        case Failure(error=message):
            return E.exception_response(E.exception(400, message, ""))
