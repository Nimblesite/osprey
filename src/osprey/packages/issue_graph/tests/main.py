# osprey: flavor=python
"""The @osprey/issue-graph suite: every command run through `Cli.execute`
exactly as the command line runs it, asserted against the files it writes.

The scenarios port Deslop's `scripts/issues/test_generate_issue_report.py`
(https://github.com/Nimblesite/Deslop, MIT): its issue numbers, titles,
bodies and expected values, with expected excerpts computed by Deslop's own
`plain_excerpt`. Where the generic tool differs on purpose, the case says so.
Run with `make issue-graph-test` ([ISSUE-GRAPH-CI]).
"""

from issue_graph import Cli, Codec
from testing import Check

REPO = "Nimblesite/Deslop"
PUBLISHED = "2026-09-14T22:00:00Z"
PRIORITY = "--priority-labels"
GROUP_PREFIX = "--group-prefix"
STATUS_OUT = "target/issue-graph-tests"
FIX = "fixtures"
CSS = "../themes/default.css"
THEME = ["--template", "../themes/graph.svg.j2", "--css", CSS]
"""The package's own theme: the command's default is relative to the package, not to this suite."""
ELLIPSIS_BODY = "é"


def out(name):
    return f"{tempDir()}/osprey-issue-graph-tests/{name}"


def run(argv):
    return Cli.execute(argv, REPO, PUBLISHED)


def data(name, extra):
    return run(listConcat(["data", "--input", f"{FIX}/{name}.json", "--out", out(name)], extra))


def graph(name):
    return andThen(readFile(f"{out(name)}/graph.json"), Codec.decode)


def numbers(g):
    return mapList(g.issues, lambda i: i.number)


def edge_texts(g):
    return mapList(g.edges, lambda e: f"{e.source}->{e.target}:{e.kind}")


def field_of(g, number, read):
    """`read` of issue `number`, as a one-element list (empty when it is missing)."""
    return mapList(filterList(g.issues, lambda i: i.number == number), read)


def checked(name, written, checks):
    """`checks(graph)` once `written` succeeded and graph.json decodes, else one failure."""
    match andThen(written, lambda _: graph(name)):
        case Success(value=g):
            return checks(g)
        case Error(message=e):
            return [Check.failed(f"{name}.written", e)]


def references():
    """Deslop: test_references_are_unique_open_issue_numbers."""
    return checked("references", data("references", []), lambda g: [
        Check.equal("references.edges", edge_texts(g), ["13->12:reference"]),
        Check.equal("references.inbound.12", field_of(g, 12, lambda i: i.inbound), [1]),
        Check.equal("references.inbound.13", field_of(g, 13, lambda i: i.inbound), [0]),
        Check.equal("references.summary", [g.summary.open, g.summary.linked, g.summary.edges], [2, 2, 1])])


def priority():
    """Deslop: test_priority_is_read_from_the_github_priority_field. Unset is
    `normal` here, not a separate `unset` step, so #5 sorts with #1."""
    return checked("priority", data("priority", [PRIORITY, "showstopper,critical,normal,low"]), lambda g: [
        Check.equal("priority.order", numbers(g), [3, 4, 1, 5, 2]),
        Check.equal("priority.ids", mapList(g.issues, lambda i: i.priority), ["showstopper", "critical", "normal", "normal", "low"]),
        Check.equal("priority.ladder", mapList(g.priorities, lambda p: p.id), ["showstopper", "critical", "normal", "low"]),
        Check.equal("priority.ranks", mapList(g.priorities, lambda p: p.rank), [0, 1, 2, 3]),
        Check.equal("priority.counts", mapList(g.priorities, lambda p: p.count), [1, 1, 2, 1]),
        Check.equal("priority.names", mapList(g.priorities, lambda p: p.name), ["Showstopper", "Critical", "Normal", "Low"]),
        Check.equal("priority.urgent", g.summary.urgent, 3),
        Check.equal("priority.groups", mapList(g.groups, lambda gr: f"{gr.id}:{gr.count}:{gr.index}"), ["showstopper:1:0", "critical:1:1", "normal:2:2", "low:1:3"])])


