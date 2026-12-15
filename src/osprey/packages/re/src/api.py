# osprey: flavor=python
# osprey: namespace=re
# osprey: module=Api
"""The `re` module's public API, over the compiled backtracking matcher.

`compile` turns a pattern into a `Pattern` (or a CPython `re.error` message);
`match`, `fullmatch` and `search` return a `MatchResult` (a `Match`, or no
match); `findall` and `finditer` walk the non-overlapping matches with
CPython's group rule (one group -> that group, many -> lists); `split` cuts
the text with groups interleaved and 3.7+ empty-match handling; `sub`/`subn`
expand `\\1`, `\\g<1>` and `\\g<name>` templates. `escape` backslashes
metacharacters and `purge` is a no-op. Names, argument order and flag values
match CPython; the documented divergences are that `split` and `sub` take
explicit `maxsplit`/`count` (no default arguments), and non-participating
groups read as the empty string (Osprey has no null string).
"""

from re import Engine, Parser, Program, Unicode

__all__ = [
    "IGNORECASE", "MULTILINE", "DOTALL", "VERBOSE", "I", "M", "S", "X",
    "Pattern", "Match", "MatchResult", "SubnResult", "FindallResult",
    "compile", "match", "fullmatch", "search", "findall", "finditer",
    "split", "sub", "subn", "escape", "purge",
    "group", "groups", "groupdict", "lastindex", "span",
]

IGNORECASE = 2
"""Flag for case-insensitive matching: literals and classes fold case. CPython's `re.IGNORECASE`.

    # Examples
    ```osprey
    def show():
        found = unwrap_or(search("HELLO", "say Hello!", IGNORECASE), none_match())
        print(f"{IGNORECASE} {found.kind} {found.match.text} {span(found.match)}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    2 some Hello [4, 9]
    ```
"""
MULTILINE = 8
"""Flag making `^` and `$` match at line boundaries, not only at the text's ends. CPython's `re.MULTILINE`.

    # Examples
    ```osprey
    def show():
        plain = unwrap_or(search("^b$", "a\\nb", 0), none_match()).kind
        print(f"{MULTILINE} {unwrap_or(search("^b$", "a\\nb", MULTILINE), none_match()).kind} {plain}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    8 some none
    ```
"""
DOTALL = 16
"""Flag making `.` also match a newline. CPython's `re.DOTALL`.

    # Examples
    ```osprey
    def show():
        any_dot = unwrap_or(search("a.b", "a\\nb", DOTALL), none_match())
        print(f"{DOTALL} {any_dot.kind} {len(any_dot.match.text)} {unwrap_or(search("a.b", "a\\nb", 0), none_match()).kind}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    16 some 3 none
    ```
"""
VERBOSE = 64
"""Flag ignoring whitespace and `#`-to-end-of-line comments in the pattern. CPython's `re.VERBOSE`.

    # Examples
    ```osprey
    def show():
        pattern = "# two letters\\n a  b"
        print(f"{VERBOSE} {unwrap_or(search(pattern, "xab", VERBOSE), none_match()).match.text} {unwrap_or(search(pattern, "xab", 0), none_match()).kind}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    64 ab none
    ```
"""
I = 2
"""Short alias of IGNORECASE.

    # Examples
    ```osprey
    def show():
        print(f"{I} {I == IGNORECASE}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    2 true
    ```
"""
M = 8
"""Short alias of MULTILINE.

    # Examples
    ```osprey
    def show():
        print(f"{M} {M == MULTILINE}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    8 true
    ```
"""
S = 16
"""Short alias of DOTALL.

    # Examples
    ```osprey
    def show():
        print(f"{S} {S == DOTALL}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    16 true
    ```
"""
X = 64
"""Short alias of VERBOSE.

    # Examples
    ```osprey
    def show():
        print(f"{X} {X == VERBOSE}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    64 true
    ```
"""


class Pattern:
    """A compiled pattern: its program, the source, and the flags."""
    prog: Program.Program
    pattern: str
    flags: int


class Match:
    """One match: its span, the matched text, and each group's text and
    participation. Group i's text is at index i (0 is the whole match); a
    group that did not participate has text "" and set[i] is False."""
    start: int
    end: int
    text: str
    group_texts: list[str]
    group_set: list[bool]
    names: list[str]
    lastindex: int


class MatchResult:
    """The outcome of match/search/fullmatch: a Match, or none at all."""
    kind: str
    match: Match


