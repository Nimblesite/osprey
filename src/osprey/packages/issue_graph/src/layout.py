# osprey: flavor=python
# osprey: namespace=issue_graph
# osprey: module=Layout
"""`IssueGraph` -> `Scene`: deterministic integer geometry [ISSUE-GRAPH-LAYOUT].

Each group is a honeycomb [ISSUE-GRAPH-LAYOUT-HONEYCOMB]: cell 0 is its
centre and ring `k` holds the next `6k` cells, walked corner to corner in
axial coordinates; pixels use √3/2 as the ratio 866/1000, so the geometry
needs no trigonometry. Groups flow in centred rows, and links are quadratic
curves that stop at their target's edge [ISSUE-GRAPH-LAYOUT-LINK].
"""

from issue_graph import Models

__all__ = ["scene"]

PITCH = 42
SQRT3_HALF_PER_MILLE = 866
BOW = 0.22
CORNERS = [Models.Axial(q=1, r=0), Models.Axial(q=1, r=-1), Models.Axial(q=0, r=-1),
           Models.Axial(q=-1, r=0), Models.Axial(q=-1, r=1), Models.Axial(q=0, r=1)]


def capacity(k):
    """Cells in rings 0..k."""
    return 1 + 3 * k * (k + 1)


def grow(n, k):
    return k if capacity(k) >= n else grow(n, k + 1)


def rings_for(n):
    """The outermost ring a group of `n` issues reaches."""
    return grow(n, 0)


def corner(i):
    return unwrap_or(listGet(CORNERS, i % 6), Models.Axial(q=0, r=0))