def unordered_priority():
    """Field options outside --priority-labels follow it in first-seen order."""
    return checked("unordered", data("priority", ["--out", out("unordered")]), lambda g: [
        Check.equal("unordered.ladder", mapList(g.priorities, lambda p: p.id), ["low", "showstopper", "critical", "normal"]),
        Check.equal("unordered.order", numbers(g), [2, 3, 4, 1, 5])])


def severity():
    """Deslop: test_deleted_severity_labels_no_longer_set_priority. The field
    wins over labels; a label sets priority only when --priority-labels names it."""
    field_only = checked("severity", data("severity", []), lambda g: [
        Check.equal("severity.field", field_of(g, 1, lambda i: i.priority), ["normal"]),
        Check.equal("severity.unlisted", field_of(g, 2, lambda i: i.priority), ["normal"])])
    labelled = checked("severity-labels", data("severity", [PRIORITY, "showstopper", "--out", out("severity-labels")]), lambda g: [
        Check.equal("severity.labels.field", field_of(g, 1, lambda i: i.priority), ["normal"]),
        Check.equal("severity.labels.label", field_of(g, 2, lambda i: i.priority), ["showstopper"]),
        Check.equal("severity.labels.order", numbers(g), [2, 1])])
    return listConcat(field_only, labelled)


def lanes():
    """Deslop: test_lane_label_decides_the_workstream (`unassigned` is `other`)."""
    by_prefix = checked("lanes", data("lanes", [GROUP_PREFIX, "lane/", PRIORITY, "critical"]), lambda g: [
        Check.equal("lanes.groups", mapList(g.groups, lambda gr: f"{gr.id}:{gr.name}:{gr.count}"), ["accuracy:Accuracy:1", "detection:Detection:1", "quality:Quality:1", "other:Other:1"]),
        Check.equal("lanes.issue.1", field_of(g, 1, lambda i: i.group), ["accuracy"]),
        Check.equal("lanes.issue.2", field_of(g, 2, lambda i: i.group), ["quality"]),
        Check.equal("lanes.issue.3", field_of(g, 3, lambda i: i.group), ["other"]),
        Check.equal("lanes.urgent.first", numbers(g), [4, 1, 2, 3])])
    by_labels = checked("lanes-labels", data("lanes", ["--group-labels", "false-negative,lane/quality", "--out", out("lanes-labels")]), lambda g: [
        Check.equal("lanes.labels.groups", mapList(g.groups, lambda gr: f"{gr.id}:{gr.index}:{gr.count}"), ["false-negative:0:1", "lane/quality:1:1", "other:2:2"])])
    by_priority = checked("lanes-default", data("lanes", ["--out", out("lanes-default")]), lambda g: [
        Check.equal("lanes.default.groups", mapList(g.groups, lambda gr: f"{gr.id}:{gr.count}"), ["critical:1", "normal:3"])])
    cased = checked("cased", data("cased", [GROUP_PREFIX, "area/", PRIORITY, "p0", "--out", out("cased")]), lambda g: [
        Check.equal("cased.groups", mapList(g.groups, lambda gr: f"{gr.id}:{gr.name}:{gr.count}"), ["ci:CI:2", "fast-path:Fast Path:1", "other:Other:1"]),
        Check.equal("cased.priorities", mapList(g.priorities, lambda p: f"{p.id}:{p.name}:{p.count}"), ["p0:P0:1", "normal:Normal:3"])])
    return listConcat(listConcat(listConcat(by_prefix, by_labels), by_priority), cased)