class SubnResult:
    """`subn`'s result: the substituted text and the number of replacements."""
    text: str
    count: int


class TplPiece:
    """One replacement-template piece: a literal (kind 0, in `text`) or a
    group reference (kind 1, in `gid`)."""
    kind: int
    text: str
    gid: int


class FindallResult:
    """`findall`'s result under CPython's group rule: kind "texts" (zero or
    one group, a flat list) or kind "rows" (many groups, a list of lists)."""
    kind: str
    texts: list[str]
    rows: list[list[str]]


def compile(pattern, flags):
    """Compile a pattern, or Error with CPython's `re.error` message.

    # Examples
    ```osprey
    def show():
        match compile("(a)(b)?", 0):
            case Success(value=pattern):
                print(f"compiled {pattern.pattern} with flags {pattern.flags}: {pattern.prog.groups} groups in {len(pattern.prog.code)} instructions")
            case Error(message=message):
                print(f"error: {message}")
        match compile("(", 0):
            case Error(message=message):
                print(f"error: {message}")
            case Success():
                print("compiled")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    compiled (a)(b)? with flags 0: 2 groups in 8 instructions
    error: missing ), unterminated subpattern at position 0
    ```
    """
    match Parser.compile_pattern(pattern, flags):
        case Error(message=message):
            return Error(message=message)
        case Success(value=value):
            return Success(value=Pattern(prog=value, pattern=pattern, flags=flags))


def none_match():
    """A `MatchResult` for "no match"."""
    return MatchResult(kind="none", match=Match(start=0, end=0, text="", group_texts=[""], group_set=[False], names=[""], lastindex=0))


def match_record(prog, cps, start, hit):
    """A `Match` from a program, the text's code points, and a hit."""
    return Match(start=start, end=hit.pos, text=Unicode.text_of(cps, start, hit.pos),
                 group_texts=group_texts(prog, cps, hit.saves),
                 group_set=group_flags(prog, hit.saves),
                 names=prog.group_names, lastindex=hit.lastindex)


def group_texts(prog, cps, saves):
    """The text of each group (index i = group i), "" when not participated."""
    return fold(range(1, prog.groups + 1), [""], lambda acc, i: listAppend(acc, group_text_at(prog, cps, saves, i)))


def group_text_at(_prog, cps, saves, i):
    """Group i's text, or "" when it did not participate."""
    s = Unicode.at(saves, 2 * i)
    e = Unicode.at(saves, 2 * i + 1)
    return Unicode.text_of(cps, s, e) if s >= 0 else ""


def group_flags(prog, saves):
    """Whether each group participated (index i = group i)."""
    return fold(range(1, prog.groups + 1), [False], lambda acc, i: listAppend(acc, Unicode.at(saves, 2 * i) >= 0))


def search_from(prog, cps, n, i):
    """The leftmost match at or after position `i`, or none."""
    if i > n:
        return none_match()
    else:
        return search_at(prog, cps, n, i)


def search_at(prog, cps, n, i):
    """A match starting exactly at `i`, else the next start position."""
    match Engine.run(prog, cps, n, i, -1):
        case Success(value=value):
            return MatchResult(kind="some", match=match_record(prog, cps, i, value))
        case Error:
            return search_from(prog, cps, n, i + 1)


def match(pattern, text, flags):
    """Match the pattern at the start of the text.

    # Examples
    ```osprey
    def show():
        head = unwrap_or(match("[a-z]+", "hello world", 0), none_match())
        print(f"{head.match.text} {span(head.match)} {unwrap_or(match("w", "hello", 0), none_match()).kind}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    hello [0, 5] none
    ```
    """
    return run_one(pattern, text, flags, "match")


def fullmatch(pattern, text, flags):
    """Match the pattern against the whole text.

    # Examples
    ```osprey
    def show():
        whole = unwrap_or(fullmatch("h.*o", "hello", 0), none_match())
        print(f"{whole.match.text} {unwrap_or(fullmatch("ell", "hello", 0), none_match()).kind} {fullmatch("(", "hello", 0)}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    hello none Error(missing ), unterminated subpattern at position 0)
    ```
    """
    return run_one(pattern, text, flags, "fullmatch")


def search(pattern, text, flags):
    """Find the first match anywhere in the text.

    # Examples
    ```osprey
    def show():
        found = unwrap_or(search("[0-9]+", "abc123def456", 0), none_match())
        print(f"{found.match.text} {span(found.match)} {unwrap_or(search("[0-9]+", "abcdef", 0), none_match()).kind}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    123 [3, 6] none
    ```
    """
    return run_one(pattern, text, flags, "search")


