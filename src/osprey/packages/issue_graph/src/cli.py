# osprey: flavor=python
# osprey: namespace=issue_graph
# osprey: module=Cli
"""The `issue_graph` command [ISSUE-GRAPH-CLI].

`data` fetches and writes graph.json, `render` turns a graph.json into
graph.svg, `build` does both. Every failure is one sentence on stdout and
exit status 1; files are written to a temporary name and renamed.
"""

from issue_graph import Clock, Codec, GitHub, Layout, Options, Raw, Report, Theme

__all__ = ["execute", "status"]

DEFAULT_THEME = "themes"


def read(path):
    return mapError(readFile(path), lambda e: f"Could not read {path}: {e}")


def write(path, text):
    """`text` at `path`, never half-written."""
    temporary = f"{path}.tmp"
    written = andThen(writeFile(temporary, text), lambda _: renamePath(temporary, path))
    return mapError(andThen(written, lambda _: Success(value=path)), lambda e: f"Could not write {path}: {e}")


def made(acc, part):
    """`acc` with one more directory level created under it."""
    return andThen(acc, lambda path: andThen(makeDir(f"{path}{part}"), lambda _: Success(value=f"{path}{part}/")) if part != "" else Success(value=f"{path}/" if path == "" else path))


def directories(path):
    """`path` and every missing parent, like `mkdir -p`."""
    return foldList(unwrap_or(split(path, "/"), []), Success(value=""), made)


def saved(o, name, text):
    return andThen(mapError(directories(o.out), lambda e: f"Could not create {o.out}: {e}"), lambda _: write(f"{o.out}/{name}", text))


def loaded(o):
    return andThen(read(o.input), Raw.issues) if o.input != "" else GitHub.fetch(o.repo)


def graph_of(o):
    return andThen(loaded(o), lambda raws: Success(value=Report.build(raws, o)))


def save_data(o, graph):
    return andThen(Codec.encode(graph), lambda text: saved(o, "graph.json", text))


def save_svg(o, graph):
    themed = andThen(read(o.template), lambda t: andThen(read(o.css), lambda c: Theme.render(Layout.scene(graph, o.width), t, c)))
    return andThen(themed, lambda svg: saved(o, "graph.svg", svg))


def described(graph, path):
    return f"Wrote {path}: {graph.summary.open} open issues, {graph.summary.edges} relationships."


def run(o):
    """Carries out one parsed command and says what it wrote."""
    return (andThen(andThen(read(o.data), Codec.decode), lambda g: mapped(save_svg(o, g), lambda p: described(g, p))) if o.command == "render"
            else andThen(graph_of(o), lambda g: mapped(save_data(o, g), lambda p: described(g, p))) if o.command == "data"
            else andThen(graph_of(o), lambda g: andThen(save_data(o, g), lambda _: mapped(save_svg(o, g), lambda p: described(g, p)))))


def mapped(result, f):
    return andThen(result, lambda value: Success(value=f(value)))


def execute(argv, repo, published_at) -> Result[str, str]:
    """Runs one command line: `repo` is the fallback for --repo and
    `published_at` the fallback for --published-at.

    # Examples
    ```osprey native
    match attempt(lambda: execute(["render"], "acme/app", "2026-01-01T00:00:00Z")):
        case Success(value=result):
            print(result)
        case Failure(error=e):
            print(e)
    ```
    ```output
    Failure(render needs --data FILE, the graph.json that data wrote.)
    ```
    """
    return andThen(Options.parse(argv, repo, published_at, DEFAULT_THEME), run)


def reported(result):
    match result:
        case Success(value=message):
            print(message)
            return 0
        case Failure(error=e):
            print(e)
            return 1


def status(argv, repo) -> int:
    """Runs `argv`, prints the outcome and returns the exit status: 0 or 1.

    # Examples
    ```osprey native
    print(status(["data", "--repo"], "acme/app"))
    ```
    ```output
    The flag '--repo' needs a value. usage: issue_graph data|render|build [--repo OWNER/NAME] [--input FILE] [--out DIR] [--data FILE] [--template FILE] [--css FILE] [--group-labels a,b] [--group-prefix P] [--priority-labels a,b] [--published-at ISO] [--width PIXELS]
    1
    ```
    """
    match attempt(lambda: execute(argv, repo, Clock.now())):
        case Success(value=result):
            return reported(result)
        case Failure(error=fault):
            print(f"The tool stopped on an arithmetic fault: {fault}. Report it as a bug.")
            return 1