def relations():
    """Deslop: test_report_builds_relationships_and_indicative_sequence and
    test_rest_dependency_summary_fetches_native_open_edges; the pull request is dropped."""
    return checked("relations", data("relations", [PRIORITY, "showstopper,critical"]), lambda g: [
        Check.equal("relations.edges", edge_texts(g), ["10->11:sub_issue", "10->20:blocks", "11->12:reference", "20->30:blocks"]),
        Check.equal("relations.first", numbers(g), [12, 10, 11, 20, 30]),
        Check.equal("relations.summary", [g.summary.open, g.summary.linked, g.summary.edges, g.summary.urgent], [5, 5, 4, 2]),
        Check.equal("relations.inbound", mapList(g.issues, lambda i: i.inbound), [1, 0, 1, 1, 1]),
        Check.equal("relations.meta", [g.repo, g.source_url, g.published_at], [REPO, "https://github.com/Nimblesite/Deslop/issues", PUBLISHED]),
        Check.equal("relations.url", field_of(g, 12, lambda i: i.url), ["https://github.com/Nimblesite/Deslop/issues/12"]),
        Check.equal("relations.labels", field_of(g, 12, lambda i: mapList(i.labels, lambda l: f"{l.name}#{l.color}")), [["fixed-on-main#ff0000"]])])


def excerpts():
    """Deslop: the four test_excerpt_* cases, plus truncation and decoration."""
    return checked("excerpts", data("excerpts", []), lambda g: [
        Check.equal("excerpt.tldr", field_of(g, 1, lambda i: i.excerpt), ["Getter pair reported as one cluster across two languages."]),
        Check.equal("excerpt.form", field_of(g, 2, lambda i: i.excerpt), ["Form-filed summary."]),
        Check.equal("excerpt.plain", field_of(g, 3, lambda i: i.excerpt), ["Plain old body line."]),
        Check.equal("excerpt.none", field_of(g, 4, lambda i: i.excerpt), [""]),
        Check.equal("excerpt.fence", field_of(g, 5, lambda i: i.excerpt), ["Real summary."]),
        Check.equal("excerpt.cut", field_of(g, 6, lambda i: i.excerpt), [unwrap_or(repeat(ELLIPSIS_BODY, 277), "") + "…"]),
        Check.equal("excerpt.decoration", field_of(g, 7, lambda i: i.excerpt), ["code line Second line."]),
        Check.equal("excerpt.markup", field_of(g, 8, lambda i: i.excerpt), ["The bold link text and under words, see docs too. #12 broke it."]),
        Check.equal("excerpt.author", field_of(g, 7, lambda i: f"{i.author.login} {i.author.avatar}"), ["grace https://avatars/grace"]),
        Check.equal("excerpt.no.author", field_of(g, 1, lambda i: i.author.login), [""]),
        Check.equal("excerpt.assignee", field_of(g, 7, lambda i: mapList(i.assignees, lambda a: f"{a.login} {a.avatar}")), [["ada https://avatars/ada"]]),
        Check.equal("excerpt.dates", field_of(g, 7, lambda i: [i.created_at, i.updated_at]), [["2026-08-01T00:00:00Z", "2026-08-02T00:00:00Z"]])])


def empty():
    """A repository with no open issues still draws: an empty canvas, no groups."""
    return checked("empty", run(listConcat(["build", "--input", f"{FIX}/empty.json", "--out", out("empty")], THEME)), lambda g: [
        Check.equal("empty.summary", [g.summary.open, g.summary.linked, g.summary.edges, g.summary.urgent], [0, 0, 0, 0]),
        Check.equal("empty.groups", len(g.groups), 0),
        Check.equal("empty.ladder", mapList(g.priorities, lambda p: f"{p.id}:{p.count}"), ["normal:0"]),
        Check.truth("empty.svg", contains(unwrap_or(readFile(f"{out('empty')}/graph.svg"), ""), "0 open issues, 0 of them linked by 0 relationships."), "graph.svg describes an empty repository")])


def svg_has(name, svg, needle):
    return Check.truth(f"svg.{name}", contains(svg, needle), f"graph.svg lacks {needle}")


