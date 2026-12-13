# osprey: flavor=python
# osprey: namespace=issue_graph
# osprey: module=Edges
"""Relationships between open issues [ISSUE-GRAPH-DATA-EDGES].

`sub_issue` runs parent -> child, `blocks` blocker -> blocked, `reference`
from an issue whose body mentions `#N` to issue `N`. Both ends must be open;
each (source, target, kind) appears once, sorted.
"""

from issue_graph import Models

__all__ = ["edges", "inbound"]

DIGITS = "0123456789"
KIND_ORDER = {"blocks": 0, "reference": 1, "sub_issue": 2}


def digits(s):
    """The leading decimal digits of `s`."""
    head = take(s, 1)
    return head + digits(drop(s, 1)) if head != "" and contains(DIGITS, head) else ""


def key(number):
    return toString(number)


def mentioned(piece):
    return unwrap_or(parseInt(digits(piece)), 0)


def references(body, open_set, own):
    """The open issues `body` mentions as `#N`, excluding `own`."""
    pieces = listDrop(unwrap_or(split(body, "#"), []), 1)
    numbers = filterList(mapList(pieces, mentioned), lambda n: n != own and mapContains(open_set, key(n)))
    return listSort(numbers)


def edge(source, target, kind):
    return Models.Edge(source=source, target=target, kind=kind)


def of_issue(issue, open_set):
    subs = mapList(issue.sub_issues, lambda t: edge(issue.number, t, "sub_issue"))
    blocked = mapList(issue.blocked_by, lambda t: edge(t, issue.number, "blocks"))
    blocking = mapList(issue.blocking, lambda t: edge(issue.number, t, "blocks"))
    refs = mapList(references(issue.body, open_set, issue.number), lambda t: edge(issue.number, t, "reference"))
    return listConcat(listConcat(subs, blocked), listConcat(blocking, refs))


def compare(a: Models.Edge, b: Models.Edge):
    kinds = unwrap_or(mapGet(KIND_ORDER, a.kind), 3) - unwrap_or(mapGet(KIND_ORDER, b.kind), 3)
    return a.source - b.source if a.source != b.source else a.target - b.target if a.target != b.target else kinds


def distinct(acc: list[Models.Edge], e):
    last = listGet(acc, len(acc) - 1)
    return acc if compare(unwrap_or(last, edge(-1, -1, "")), e) == 0 else listAppend(acc, e)


def both_open(open_set, e):
    return mapContains(open_set, key(e.source)) and mapContains(open_set, key(e.target))


def edges(raws) -> list[Models.Edge]:
    """Every relationship among `raws`, both ends open, sorted and unique.

    # Examples
    ```osprey
    from issue_graph import Raw

    def show():
        raws = unwrap_or(Raw.issues('[[{"number": 1, "body": "Needs #2", "sub_issue_numbers": [3]}, {"number": 2}, {"number": 3, "body": "See #1 and #9"}]]'), [])
        print(join(mapList(edges(raws), lambda e: f"{e.source}->{e.target} {e.kind}"), ", "))

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    1->2 reference, 1->3 sub_issue, 3->1 reference
    ```
    """
    open_set = foldList(raws, {}, lambda acc, r: mapSet(acc, key(r.number), True))
    found = filterList(foldList(raws, [], lambda acc, r: listConcat(acc, of_issue(r, open_set))), lambda e: both_open(open_set, e))
    return foldList(listSortBy(found, compare), [], distinct)


def inbound(edges_found):
    """Map from issue number to the count of edges ending at it [ISSUE-GRAPH-DATA-INBOUND].

    # Examples
    ```osprey
    from issue_graph import Raw

    def show():
        raws = unwrap_or(Raw.issues('[[{"number": 1, "body": "Needs #2"}, {"number": 2}, {"number": 3, "body": "Also #2"}]]'), [])
        counts = inbound(edges(raws))
        print(f"#2: {unwrap_or(mapGet(counts, '2'), 0)}, #1: {unwrap_or(mapGet(counts, '1'), 0)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    #2: 2, #1: 0
    ```
    """
    return foldList(edges_found, {}, lambda acc, e: mapSet(acc, key(e.target), unwrap_or(mapGet(acc, key(e.target)), 0) + 1))