def run_one(pattern, text, flags, op):
    """One match/search/fullmatch verdict."""
    match compile(pattern, flags):
        case Error(message=message):
            return Error(message=message)
        case Success(value=value):
            cps = Unicode.code_points(text)
            n = len(cps)
            if op == "search":
                return Success(value=search_from(value.prog, cps, n, 0))
            else:
                return Success(value=run_fixed(value, cps, n, op))


def run_fixed(pat, cps, n, op):
    """A match/fullmatch verdict at the start of the text."""
    endpos = n if op == "fullmatch" else -1
    match Engine.run(pat.prog, cps, n, 0, endpos):
        case Success(value=value):
            return MatchResult(kind="some", match=match_record(pat.prog, cps, 0, value))
        case Error:
            return none_match()


def findall(pattern, text, flags):
    """All non-overlapping matches under CPython's group rule, as a
    `FindallResult` (flat `texts` for 0/1 groups, `rows` for many).

    # Examples
    ```osprey
    def show():
        match findall("[a-z]+", "a1 b22 c333", 0):
            case Success(value=flat):
                print(f"{flat.kind} {flat.texts}")
            case Error(message=message):
                print(f"error: {message}")
        match findall("([a-z]+)([0-9]+)", "a1 b22 c333", 0):
            case Success(value=grouped):
                print(f"{grouped.kind} {grouped.rows}")
            case Error(message=message):
                print(f"error: {message}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    texts ["a", "b", "c"]
    rows [["a", "1"], ["b", "22"], ["c", "333"]]
    ```
    """
    match compile(pattern, flags):
        case Error(message=message):
            return Error(message=message)
        case Success(value=value):
            cps = Unicode.code_points(text)
            n = len(cps)
            matches = collect_matches(value.prog, cps, n, 0, [])
            return Success(value=findall_rule(value.prog, matches))


def findall_rule(prog, matches):
    """CPython's findall grouping: one group -> that group, many -> lists."""
    if prog.groups == 0:
        return FindallResult(kind="texts", texts=mapList(matches, lambda m: m.text), rows=[])
    elif prog.groups == 1:
        return FindallResult(kind="texts", texts=mapList(matches, lambda m: unwrap_or(listGet(m.group_texts, 1), "")), rows=[])
    else:
        return FindallResult(kind="rows", texts=[], rows=mapList(matches, lambda m: toList(map(range(1, prog.groups + 1), lambda i: unwrap_or(listGet(m.group_texts, i), "")))))


def finditer(pattern, text, flags):
    """All non-overlapping matches as a list of Match records.

    # Examples
    ```osprey
    def show():
        match finditer("[0-9]+", "a1 b22 c333", 0):
            case Success(value=matches):
                print(f"{len(matches)} matches, texts {mapList(matches, lambda m: m.text)} spans {mapList(matches, span)}")
            case Error(message=message):
                print(f"error: {message}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    3 matches, texts ["1", "22", "333"] spans [[1, 2], [4, 6], [8, 11]]
    ```
    """
    match compile(pattern, flags):
        case Error(message=message):
            return Error(message=message)
        case Success(value=value):
            cps = Unicode.code_points(text)
            n = len(cps)
            return Success(value=collect_matches(value.prog, cps, n, 0, []))


def collect_matches(prog, cps, n, pos, acc):
    """The matches at or after `pos`, in order, advancing past empty matches."""
    mr = search_from(prog, cps, n, pos)
    if mr.kind == "none":
        return acc
    else:
        m = mr.match
        nxt = m.end if m.end > m.start else m.start + 1
        return collect_matches(prog, cps, n, nxt, listAppend(acc, m))


def split(pattern, text, maxsplit, flags):
    """Split text on matches, interleaving captured groups (3.7+ empties).

    # Examples
    ```osprey
    def show():
        print(f"{unwrap_or(split(",", "a,b,c", 1, 0), [])} {unwrap_or(split("(;)", "a;b;c", 0, 0), [])}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    ["a", "b,c"] ["a", ";", "b", ";", "c"]
    ```
    """
    match compile(pattern, flags):
        case Error(message=message):
            return Error(message=message)
        case Success(value=value):
            cps = Unicode.code_points(text)
            n = len(cps)
            return Success(value=split_prog(value, cps, n, maxsplit, 0, 0, 0, []))