def rendered(svg):
    return [
        svg_has("root", svg, "<svg xmlns=\"http://www.w3.org/2000/svg\" class=\"ig\" viewBox=\"0 0 1280 "),
        svg_has("title", svg, "<title id=\"ig-title\">Open issues in Nimblesite/Deslop</title>"),
        svg_has("desc", svg, "8 open issues, 0 of them linked by 0 relationships. Published 2026-09-14T22:00:00Z."),
        svg_has("escaped", svg, "#7 · Normal · Escape &lt;me&gt; &amp; &quot;quote&quot; — code line Second line."),
        svg_has("node", svg, "<a id=\"ig-n1\" class=\"ig-node g0 p0\" href=\"https://github.com/Nimblesite/Deslop/issues/1\""),
        svg_has("centre", svg, "transform=\"translate(640 "),
        svg_has("css", svg, ".ig-node-ring { fill: none; stroke: var(--c); stroke-width: 1.5; }"),
        svg_has("stamp", svg, "Published 2026-09-14 22:00:00 UTC"),
        svg_has("cluster", svg, "Normal<tspan class=\"ig-cluster-count\" dx=\"8\">8</tspan>"),
        Check.truth("svg.unescaped", not contains(svg, "<me>"), "a title reached the SVG unescaped")]


def radii(svg):
    """Each node's dot radius, in drawing order."""
    return mapList(listDrop(unwrap_or(split(svg, "class=\"ig-node-dot\" r=\""), []), 1), lambda part: take(part, 2))


def linked_svg(svg):
    return [
        Check.equal("links.radii.by.severity", radii(svg), ["17", "13", "10", "10", "10"]),
        svg_has("links.path", svg, "<path id=\"ig-l0\" class=\"ig-link ig-link--sub_issue\" data-source=\"10\" data-target=\"11\" d=\"M"),
        svg_has("links.marker", svg, "marker-end=\"url(#ig-arrow-blocks)\"/>"),
        svg_has("links.hover", svg, ".ig:has(#ig-n10:hover, #ig-n10:focus-visible, #ig-n11:hover, #ig-n11:focus-visible) #ig-l0 { --lit: 1; }"),
        svg_has("links.reference", svg, "<path id=\"ig-l2\" class=\"ig-link ig-link--reference\""),
        svg_has("links.ring", svg, "<circle class=\"ig-node-ring\""),
        Check.equal("links.markers", len(unwrap_or(split(svg, "marker-end="), [])) - 1, 5)]


def build_svg(name, argv, checks):
    match andThen(run(listConcat(argv, THEME)), lambda _: readFile(f"{out(name)}/graph.svg")):
        case Success(value=svg):
            return checks(svg)
        case Error(message=e):
            return [Check.failed(f"{name}.svg", e)]


def renders():
    built = build_svg("render", ["build", "--input", f"{FIX}/excerpts.json", "--out", out("render")], rendered)
    again = build_svg("render-again", ["render", "--data", f"{out('render')}/graph.json", "--out", out("render-again"), "--css", CSS], lambda svg: [
        svg_has("render.default.css", svg, ".ig .g0 { --c: #d1495b; }"),
        svg_has("render.same.nodes", svg, "<a id=\"ig-n7\"")])
    linked = build_svg("render-links", ["build", "--input", f"{FIX}/relations.json", "--out", out("render-links"), PRIORITY, "showstopper,critical"], linked_svg)
    narrow = build_svg("render-narrow", ["build", "--input", f"{FIX}/lanes.json", "--out", out("render-narrow"), GROUP_PREFIX, "lane/", "--width", "480"], lambda svg: [
        svg_has("narrow.root", svg, "viewBox=\"0 0 480 "),
        svg_has("narrow.left", svg, "<circle class=\"ig-halo\" cx=\"178\" cy=\"246\""),
        svg_has("narrow.wrapped", svg, "<circle class=\"ig-halo\" cx=\"302\" cy=\"414\""),
        svg_has("narrow.legend", svg, "<g class=\"g2\" transform=\"translate(56 522)\""),
        svg_has("narrow.legend.row", svg, "<g class=\"g1\" transform=\"translate(196 496)\""),
        Check.truth("narrow.fits", not contains(svg, "translate(1280"), "a 480-wide graph drew past its canvas")])
    return listConcat(listConcat(listConcat(built, again), linked), narrow)