def ring_cell(k, j):
    """Cell `j` of ring `k`: along the side from corner j // k."""
    c = corner(j // k)
    d = corner(j // k + 2)
    return Models.Axial(q=k * c.q + (j % k) * d.q, r=k * c.r + (j % k) * d.r)


def cell(i):
    """The axial position of the `i`-th issue in a honeycomb."""
    k = grow(i + 1, 0)
    return Models.Axial(q=0, r=0) if i == 0 else ring_cell(k, i - capacity(k - 1))


SMALLEST = 9
LARGEST = 17
LINK_BONUS = 2


def radius(rank, levels, inbound):
    """[ISSUE-GRAPH-LAYOUT-NODE] Severity sets the size: the top priority of `levels` is
    LARGEST, the lowest SMALLEST, evenly between; each inbound link adds 1, up to LINK_BONUS,
    never past LARGEST. At LARGEST, neighbouring showstopper rings just touch on the 42-pixel pitch."""
    steps = levels - 1 if levels > 1 else 1
    above = levels - 1 - rank if rank < levels - 1 else 0
    size = SMALLEST + (LARGEST - SMALLEST) * above // steps + (inbound if inbound < LINK_BONUS else LINK_BONUS)
    return size if size < LARGEST else LARGEST


def rank_of(priorities, id):
    hits = filterList(priorities, lambda p: p.id == id)
    return unwrap_or(listGet(mapList(hits, lambda p: p.rank), 0), len(priorities))


def name_of(priorities, id):
    return unwrap_or(listGet(mapList(filterList(priorities, lambda p: p.id == id), lambda p: p.name), 0), id)


def node(graph, c, issue, i):
    a = cell(i)
    return Models.Node(
        number=issue.number, title=issue.title, url=issue.url, excerpt=issue.excerpt, group_index=c.index,
        priority_rank=rank_of(graph.priorities, issue.priority), priority_name=name_of(graph.priorities, issue.priority),
        x=c.cx + PITCH * a.q + (PITCH // 2) * a.r, y=c.cy + (PITCH * SQRT3_HALF_PER_MILLE * a.r) // 1000,
        r=radius(rank_of(graph.priorities, issue.priority), len(graph.priorities), issue.inbound), inbound=issue.inbound, labels=join(mapList(issue.labels, lambda l: l.name), " · "))


def nodes(graph, c):
    """The group's issues, most important at the centre."""
    members = filterList(graph.issues, lambda issue: issue.group == c.id)
    return foldList(members, [], lambda acc, issue: listAppend(acc, node(graph, c, issue, len(acc))))


def rounded(x):
    return unwrap_or(floatToInt(x + 0.5 if x >= 0.0 else x - 0.5), 0)


def toward(x, y, tx, ty, by):
    """The point `by` along the line from (x, y) toward (tx, ty)."""
    span = sqrt((tx - x) * (tx - x) + (ty - y) * (ty - y))
    t = by / span if span > by else 0.0
    return Models.Cell(x=rounded(x + (tx - x) * t), y=rounded(y + (ty - y) * t))


def path(s, t):
    """[ISSUE-GRAPH-LAYOUT-LINK] a curve bowed left of s -> t, clipped to both circles."""
    x1 = toFloat(s.x)
    y1 = toFloat(s.y)
    x2 = toFloat(t.x)
    y2 = toFloat(t.y)
    cx = (x1 + x2) / 2.0 - (y2 - y1) * BOW
    cy = (y1 + y2) / 2.0 + (x2 - x1) * BOW
    a = toward(x1, y1, cx, cy, toFloat(s.r + 3))
    b = toward(x2, y2, cx, cy, toFloat(t.r + 5))
    return f"M{a.x} {a.y} Q{rounded(cx)} {rounded(cy)} {b.x} {b.y}"


def link(by_number, e):
    match mapGet(by_number, toString(e.source)):
        case Success(value=s):
            match mapGet(by_number, toString(e.target)):
                case Success(value=t):
                    return [Models.Link(source=e.source, target=e.target, kind=e.kind, path=path(s, t))]
                case Failure:
                    return []
        case Failure:
            return []


def links(edges, placed):
    """A link for every edge whose ends are both drawn."""
    by_number = foldList(placed, {}, lambda acc, n: mapSet(acc, toString(n.number), n))
    return foldList(edges, [], lambda acc, e: listConcat(acc, link(by_number, e)))


LEGEND_SLOT = 140
MARGIN = 48
GAP = 56
TOP = 168
LABEL = 44
BOTTOM = 96
LEGEND_ROW = 26
HALO = 34




def cluster(group: Models.Group) -> Models.Cluster:
    rings = rings_for(group.count)
    r = PITCH * rings + HALO
    return Models.Cluster(id=group.id, name=group.name, index=group.index, count=group.count, cx=r, cy=r, radius=r, label_y=0)


def span(row):
    """The width of `row`: its clusters and the gaps between them."""
    return 0 if len(row) == 0 else foldList(row, 0, lambda acc, c: acc + 2 * c.radius) + GAP * (len(row) - 1)


def last_row(rows):
    return unwrap_or(listGet(rows, len(rows) - 1), [])


def flow(rows, c, fits):
    """The next cluster joins the last row when `fits` allows, else opens a new row."""
    row = last_row(rows)
    joins = len(row) > 0 and fits(rows, span(listAppend(row, c)))
    return listAppend(listReverse(listDrop(listReverse(rows), 1)), listAppend(row, c)) if joins else listAppend(rows, [c])


def balanced(clusters, width):
    """[ISSUE-GRAPH-LAYOUT-FLOW] as few rows as fit the canvas, each near an equal share of the width."""
    widest = width - 2 * MARGIN
    count = len(foldList(clusters, [], lambda rows, c: flow(rows, c, lambda _, w: w <= widest)))
    share = span(clusters) // (count if count > 0 else 1) + GAP
    return foldList(clusters, [], lambda rows, c: flow(rows, c, lambda rs, w: w <= share or (len(rs) >= count and w <= widest)))


def height(row):
    return foldList(row, 0, lambda acc, c: acc if acc > 2 * c.radius else 2 * c.radius) + LABEL


def at(c, left, cy):
    return update(c, cx=left + c.radius, cy=cy, label_y=cy - c.radius - 14)


def place_row(row, top, width):
    """The row's clusters side by side, centred, each centred on the row's midline."""
    left = (width - span(row)) // 2
    cy = top + height(row) // 2 + LABEL // 2
    return foldList(row, [], lambda acc, c: listAppend(acc, at(c, left + span(acc) + (GAP if len(acc) > 0 else 0), cy)))


def placed_rows(rows, width):
    return foldList(rows, Models.Placed(clusters=[], top=TOP), lambda acc, row: Models.Placed(clusters=listConcat(acc.clusters, place_row(row, acc.top, width)), top=acc.top + height(row) + GAP))


def scene(graph, width) -> Models.Scene:
    """Every node, link and cluster of `graph` positioned on a canvas `width` wide.

    # Examples
    ```osprey
    from issue_graph import Codec

    def show():
        match Codec.decode('{"repo": "acme/app", "groups": [{"id": "normal", "name": "Normal", "index": 0, "count": 2}], "issues": [{"number": 1, "group": "normal"}, {"number": 2, "group": "normal"}], "edges": [{"source": 1, "target": 2, "kind": "blocks"}]}'):
            case Success(value=g):
                s = scene(g, 1280)
                print(f"{s.width}x{s.height}: {join(mapList(s.nodes, lambda n: f'#{n.number}@{n.x},{n.y}'), ' ')}; {len(s.links)} link")
            case Failure(error=e):
                print(e)

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    1280x460: #1@640,288 #2@682,288; 1 link
    ```
    """
    placed = placed_rows(balanced(mapList(graph.groups, cluster), width), width)
    per_row = (width - 2 * MARGIN) // LEGEND_SLOT
    nodes = foldList(placed.clusters, [], lambda acc, c: listConcat(acc, nodes(graph, c)))
    return Models.Scene(
        width=width, height=placed.top - GAP + BOTTOM + LEGEND_ROW * ((len(graph.groups) - 1) // per_row), legend_per_row=per_row, repo=graph.repo, source_url=graph.source_url,
        published_at=graph.published_at, summary=graph.summary, priorities=graph.priorities, clusters=placed.clusters,
        nodes=nodes, links=links(graph.edges, nodes))