def split_prog(p, cps, n, maxsplit, pos, last, done, acc):
    """The split result: segments and group texts, up to `maxsplit` cuts."""
    mr = search_from(p.prog, cps, n, pos)
    if mr.kind == "none" or (maxsplit > 0 and done >= maxsplit):
        return listAppend(acc, Unicode.text_of(cps, last, n))
    else:
        return split_cut(p, cps, n, maxsplit, last, done, acc, mr.match)


def split_cut(p, cps, n, maxsplit, last, done, acc, m):
    """One split cut: the segment before the match, then the groups."""
    before = listAppend(acc, Unicode.text_of(cps, last, m.start))
    with_groups = fold(range(1, p.prog.groups + 1), before, lambda a, i: listAppend(a, unwrap_or(listGet(m.group_texts, i), "")))
    nxt = m.end if m.end > m.start else m.start + 1
    return split_prog(p, cps, n, maxsplit, nxt, m.end, done + 1, with_groups)


def sub(pattern, repl, text, count, flags):
    """Replace matches with the template `repl` (at most `count` times).

    # Examples
    ```osprey
    def show():
        print(f"{unwrap_or(sub("([a-z]+) ([a-z]+)", "\\\\2 \\\\1", "hello world", 0, 0), "")} {unwrap_or(sub("o", "0", "foo", 1, 0), "")}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    world hello f0o
    ```
    """
    match subn(pattern, repl, text, count, flags):
        case Error(message=message):
            return Error(message=message)
        case Success(value=value):
            return Success(value=value.text)


def subn(pattern, repl, text, count, flags):
    """Replace matches, returning the new text and the number of replacements.

    # Examples
    ```osprey
    def outcome(template):
        match subn("(o)", template, "foo", 0, 0):
            case Success(value=result):
                return f"{result.text} {result.count}"
            case Error(message=message):
                return f"error: {message}"

    def show():
        print(f"{outcome("0")} | {outcome("\\\\9")} | {outcome("ab\\\\q")} | {outcome("x\\\\2")} | {outcome("[\\\\1]")}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    f00 2 | error: invalid group reference 9 at position 1 | error: bad escape \\q at position 2 | error: invalid group reference 2 at position 2 | f[o][o] 2
    ```
    """
    match compile(pattern, flags):
        case Error(message=message):
            return Error(message=message)
        case Success(value=value):
            return build_subn(value, repl, text, count)


def build_subn(p, repl, text, count):
    """Expand `repl` into a template and substitute over the text."""
    match parse_template(repl, p.prog):
        case Error(message=message):
            return Error(message=message)
        case Success(value=value):
            cps = Unicode.code_points(text)
            n = len(cps)
            return Success(value=sub_prog(p.prog, cps, n, value, count, 0, 0, "", 0))


def sub_prog(prog, cps, n, pieces, count, pos, last, acc, done):
    """Build the substituted string match by match."""
    if count > 0 and done >= count:
        return SubnResult(text=acc + Unicode.text_of(cps, last, n), count=done)
    else:
        return sub_step(prog, cps, n, pieces, count, pos, last, acc, done)


def sub_step(prog, cps, n, pieces, count, pos, last, acc, done):
    """One substitution step."""
    mr = search_from(prog, cps, n, pos)
    if mr.kind == "none":
        return SubnResult(text=acc + Unicode.text_of(cps, last, n), count=done)
    else:
        m = mr.match
        repl = expand(pieces, m)
        nxt = m.end if m.end > m.start else m.start + 1
        return sub_prog(prog, cps, n, pieces, count, nxt, m.end, acc + Unicode.text_of(cps, last, m.start) + repl, done + 1)


def expand(pieces, m):
    """The replacement string for one match: literals and group texts."""
    return foldList(pieces, "", lambda acc, p: acc + piece_text(p, m))


def piece_text(p, m):
    """One template piece: a literal, or a group's text ("" when absent)."""
    if p.kind == 0:
        return p.text
    else:
        if p.gid == 0:
            return m.text
        elif unwrap_or(listGet(m.group_set, p.gid), False):
            return unwrap_or(listGet(m.group_texts, p.gid), "")
        else:
            return ""


def parse_template(tpl, prog):
    """Compile a replacement template into [kind, value] pieces."""
    cps = Unicode.code_points(tpl)
    return parse_template_at(cps, len(cps), prog, 0, [])