def fails(name, argv, want):
    match run(argv):
        case Success(value=message):
            return Check.failed(f"fail.{name}", f"succeeded: {message}")
        case Error(message=e):
            return Check.truth(f"fail.{name}", startsWith(e, want), e)


def failures():
    return [
        fails("command", ["nope"], "The command 'nope' is not data, render or build. usage: issue_graph"),
        fails("empty", [], "The command '' is not data, render or build."),
        fails("flag", ["data", "--bogus", "x"], "The flag '--bogus' is not one this tool knows."),
        fails("value", ["data", "--repo"], "The flag '--repo' needs a value."),
        fails("width.small", ["data", "--repo", "a/b", "--width", "479"], "--width must be a whole number of pixels, at least 480."),
        fails("width.text", ["data", "--repo", "a/b", "--width", "wide"], "--width must be a whole number of pixels, at least 480."),
        fails("render.data", ["render"], "render needs --data FILE, the graph.json that data wrote."),
        fails("input.missing", ["data", "--input", f"{FIX}/absent.json", "--out", out("x")], f"Could not read {FIX}/absent.json:"),
        fails("input.object", ["data", "--input", f"{FIX}/not-pages.json", "--out", out("x")], "GitHub's response is a object, not a list of issues"),
        fails("input.broken", ["data", "--input", f"{FIX}/broken.json", "--out", out("x")], "GitHub's response is not JSON:"),
        fails("data.not.graph", ["render", "--data", f"{FIX}/broken.json", "--out", out("x")], "The data file is not JSON:"),
        fails("data.no.issues", ["render", "--data", f"{FIX}/not-pages.json", "--out", out("x")], "The data file is not an issue graph: it has no issues list."),
        fails("template.missing", ["build", "--input", f"{FIX}/references.json", "--out", out("x"), "--template", "nope.j2"], "Could not read nope.j2:"),
        fails("template.broken", ["build", "--input", f"{FIX}/references.json", "--out", out("x"), "--css", CSS, "--template", f"{FIX}/broken.j2"], "The theme template failed:"),
        fails("out.unwritable", ["data", "--input", f"{FIX}/references.json", "--out", f"{FIX}/references.json/inside"], f"Could not create {FIX}/references.json/inside:")]


def no_repo():
    match Cli.execute(["data"], "", PUBLISHED):
        case Success(value=m):
            return Check.failed("fail.repo", m)
        case Error(message=e):
            return Check.equal("fail.repo", e, "No repository given. Pass --repo OWNER/NAME or set GITHUB_REPOSITORY.")


def messages():
    """`status` prints the outcome, so its output lands in the (ignored) package-local target/."""
    return [
        Check.equal("message.data", unwrap_or(data("references", []), "failed"), (f"Wrote {out('references')}/graph.json: 2 open issues, 1 relationships.")),
        Check.equal("message.status.ok", Cli.status(["data", "--input", f"{FIX}/references.json", "--out", STATUS_OUT], REPO), 0),
        Check.equal("message.status.fail", Cli.status(["nope"], REPO), 1),
        Check.truth("message.published", contains(unwrap_or(readFile(f"{STATUS_OUT}/graph.json"), ""), "\"published_at\":\"20"), "status stamps the current UTC time"),
        no_repo()]


def cases():
    made = makeDir(f"{tempDir()}/osprey-issue-graph-tests")
    return listConcat([Check.truth("setup", unwrap_or(made, -1) >= 0, toString(made))],
                      foldList([references(), priority(), unordered_priority(), severity(), lanes(), relations(), excerpts(), empty(), renders(), failures(), messages()], [], listConcat))


def main():
    return Check.run(cases)
