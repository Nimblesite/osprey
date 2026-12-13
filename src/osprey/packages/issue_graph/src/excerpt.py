# osprey: flavor=python
# osprey: namespace=issue_graph
# osprey: module=Excerpt
"""An issue body reduced to a short plain-text excerpt [ISSUE-GRAPH-DATA-EXCERPT].

The body's `TL;DR` section when it has one, else its leading readable lines;
markdown decoration, images and fenced code removed, cut to 280 characters with an ellipsis.
"""

from issue_graph import Models

__all__ = ["excerpt"]

SOFT_LIMIT = 260
HARD_LIMIT = 280
DECORATION = "#>*- "
HEADING_NOISE = " ;:.-_!*`'\""
FENCE = "```"


def strip_leading(s, chars):
    head = take(s, 1)
    return strip_leading(drop(s, 1), chars) if head != "" and contains(chars, head) else s


def without(s, chars):
    """`s` with every character of `chars` removed."""
    head = take(chars, 1)
    return without(unwrap_or(replace(s, head, ""), s), drop(chars, 1)) if head != "" else s


def readable(line):
    """One body line without its markdown decoration."""
    return without(strip_leading(trim(line), DECORATION), "`")


def heading_key(line):
    """`## TL;DR` -> `tldr`."""
    return toLowerCase(without(trim(strip_leading(trim(line), "#")), HEADING_NOISE))


def keep(scan, line):
    """Adds a readable line; images, markdown or HTML (GitHub pastes screenshots as `<img>`), and other HTML lines are not prose."""
    text = readable(line)
    return update(scan, lines=listAppend(scan.lines, text)) if text != "" and not startsWith(text, "![") and not startsWith(text, "<") else scan


def tldr_step(scan, raw):
    stripped = trim(raw)
    heading = startsWith(stripped, "#")
    return (scan if scan.done or (scan.in_code and not startsWith(stripped, FENCE))
            else update(scan, in_code=not scan.in_code) if startsWith(stripped, FENCE)
            else update(scan, done=True) if heading and scan.found
            else update(scan, found=heading_key(stripped) == "tldr") if heading
            else keep(scan, raw) if scan.found else scan)


def width(s, at):
    return unwrap_or(andThen(codePointAt(s, at), lambda cp: codePointWidth(cp)), 1)


def advance(s, at, n):
    """The byte index `n` characters after byte `at`, or the end of `s`."""
    return at if n == 0 or at >= len(s) else advance(s, at + width(s, at), n - 1)


def characters(s, at, n):
    return n if at >= len(s) else characters(s, at + width(s, at), n + 1)


def size(lines):
    return foldList(lines, 0, lambda acc, line: acc + characters(line, 0, 0))


def body_step(scan, raw):
    stripped = trim(raw)
    return (scan if scan.done
            else update(scan, in_code=not scan.in_code) if startsWith(stripped, FENCE)
            else scan if scan.in_code
            else update(keep(scan, raw), done=size(keep(scan, raw).lines) > SOFT_LIMIT))


def start():
    return Models.Scan(lines=[], in_code=False, found=False, done=False)


def cut(s):
    """At most HARD_LIMIT characters, ending in an ellipsis when shortened."""
    return trim(take(s, advance(s, 0, HARD_LIMIT - 3))) + "…" if advance(s, 0, HARD_LIMIT) < len(s) else s


def excerpt(body):
    """The excerpt for one issue body.

    # Examples
    ```osprey
    def show():
        print(excerpt("## TL;DR\\nThe parser **drops** `#[attr]` lines.\\n\\n## Details\\nLong story."))

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    The parser **drops** #[attr] lines.
    ```
    """
    tldr = foldList(lines(body), start(), tldr_step)
    chosen = tldr.lines if tldr.found else foldList(lines(body), start(), body_step).lines
    return cut(join(chosen, " "))