def parse_template_at(cps, n, prog, i, acc) -> Result[list[TplPiece], str]:
    """Scan the template code points into pieces."""
    if i >= n:
        return Success(value=acc)
    elif Unicode.at(cps, i) == 92:
        return template_escape(cps, n, prog, i, acc)
    else:
        return parse_template_at(cps, n, prog, i + 1, listAppend(acc, TplPiece(kind=0, text=Unicode.utf8_of(Unicode.at(cps, i)), gid=0)))


def template_escape(cps, n, prog, i, acc):
    """One backslash escape inside a replacement template."""
    c = Unicode.at(cps, i + 1)
    if i + 1 >= n:
        return Error(message=f"bad escape (end of pattern) at position {i}")
    elif c >= 49 and c <= 57:
        return template_digit_ref(cps, n, prog, i, acc, c - 48)
    elif c == 103:
        return template_group(cps, n, prog, i, acc)
    elif c == 110:
        return template_literal(cps, n, prog, i, acc, "\n")
    elif c == 116:
        return template_literal(cps, n, prog, i, acc, "\t")
    elif c == 114:
        return template_literal(cps, n, prog, i, acc, "\r")
    elif c == 92:
        return template_literal(cps, n, prog, i, acc, "\\")
    elif c >= 65 and c <= 122:
        return Error(message="bad escape \\" + Unicode.utf8_of(c) + f" at position {i}")
    else:
        return parse_template_at(cps, n, prog, i + 2, listAppend(acc, TplPiece(kind=0, text="\\" + Unicode.utf8_of(c), gid=0)))


def template_digit_ref(cps, n, prog, i, acc, gid):
    """A `\\1`..`\\9` reference: a group the pattern has, else CPython's error
    naming the digit's position."""
    if gid > prog.groups:
        return Error(message=f"invalid group reference {gid} at position {i + 1}")
    else:
        return parse_template_at(cps, n, prog, i + 2, listAppend(acc, TplPiece(kind=1, text="", gid=gid)))


def template_literal(cps, n, prog, i, acc, text):
    """One single-character escape decoded inside a replacement template."""
    return parse_template_at(cps, n, prog, i + 2, listAppend(acc, TplPiece(kind=0, text=text, gid=0)))


def template_group(cps, n, prog, i, acc):
    """A `\\g<name>` or `\\g<number>` template group reference."""
    if Unicode.at(cps, i + 2) != 60:
        return Error(message=f"missing < at position {i + 2}")
    else:
        return template_group_name(cps, n, prog, i + 3, acc)


def template_group_name(cps, n, prog, j, acc):
    """Read the name of a `\\g<...>` reference and resolve it to a group; positions
    name the reference's first code point, as CPython's do."""
    name = Program.read_name(cps, j, n, 62)
    text = name.name
    if text == "" and (name.next < n or j >= n):
        return Error(message=f"missing group name at position {j}")
    elif name.next >= n:
        return Error(message=f"missing >, unterminated name at position {j}")
    elif is_digits(text):
        return template_number_ref(cps, n, prog, name.next, acc, [parse_int(text), j])
    elif mapContains(prog.names, text):
        return parse_template_at(cps, n, prog, name.next + 1, listAppend(acc, TplPiece(kind=1, text="", gid=unwrap_or(mapGet(prog.names, text), 0))))
    elif Parser.valid_name(text):
        return Error(message=f"unknown group name '{text}'")
    else:
        return Error(message=f"bad character in group name '{text}' at position {j}")


def template_number_ref(cps, n, prog, after, acc, ref):
    """A numeric `\\g<1>` reference ([group, position]), validated against the group count."""
    gid = unwrap_or(listGet(ref, 0), 0)
    if gid > prog.groups:
        return Error(message=f"invalid group reference {gid} at position {unwrap_or(listGet(ref, 1), 0)}")
    else:
        return parse_template_at(cps, n, prog, after + 1, listAppend(acc, TplPiece(kind=1, text="", gid=gid)))


def is_digits(s):
    """Whether a string is all ASCII digits and non-empty."""
    return s != "" and digits_ok(s, 0)


def digits_ok(s, i):
    """Whether every byte of `s` from `i` on is an ASCII digit."""
    if i >= len(s):
        return True
    else:
        b = unwrap_or(byteAt(s, i), 48)
        return b >= 48 and b <= 57 and digits_ok(s, i + 1)


