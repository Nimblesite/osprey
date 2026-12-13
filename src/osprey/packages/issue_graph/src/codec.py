# osprey: flavor=python
# osprey: namespace=issue_graph
# osprey: module=Codec
"""`graph.json`: the JSON encoding of one `IssueGraph` from models.td [ISSUE-GRAPH-DATA].

The second and last JSON boundary: `encode` writes the data stage's output and
`decode` reads it back for the render stage.
"""

from ui import Doc
from issue_graph import Models

__all__ = ["encode", "decode"]


def array(xs, f):
    return JsonArray(mapList(xs, f))


def member(key, value):
    return JsonMember(key, value)


def label(l):
    return JsonObject([Doc.str("name", l.name), Doc.str("color", l.color)])


def person(p):
    return JsonObject([Doc.str("login", p.login), Doc.str("avatar", p.avatar)])


def read_person(d):
    return Models.Person(login=Doc.text(d, "login"), avatar=Doc.text(d, "avatar"))


def issue(i: Models.Issue):
    return JsonObject([
        Doc.num("number", i.number), Doc.str("title", i.title), Doc.str("url", i.url), member("author", person(i.author)), Doc.str("excerpt", i.excerpt),
        Doc.str("group", i.group), Doc.str("priority", i.priority), member("labels", array(i.labels, label)),
        member("assignees", array(i.assignees, person)), Doc.num("inbound", i.inbound),
        Doc.str("created_at", i.created_at), Doc.str("updated_at", i.updated_at)])


def group(g: Models.Group):
    return JsonObject([Doc.str("id", g.id), Doc.str("name", g.name), Doc.num("index", g.index), Doc.num("count", g.count)])


def priority(p: Models.Priority):
    return JsonObject([Doc.str("id", p.id), Doc.str("name", p.name), Doc.num("rank", p.rank), Doc.num("count", p.count)])


def edge(e: Models.Edge):
    return JsonObject([Doc.num("source", e.source), Doc.num("target", e.target), Doc.str("kind", e.kind)])


def summary(s):
    return JsonObject([Doc.num("open", s.open), Doc.num("linked", s.linked), Doc.num("edges", s.edges), Doc.num("urgent", s.urgent)])


def encode(graph) -> Result[str, str]:
    """`graph` as JSON text.

    # Examples
    ```osprey
    match andThen(decode('{"repo": "acme/app", "issues": []}'), encode):
        case Success(value=text):
            print(take(text, 52))
        case Failure(error=e):
            print(e)
    ```
    ```output
    {"repo":"acme/app","source_url":"","published_at":""
    ```
    """
    return jsonEncode(JsonObject([
        Doc.str("repo", graph.repo), Doc.str("source_url", graph.source_url), Doc.str("published_at", graph.published_at),
        member("groups", array(graph.groups, group)), member("priorities", array(graph.priorities, priority)),
        member("issues", array(graph.issues, issue)), member("edges", array(graph.edges, edge)),
        member("summary", summary(graph.summary))]))


def read_issue(d):
    return Models.Issue(
        number=Doc.number(d, "number"), title=Doc.text(d, "title"), url=Doc.text(d, "url"), author=read_person(Doc.field(d, "author")), excerpt=Doc.text(d, "excerpt"),
        group=Doc.text(d, "group"), priority=Doc.text(d, "priority"),
        labels=mapList(Doc.fieldItems(d, "labels"), lambda l: Models.Label(name=Doc.text(l, "name"), color=Doc.text(l, "color"))),
        assignees=mapList(Doc.fieldItems(d, "assignees"), read_person),
        inbound=Doc.number(d, "inbound"), created_at=Doc.text(d, "created_at"), updated_at=Doc.text(d, "updated_at"))


def read_summary(d):
    return Models.Summary(open=Doc.number(d, "open"), linked=Doc.number(d, "linked"), edges=Doc.number(d, "edges"), urgent=Doc.number(d, "urgent"))


def read(d):
    return Models.IssueGraph(
        repo=Doc.text(d, "repo"), source_url=Doc.text(d, "source_url"), published_at=Doc.text(d, "published_at"),
        groups=mapList(Doc.fieldItems(d, "groups"), lambda g: Models.Group(id=Doc.text(g, "id"), name=Doc.text(g, "name"), index=Doc.number(g, "index"), count=Doc.number(g, "count"))),
        priorities=mapList(Doc.fieldItems(d, "priorities"), lambda p: Models.Priority(id=Doc.text(p, "id"), name=Doc.text(p, "name"), rank=Doc.number(p, "rank"), count=Doc.number(p, "count"))),
        issues=mapList(Doc.fieldItems(d, "issues"), read_issue),
        edges=mapList(Doc.fieldItems(d, "edges"), lambda e: Models.Edge(source=Doc.number(e, "source"), target=Doc.number(e, "target"), kind=Doc.text(e, "kind"))),
        summary=read_summary(Doc.field(d, "summary")))


def decode(text) -> Result[Models.IssueGraph, str]:
    """The `IssueGraph` a `graph.json` holds.

    # Examples
    ```osprey
    match decode('{"repo": "acme/app", "issues": [{"number": 4, "title": "Slow"}], "summary": {"open": 1}}'):
        case Success(value=g):
            print(f"{g.repo} {g.summary.open} {join(mapList(g.issues, lambda i: f'#{i.number} {i.title}'), ',')}")
        case Failure(error=e):
            print(e)
    ```
    ```output
    acme/app 1 #4 Slow
    ```
    """
    match jsonDecode(text):
        case Success(value=d):
            return Success(value=read(d)) if Doc.kind(d) == "object" and Doc.has(d, "issues") else Failure(error="The data file is not an issue graph: it has no issues list.")
        case Failure(error=e):
            return Failure(error=f"The data file is not JSON: {e}")
