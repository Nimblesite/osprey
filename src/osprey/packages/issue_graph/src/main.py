# osprey: flavor=python
"""The `issue_graph` command [ISSUE-GRAPH-CLI].

`data` fetches and writes graph.json, `render` turns a graph.json into
graph.svg, `build` does both. Every failure is one sentence on stdout and
exit status 1; files are written to a temporary name and renamed.
"""

from issue_graph import Clock, Codec, GitHub, Layout, Options, Raw, Report, Theme

DEFAULT_THEME = "themes"


def read(path) -> Result[str, str]:
    return mapError(readFile(path), lambda e: f"Could not read {path}: {e}")


def write(path, text) -> Result[str, str]:
    """`text` at `path`, never half-written."""
    temporary = f"{path}.tmp"
    written = andThen(writeFile(temporary, text), lambda _: renamePath(temporary, path))
    return mapError(andThen(written, lambda _: Success(value=path)), lambda e: f"Could not write {path}: {e}")


def saved(o, name, text) -> Result[str, str]:
    return andThen(mapError(makeDir(o.out), lambda e: f"Could not create {o.out}: {e}"), lambda _: write(f"{o.out}/{name}", text))


def loaded(o):
    return andThen(read(o.input), Raw.issues) if o.input != "" else GitHub.fetch(o.repo)


def graph_of(o):
    return andThen(loaded(o), lambda raws: Success(value=Report.build(raws, o)))


def save_data(o, graph):
    return andThen(Codec.encode(graph), lambda text: saved(o, "graph.json", text))


def save_svg(o, graph):
    themed = andThen(read(o.template), lambda t: andThen(read(o.css), lambda c: Theme.render(Layout.scene(graph), t, c)))
    return andThen(themed, lambda svg: saved(o, "graph.svg", svg))


def described(graph, path):
    return f"Wrote {path}: {graph.summary.open} open issues, {graph.summary.edges} relationships."


def run(o) -> Result[str, str]:
    """Carries out one parsed command and says what it wrote."""
    return (andThen(andThen(read(o.data), Codec.decode), lambda g: mapped(save_svg(o, g), lambda p: described(g, p))) if o.command == "render"
            else andThen(graph_of(o), lambda g: mapped(save_data(o, g), lambda p: described(g, p))) if o.command == "data"
            else andThen(graph_of(o), lambda g: andThen(save_data(o, g), lambda _: mapped(save_svg(o, g), lambda p: described(g, p)))))


def mapped(result, f):
    return andThen(result, lambda value: Success(value=f(value)))


def outcome(argv) -> Result[str, str]:
    repo = unwrap_or(env("GITHUB_REPOSITORY"), "")
    return andThen(Options.parse(argv, repo, Clock.now(), DEFAULT_THEME), run)


def reported(result):
    match result:
        case Success(value=message):
            print(message)
            return 0
        case Failure(error=e):
            print(e)
            return 1


def main():
    match attempt(lambda: outcome(args())):
        case Success(value=result):
            return reported(result)
        case Failure(error=fault):
            print(f"Arithmetic fault: {fault}")
            return 1