def parse_int(s):
    """The decimal value of a non-empty digit string."""
    return unwrap_or(parseInt(s), 0)


def escape(text):
    """Backslash every metacharacter, exactly as `re.escape`.

    # Examples
    ```osprey
    def show():
        print(f"{escape("a.b (c)?")} [{escape("plain")}]")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    a\\.b\\ \\(c\\)\\? [plain]
    ```
    """
    return escape_at(Unicode.code_points(text), 0, "")


def escape_at(cps, i, acc):
    """Scan code points, backslashing the metacharacter set."""
    if i >= len(cps):
        return acc
    else:
        c = Unicode.at(cps, i)
        ch = Unicode.utf8_of(c)
        return escape_at(cps, i + 1, acc + ("\\" + ch if is_meta(c) else ch))


def is_meta(c):
    """Whether `re.escape` backslashes code point `c`."""
    return c == 40 or c == 41 or c == 91 or c == 93 or c == 123 or c == 125 or c == 63 or c == 42 or c == 43 or c == 45 or c == 124 or c == 94 or c == 36 or c == 92 or c == 46 or c == 38 or c == 126 or c == 35 or c == 32 or (c >= 9 and c <= 13)


def purge():
    """A no-op: `re` caches compiled patterns, Osprey has no such cache.

    # Examples
    ```osprey
    def show():
        print(f"{purge()} {IGNORECASE}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    0 2
    ```
    """
    return 0


def group(m, i):
    """Group i's text (Success), or Error when it did not participate.

    # Examples
    ```osprey
    def show():
        m = unwrap_or(search("([0-9]+)-([0-9]+)?x", "10-x", 0), none_match()).match
        print(f"{group(m, 0)} {group(m, 1)} {group(m, 2)} {group(m, 7)}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    Success(10-x) Success(10) Error() Error(no such group)
    ```
    """
    if i == 0:
        return Success(value=m.text)
    elif i >= 1 and i < len(m.group_texts) and unwrap_or(listGet(m.group_set, i), False):
        return Success(value=unwrap_or(listGet(m.group_texts, i), ""))
    elif i >= 1 and i < len(m.group_texts):
        return Error(message="")
    else:
        return Error(message="no such group")


def groups(m, default):
    """Every group's text, with `default` for groups that did not participate.

    # Examples
    ```osprey
    def show():
        m = unwrap_or(search("([0-9]+)-([0-9]+)?", "10-", 0), none_match()).match
        print(f"{groups(m, "-")} {groups(m, "?")}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    ["10", "-"] ["10", "?"]
    ```
    """
    return toList(map(range(1, len(m.group_texts)), lambda i: group_or(m, i, default)))


def group_or(m, i, default):
    """Group i's text or `default` when it did not participate."""
    if unwrap_or(listGet(m.group_set, i), False):
        return unwrap_or(listGet(m.group_texts, i), "")
    else:
        return default


def groupdict(m, default):
    """A string-keyed map of named groups to their text (or `default`).

    # Examples
    ```osprey
    def show():
        m = unwrap_or(search("(?P<first>[a-z]+) (?P<last>[a-z]+)?", "ada ", 0), none_match()).match
        named = groupdict(m, "-")
        print(mapList(mapKeys(named), lambda name: f"{name}={unwrap_or(mapGet(named, name), "")}"))

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    ["first=ada", "last=-"]
    ```
    """
    return fold(range(1, len(m.names)), {}, lambda acc, i: gd_add(acc, m, i, default))


def gd_add(acc, m, i, default):
    """Add group i to the groupdict when it is named."""
    name = unwrap_or(listGet(m.names, i), "")
    if name == "":
        return acc
    else:
        return mapSet(acc, name, group_or(m, i, default))


def lastindex(m):
    """The group whose capture closed last, or 0 when none.

    # Examples
    ```osprey
    def show():
        both = unwrap_or(search("([a-z]+) ([a-z]+)", "ada lovelace", 0), none_match()).match
        print(f"{lastindex(both)} {lastindex(unwrap_or(match("[a-z]+", "ada", 0), none_match()).match)}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    2 0
    ```
    """
    return m.lastindex


def span(m):
    """The match's `[start, end]` span as a two-element list.

    # Examples
    ```osprey
    def show():
        m = unwrap_or(search("[0-9]+", "abc123", 0), none_match()).match
        print(f"{span(m)} {m.text}")

    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    [3, 6] 123
    ```
    """
    return [m.start, m.end]
