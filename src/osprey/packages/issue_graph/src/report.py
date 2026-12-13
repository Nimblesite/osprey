# osprey: flavor=python
# osprey: namespace=issue_graph
# osprey: module=Report
"""Raw GitHub issues -> one `IssueGraph` [ISSUE-GRAPH-DATA].

Priority, group, excerpt and inbound links are read from GitHub's own fields
and labels; nothing is guessed.
"""

from issue_graph import Models, Edges, Excerpt

__all__ = ["build"]

NORMAL = "normal"
OTHER = "other"


def label_names(raw):
    return mapList(raw.labels, lambda l: toLowerCase(l.name))


def first_present(wanted, present, fallback):
    """The first of `wanted` that `present` holds, else `fallback`."""
    hits = filterList(wanted, lambda w: listContains(present, toLowerCase(w)))
    return toLowerCase(unwrap_or(listGet(hits, 0), fallback))


def priority_of(raw, options):
    """[ISSUE-GRAPH-DATA-PRIORITY] the Priority field, else a priority label, else normal."""
    field = toLowerCase(raw.priority_field)
    return field if field != "" else first_present(options.priority_labels, label_names(raw), NORMAL)


def prefixed(raw, prefix):
    names = filterList(label_names(raw), lambda n: startsWith(n, toLowerCase(prefix)))
    return drop(unwrap_or(listGet(names, 0), ""), len(prefix))


def group_of(raw, options):
    """[ISSUE-GRAPH-DATA-GROUP] label prefix, else label list, else priority."""
    by_prefix = prefixed(raw, options.group_prefix)
    return ((by_prefix if by_prefix != "" else OTHER) if options.group_prefix != ""
            else first_present(options.group_labels, label_names(raw), OTHER) if len(options.group_labels) > 0
            else priority_of(raw, options))


def unique(xs):
    return foldList(xs, [], lambda acc, x: acc if listContains(acc, x) else listAppend(acc, x))


def ladder(raws, options):
    """Configured priorities, then any other Priority field options seen, then normal."""
    configured = mapList(options.priority_labels, toLowerCase)
    seen = filterList(mapList(raws, lambda r: toLowerCase(r.priority_field)), lambda p: p != "" and p != NORMAL)
    return unique(listAppend(listConcat(configured, seen), NORMAL))


def group_ids(raws, options, priorities):
    from_prefix = listSort(unique(filterList(mapList(raws, lambda r: prefixed(r, options.group_prefix)), lambda g: g != "")))
    listed = (from_prefix if options.group_prefix != ""
              else mapList(options.group_labels, toLowerCase) if len(options.group_labels) > 0 else priorities)
    return unique(listAppend(listed, OTHER))


def capitalised(word):
    return toUpperCase(take(word, 1)) + drop(word, 1)


def title_case(id):
    """`fixed-on-main` -> `Fixed on main`."""
    return capitalised(unwrap_or(replace(unwrap_or(replace(id, "-", " "), id), "_", " "), id))


def index_of(xs, x, i):
    """The position of `x` in `xs` from `i`, or `len(xs)` when absent."""
    return i if i >= len(xs) or unwrap_or(listGet(xs, i), "") == x else index_of(xs, x, i + 1)


def issue(raw, options, counts):
    return Models.Issue(
        number=raw.number, title=raw.title, url=raw.url, author=raw.author, excerpt=Excerpt.excerpt(raw.body),
        group=group_of(raw, options), priority=priority_of(raw, options), labels=raw.labels, assignees=raw.assignees,
        inbound=unwrap_or(mapGet(counts, toString(raw.number)), 0), created_at=raw.created_at, updated_at=raw.updated_at)


def importance(priorities, a, b):
    """Priority rank, then most inbound links, then lowest number."""
    ra = index_of(priorities, a.priority, 0)
    rb = index_of(priorities, b.priority, 0)
    return ra - rb if ra != rb else b.inbound - a.inbound if a.inbound != b.inbound else a.number - b.number


def count(issues, matches):
    return len(filterList(issues, matches))


def spelled(names, prefix, id):
    """The label `prefix` + `id` as GitHub spells it, so `area/CI` names its group `CI`, not `Ci`."""
    hits = filterList(names, lambda n: toLowerCase(n) == toLowerCase(prefix) + id)
    return title_case(drop(unwrap_or(listGet(hits, 0), prefix + id), len(prefix)))


def groups(ids, issues, name):
    present = filterList(ids, lambda id: count(issues, lambda i: i.group == id) > 0)
    return mapList(present, lambda id: Models.Group(id=id, name=name(id), index=index_of(present, id, 0), count=count(issues, lambda i: i.group == id)))


def priorities_of(ids, issues, name):
    return mapList(ids, lambda id: Models.Priority(id=id, name=name(id), rank=index_of(ids, id, 0), count=count(issues, lambda i: i.priority == id)))


def linked(found):
    return len(unique(foldList(found, [], lambda acc, e: listAppend(listAppend(acc, e.source), e.target))))


def summary(issues, found):
    return Models.Summary(open=len(issues), linked=linked(found), edges=len(found), urgent=count(issues, lambda i: i.priority != NORMAL))


def build(raws, options) -> Models.IssueGraph:
    """The graph of `raws` under `options`.

    # Examples
    ```osprey
    from issue_graph import Options, Raw

    def show():
        raws = unwrap_or(Raw.issues('[[{"number": 1, "labels": [{"name": "p1"}]}, {"number": 2, "body": "After #1"}]]'), [])
        match Options.parse(["data", "--repo", "acme/app", "--priority-labels", "p1"], "", "2026-01-01T00:00:00Z", "themes"):
            case Success(value=options):
                g = build(raws, options)
                print(f"{g.summary.open} open, {g.summary.edges} edge, groups {join(mapList(g.groups, lambda x: f'{x.id}:{x.count}'), ' ')}")
            case Error(message=e):
                print(e)

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    2 open, 1 edge, groups p1:1 normal:1
    ```
    """
    found = Edges.edges(raws)
    ids = ladder(raws, options)
    counts = Edges.inbound(found)
    issues = listSortBy(mapList(raws, lambda r: issue(r, options, counts)), lambda a, b: importance(ids, a, b))
    names = foldList(raws, [], lambda acc, r: listConcat(acc, mapList(r.labels, lambda l: l.name)))
    return Models.IssueGraph(
        repo=options.repo, source_url=f"https://github.com/{options.repo}/issues", published_at=options.published_at,
        groups=groups(group_ids(raws, options, ids), issues, lambda id: spelled(names, options.group_prefix, id)),
        priorities=priorities_of(ids, issues, lambda id: spelled(names, "", id)),
        issues=issues, edges=found, summary=summary(issues, found))
