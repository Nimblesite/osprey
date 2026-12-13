# osprey: flavor=python
# osprey: namespace=issue_graph
# osprey: module=Options
"""Command-line flags -> `Options` [ISSUE-GRAPH-CLI]."""

from issue_graph import Models

__all__ = ["parse"]

COMMANDS = ["data", "render", "build"]
WIDTH = 1280
MIN_WIDTH = 480
FLAGS = ["--width", "--repo", "--input", "--out", "--data", "--template", "--css", "--group-labels", "--group-prefix", "--priority-labels", "--published-at"]
USAGE = "usage: issue_graph data|render|build [--repo OWNER/NAME] [--input FILE] [--out DIR] [--data FILE] [--template FILE] [--css FILE] [--group-labels a,b] [--group-prefix P] [--priority-labels a,b] [--published-at ISO] [--width PIXELS]"


def csv(text):
    return filterList(mapList(unwrap_or(split(text, ","), []), trim), lambda s: s != "")


def defaults(command, repo, published_at, theme):
    return Models.Options(
        command=command, width=WIDTH, repo=repo, input="", out="target/issue-graph", data="", template=f"{theme}/graph.svg.j2",
        css=f"{theme}/default.css", group_labels=[], group_prefix="", priority_labels=[], published_at=published_at)


def set_flag(o, flag, value):
    return (update(o, width=unwrap_or(parseInt(value), 0)) if flag == "--width" else update(o, repo=value) if flag == "--repo" else update(o, input=value) if flag == "--input"
            else update(o, out=value) if flag == "--out" else update(o, data=value) if flag == "--data"
            else update(o, template=value) if flag == "--template" else update(o, css=value) if flag == "--css"
            else update(o, group_labels=csv(value)) if flag == "--group-labels" else update(o, group_prefix=value) if flag == "--group-prefix"
            else update(o, priority_labels=csv(value)) if flag == "--priority-labels" else update(o, published_at=value))


def flags(o, rest) -> Result[Models.Options, str]:
    flag = unwrap_or(listGet(rest, 0), "")
    value = listGet(rest, 1)
    match value:
        case Success(value=v):
            return flags(set_flag(o, flag, v), listDrop(rest, 2)) if listContains(FLAGS, flag) else Failure(error=f"The flag '{flag}' is not one this tool knows. {USAGE}")
        case Failure:
            return Success(value=o) if flag == "" else Failure(error=f"The flag '{flag}' needs a value. {USAGE}")


def checked(o) -> Result[Models.Options, str]:
    return (Failure(error=f"No repository given. Pass --repo OWNER/NAME or set GITHUB_REPOSITORY.") if o.command != "render" and o.repo == ""
            else Failure(error=f"render needs --data FILE, the graph.json that data wrote.") if o.command == "render" and o.data == ""
            else Failure(error=f"--width must be a whole number of pixels, at least {MIN_WIDTH}.") if o.width < MIN_WIDTH
            else Success(value=o))


def parse(argv, repo, published_at, theme) -> Result[Models.Options, str]:
    """`argv` (without the program name) under the given defaults.

    # Examples
    ```osprey
    match parse(["build", "--group-labels", "bug, docs", "--out", "site"], "acme/app", "2026-01-01T00:00:00Z", "themes"):
        case Success(value=o):
            print(f"{o.command} {o.repo} {o.out} {o.group_labels} {o.css}")
        case Failure(error=e):
            print(e)
    ```
    ```output
    build acme/app site ["bug", "docs"] themes/default.css
    ```
    """
    command = unwrap_or(listGet(argv, 0), "")
    return andThen(flags(defaults(command, repo, published_at, theme), listDrop(argv, 1)), checked) if listContains(COMMANDS, command) else Failure(error=f"The command '{command}' is not data, render or build. {USAGE}")
