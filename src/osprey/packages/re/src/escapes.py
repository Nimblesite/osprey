# osprey: flavor=python
# osprey: namespace=re
# osprey: module=Escapes
"""Pattern-level escape handling: the fragment an escape compiles to.

`\\d \\D \\w \\W \\s \\S` become category classes, `\\A \\Z \\b \\B` become
assertions, `\\1`-`\\99` become backreferences (invalid when the group does
not exist) unless three octal digits make a literal, and everything else
decodes to a literal via `Charset.escape_cp`.
"""

from re import Charset, Program, Unicode

__all__ = ["parse_escape", "lit_frag", "cat_frag", "group_ref"]


def is_digit(cp):
    """Whether a code point is an ASCII digit."""
    return cp >= 48 and cp <= 57


def cat_frag(code):
    """A pattern-level category escape as a class instruction.

    # Examples
    ```osprey
    def show():
        one = cat_frag(1)
        print(f"{one.op} {one.a} {one.b} {toString(one.ranges)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    class 0 0 [[1, 0, 0]]
    ```
"""
    return Program.ins_class(0, 0, [Program.cat_piece(code)])


def lit_frag(cp, flags):
    """A literal: exact, or a one-codepoint class under IGNORECASE.

    # Examples
    ```osprey
    from re import Program

    def show():
        exact = lit_frag(97, 0)
        folded = lit_frag(97, Program.I_BIT)
        print(f"{exact.op} {exact.a} {exact.b} {toString(exact.ranges)} | {folded.op} {folded.a} {folded.b} {toString(folded.ranges)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    lit 97 0 [] | class 0 1 [[0, 97, 97]]
    ```
"""
    if Program.has(flags, Program.I_BIT):
        return Program.ins_class(0, 1, [Program.range_piece(cp, cp)])
    else:
        return Program.ins_lit(cp, 0)


def parse_escape(cps, i, n, flags, gs):
    """The fragment for the escape at `i`, plus the next index.

    # Examples
    ```osprey
    from re import Unicode
    from re import Program

    def described(result, show):
        match result:
            case Success(value=value):
                return show(value)
            case Error(message=message):
                return "error " + message

    def same(text):
        return text

    def show():
        gs = Program.GState(names={}, count=1, group_names=["", ""], widths={"1": 1}, behind=-1)
        shown = lambda r: join(mapList(r.frag, lambda i: f"{i.op} {i.a} {i.b}"), "; ") + f" next {r.next}"
        digit = described(parse_escape(Unicode.code_points("\\\\d+"), 0, 3, 0, gs), shown)
        boundary = described(parse_escape(Unicode.code_points("a\\\\bb"), 1, 4, 0, gs), shown)
        again = described(parse_escape(Unicode.code_points("(a)\\\\1"), 3, 6, 0, gs), shown)
        missing = described(parse_escape(Unicode.code_points("(a)\\\\2"), 3, 6, 0, gs), shown)
        dangling = described(parse_escape(Unicode.code_points("a\\\\"), 1, 2, 0, gs), shown)
        print(f"{digit}\\n{boundary}\\n{again}\\n{missing}\\n{dangling}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    class 0 0 next 2
    wb 1 0 next 3
    backref 1 0 next 5
    error invalid group reference 2 at position 4
    error bad escape (end of pattern) at position 1
    ```
"""
    if i + 1 >= n:
        return Program.fail("bad escape (end of pattern)", i)
    else:
        return escape_dispatch(cps, i, n, flags, gs)


def escape_dispatch(cps, i, n, flags, gs):
    """Dispatch on the escaped character."""
    c = Program.at(cps, i + 1)
    if c == 100 or c == 68 or c == 119 or c == 87 or c == 115 or c == 83:
        return Success(value=Program.PRes(frag=[cat_frag(Charset.cat_code(c))], next=i + 2, gs=gs))
    elif c == 65:
        return Success(value=Program.PRes(frag=[Program.ins("a_start")], next=i + 2, gs=gs))
    elif c == 90:
        return Success(value=Program.PRes(frag=[Program.ins_ab("eol", 0, 1)], next=i + 2, gs=gs))
    elif c == 98:
        return Success(value=Program.PRes(frag=[Program.ins_a("wb", 1)], next=i + 2, gs=gs))
    elif c == 66:
        return Success(value=Program.PRes(frag=[Program.ins_a("wb", 0)], next=i + 2, gs=gs))
    elif is_digit(c) and c != 48:
        return numbered(cps, i, n, flags, gs)
    else:
        return literal_escape(cps, i, n, flags, gs)


def numbered(cps, i, n, flags, gs):
    """`\\N` or `\\NN` as CPython's `sre_parse` reads it: three octal digits are a
    literal, otherwise one or two digits name a group."""
    first = Program.at(cps, i + 1) - 48
    second = Program.at(cps, i + 2) if i + 2 < n else -1
    if not is_digit(second):
        return backref(i, gs, first, 2, flags)
    elif Charset.is_octal(first + 48) and Charset.is_octal(second) and i + 3 < n and Charset.is_octal(Program.at(cps, i + 3)):
        return literal_escape(cps, i, n, flags, gs)
    else:
        return backref(i, gs, first * 10 + second - 48, 3, flags)


def backref(i, gs, gid, width, flags):
    """A numbered backreference `width` code points long, when the group exists."""
    if gid <= gs.count:
        return group_ref(gs, gid, i, i + width, flags)
    else:
        return Program.fail(f"invalid group reference {gid}", i + 1)


def group_ref(gs, gid, at, after, flags):
    """A backreference to the existing group `gid`, refused while that group is
    open or was defined in the enclosing lookbehind (CPython's `checkgroup` and
    `checklookbehindgroup`); under IGNORECASE it compares case-folded
    (`GROUPREF_IGNORE`).

    # Examples
    ```osprey
    from re import Program

    def show():
        gs = Program.GState(names={}, count=2, group_names=["", "", ""], widths={"1": 1}, behind=-1)
        match group_ref(gs, 1, 6, 8, 0):
            case Success(value=value):
                print(f"closed: next {value.next}")
            case Error(message=message):
                print(message)
        match group_ref(gs, 2, 6, 8, 0):
            case Success(value=value):
                print(f"next {value.next}")
            case Error(message=message):
                print(f"open: {message}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    closed: next 8
    open: cannot refer to an open group at position 6
    ```
"""
    ignore = 1 if Program.has(flags, Program.I_BIT) else 0
    if not mapContains(gs.widths, toString(gid)):
        return Program.fail("cannot refer to an open group", at)
    elif gs.behind >= 0 and gid > gs.behind:
        return Program.fail("cannot refer to group defined in the same lookbehind subpattern", after)
    else:
        return Success(value=Program.PRes(frag=[Program.ins_ab("backref", gid, ignore)], next=after, gs=gs))


def literal_escape(cps, i, n, flags, gs):
    """An escape that decodes to one literal code point."""
    match Charset.escape_cp(cps, i, n):
        case Error(message=message):
            return Error(message=message)
        case Success(value=value):
            cp = Program.pair_value(value)
            nxt = Program.pair_next(value, n)
            return Success(value=Program.PRes(frag=[lit_frag(cp, flags)], next=nxt, gs=gs))
