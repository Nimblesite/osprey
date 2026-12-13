# osprey: flavor=python
# osprey: namespace=issue_graph
# osprey: module=Theme
"""Renders a `Scene` through a Jinja template and stylesheet [ISSUE-GRAPH-THEME].

A theme sees `scene` (every field of models.td's `Scene`, nested records as
dicts) and `css` (the stylesheet's text).
"""

from jinja2 import Render
from jinja2 import Value as V
from issue_graph import Models

__all__ = ["render"]


ENTITIES = [["&", "&amp;"], ["<", "&lt;"], [">", "&gt;"], ["\"", "&quot;"]]


def xml(s):
    """`s` safe inside SVG text and attribute values."""
    return foldList(ENTITIES, s, lambda acc, pair: unwrap_or(replace(acc, unwrap_or(listGet(pair, 0), ""), unwrap_or(listGet(pair, 1), "")), acc))


def escaped(s):
    return V.text(xml(s))


def record(keys, values):
    return V.dict_(keys, values)


def ints(xs):
    return mapList(xs, V.int_)


def summary(s):
    return record(["open", "linked", "edges", "urgent"], ints([s.open, s.linked, s.edges, s.urgent]))


def priority(p: Models.Priority):
    return record(["id", "name", "rank", "count"], [escaped(p.id), escaped(p.name), V.int_(p.rank), V.int_(p.count)])


def cluster(c: Models.Cluster):
    return record(["id", "name", "index", "count", "cx", "cy", "radius", "label_y"],
                  listConcat([escaped(c.id), escaped(c.name)], ints([c.index, c.count, c.cx, c.cy, c.radius, c.label_y])))


def node(n: Models.Node):
    return record(["number", "title", "url", "excerpt", "labels", "priority_name", "group_index", "priority_rank", "x", "y", "r", "inbound"],
                  listConcat([V.int_(n.number)], listConcat(mapList([n.title, n.url, n.excerpt, n.labels, n.priority_name], escaped),
                                                            ints([n.group_index, n.priority_rank, n.x, n.y, n.r, n.inbound]))))


def link(l: Models.Link):
    return record(["source", "target", "kind", "path"], [V.int_(l.source), V.int_(l.target), escaped(l.kind), escaped(l.path)])


def scene(s):
    return record(
        ["width", "height", "legend_per_row", "repo", "source_url", "published_at", "summary", "priorities", "clusters", "nodes", "links"],
        [V.int_(s.width), V.int_(s.height), V.int_(s.legend_per_row), escaped(s.repo), escaped(s.source_url), escaped(s.published_at), summary(s.summary),
         V.list_(mapList(s.priorities, priority)), V.list_(mapList(s.clusters, cluster)),
         V.list_(mapList(s.nodes, node)), V.list_(mapList(s.links, link))])


def context(s, css):
    """The template context for scene `s` and stylesheet text `css`."""
    return {"scene": scene(s), "css": V.text(trim(css))}


def render(scene, template, css) -> Result[str, str]:
    """The SVG `template` produces for `scene` with `css` inlined.

    # Examples
    ```osprey
    from issue_graph import Codec, Layout

    def show():
        match Codec.decode('{"repo": "acme/<app>", "issues": []}'):
            case Success(value=g):
                print(render(Layout.scene(g, 1280), "{{ scene.repo }} has {{ scene.nodes | length }} nodes{{ css }}", "!"))
            case Failure(error=e):
                print(e)

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(acme/&lt;app&gt; has 0 nodes!)
    ```
    """
    env = Render.Environment(trim_blocks=True, lstrip_blocks=True)
    return mapError(Render.render(env, template, context(scene, css)), lambda e: f"The theme template failed: {e}")
