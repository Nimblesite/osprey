# osprey: flavor=python
# osprey: namespace=re
# osprey: module=Program
"""The compiled regular expression: a flat instruction list plus group data.

The parser emits `Ins` records into one `Program.code` list. `split`/`jmp`/
`lookahead`/`lookbehind` targets are absolute indices into that list, so a
fragment built for one position is shifted by `shift` when concatenated. The
instruction set is a backtracking VM (Thompson split/jmp, saves, assertions),
documented in the README's recursion-strategy section. Shared parse helpers
(`at`, `fail`, `has`), the flag bits and the group bookkeeping records live
here so every parser module imports them from one place.
"""

from re import Unicode

__all__ = [
    "Ins", "Program", "GState", "PRes", "ins", "ins_a", "ins_ab", "ins_class",
    "ins_lit", "shift", "append_match", "groups_len", "range_piece", "cat_piece",
    "at", "pair_value", "pair_next", "fail", "has", "concat", "add_bit", "drop_bits", "I_BIT", "M_BIT", "S_BIT", "X_BIT", "NameRead", "read_name",
]

I_BIT = 2
"""The IGNORECASE bit (2): literals and classes fold case.

    # Examples
    ```osprey
    def show():
        print(f"IGNORECASE is bit {I_BIT}: has({I_BIT}, {I_BIT}) is {has(I_BIT, I_BIT)}, has(0, {I_BIT}) is {has(0, I_BIT)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    IGNORECASE is bit 2: has(2, 2) is true, has(0, 2) is false
    ```
"""
M_BIT = 8
"""The MULTILINE bit (8): `^` and `$` also match at line boundaries.

    # Examples
    ```osprey
    def show():
        print(f"MULTILINE is bit {M_BIT}: add_bit(2, {M_BIT}) is {add_bit(2, M_BIT)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    MULTILINE is bit 8: add_bit(2, 8) is 10
    ```
"""
S_BIT = 16
"""The DOTALL bit (16): `.` also matches a newline.

    # Examples
    ```osprey
    def show():
        print(f"DOTALL is bit {S_BIT}: drop_bits({S_BIT}, {S_BIT}) is {drop_bits(S_BIT, S_BIT)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    DOTALL is bit 16: drop_bits(16, 16) is 0
    ```
"""
X_BIT = 64
"""The VERBOSE bit (64): pattern whitespace and `#` comments are skipped.

    # Examples
    ```osprey
    def show():
        print(f"VERBOSE is bit {X_BIT}: has({X_BIT} + 2, {X_BIT}) is {has(X_BIT + 2, X_BIT)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    VERBOSE is bit 64: has(64 + 2, 64) is true
    ```
"""


class Ins:
    """One VM instruction. `op` selects the meaning of `a`, `b` and `ranges`:
    lit (a=code point, b=ignorecase), any (a=dotall), class (a=negate,
    b=ignorecase, ranges=pieces), split/jmp/lookahead/lookbehind/atomic (a,b =
    pc targets or width), save (a=slot), bol/eol (a=multiline, eol.b=abs-end),
    wb (a=1 for \\b), backref (a=group), acc/match (none)."""
    op: str
    a: int
    b: int
    ranges: list[list[int]]


class Program:
    """A compiled pattern: its code, the number of capturing groups, the group
    name -> index map, and the name of each index ("" when unnamed)."""
    code: list[Ins]
    groups: int
    names: dict[str, int]
    group_names: list[str]


class GState:
    """Group bookkeeping: name -> index, the count, and name per index.

    `widths` maps each closed group's number, as text, to its fixed width (-1 when it varies), so
    a group missing from it is still open; `behind` is the group count where
    the outermost enclosing lookbehind began (-1 outside one). CPython refuses
    a reference to an open group or to one counted after `behind`."""
    names: dict[str, int]
    count: int
    group_names: list[str]
    widths: dict[str, int]
    behind: int


class PRes:
    """A parsed fragment: its instructions, the next pattern index, groups."""
    frag: list[Ins]
    next: int
    gs: GState


class NameRead:
    """A group name read from a pattern, and the terminator's index."""
    name: str
    next: int


def read_name(cps, j, n, term):
    """The string from `j` to `term`, and the terminator's index.

    # Examples
    ```osprey
    from re import Unicode

    def show():
        read = read_name(Unicode.code_points("year>\\\\d{4}"), 0, 10, 62)
        print(f"[{read.name}] ends at {read.next}; [{read_name([97, 98], 0, 2, 62).name}] ends at {read_name([97, 98], 0, 2, 62).next}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    [year] ends at 4; [ab] ends at 2
    ```
"""
    return read_name_from(cps, j, n, term, "")


def read_name_from(cps, j, n, term, acc):
    """Accumulate the name until `term` or the end."""
    if j >= n or at(cps, j) == term:
        return NameRead(name=acc, next=j)
    else:
        return read_name_from(cps, j + 1, n, term, acc + Unicode.utf8_of(at(cps, j)))


def at(xs, i):
    """Element `i` of an int list, or 0 past the end.

    # Examples
    ```osprey
    def show():
        print(f"{at([7, 9], 1)} {at([7], 1)} {at([], 0)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    9 0 0
    ```
"""
    return unwrap_or(listGet(xs, i), 0)


def pair_value(pair):
    """The value of a `[value, next]` parse pair.

    # Examples
    ```osprey
    def show():
        print(f"{pair_value([65, 2])} {pair_value([65])} {pair_value([])}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    65 65 0
    ```
"""
    return unwrap_or(listGet(pair, 0), 0)


def pair_next(pair, fallback):
    """Where a `[value, next]` parse pair stopped, or `fallback` past the end.

    # Examples
    ```osprey
    def show():
        print(f"{pair_next([65, 2], 9)} {pair_next([65], 9)} {pair_next([], 9)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    2 9 9
    ```
"""
    return unwrap_or(listGet(pair, 1), fallback)


def fail(msg, pos):
    """A parse error with CPython's `at position N` suffix.

    # Examples
    ```osprey
    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def same(text):
        return text

    def show():
        print(outcome(fail("missing ), unterminated subpattern", 0), same))
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    error missing ), unterminated subpattern at position 0
    ```
"""
    return Error(message=f"{msg} at position {pos}")


def has(flags, bit):
    """Whether a flag bit is set.

    # Examples
    ```osprey
    def show():
        print(f"{has(10, 8)} {has(10, 2)} {has(10, 16)} {has(0, 2)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    true true false false
    ```
"""
    return flags % (bit * 2) >= bit


def add_bit(flags, bit):
    """`flags | bit` without bitwise operators.

    # Examples
    ```osprey
    def show():
        print(f"{add_bit(8, 2)} {add_bit(10, 2)} {add_bit(8, 0)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    10 10 8
    ```
"""
    return flags if bit == 0 or has(flags, bit) else flags + bit


def drop_bits(flags, dele):
    """`flags & ~dele` without bitwise operators.

    # Examples
    ```osprey
    def show():
        print(f"{drop_bits(10, 2)} {drop_bits(10, 4)} {drop_bits(90, 82)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    8 10 8
    ```
"""
    return drop_step(drop_step(drop_step(drop_step(flags, dele, I_BIT), dele, M_BIT), dele, S_BIT), dele, X_BIT)


def drop_step(flags, dele, bit):
    """Drop one flag bit when both `dele` and `flags` have it set."""
    return flags - bit if has(dele, bit) and has(flags, bit) else flags


def ins(op):
    """An instruction with default zero arguments and no ranges.

    # Examples
    ```osprey
    def show():
        one = ins("match")
        print(f"{one.op} {one.a} {one.b} {toString(one.ranges)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    match 0 0 []
    ```
"""
    return Ins(op=op, a=0, b=0, ranges=[])


def ins_a(op, a):
    """An instruction with one int argument.

    # Examples
    ```osprey
    def show():
        one = ins_a("save", 2)
        print(f"{one.op} {one.a} {one.b}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    save 2 0
    ```
"""
    return Ins(op=op, a=a, b=0, ranges=[])


def ins_ab(op, a, b):
    """An instruction with two int arguments.

    # Examples
    ```osprey
    def show():
        one = ins_ab("split", 1, 4)
        print(f"{one.op} {one.a} {one.b}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    split 1 4
    ```
"""
    return Ins(op=op, a=a, b=b, ranges=[])


def ins_class(negate, icase, ranges):
    """A character-class instruction over class pieces.

    # Examples
    ```osprey
    def show():
        one = ins_class(1, 0, [range_piece(97, 122), cat_piece(3)])
        print(f"{one.op} negate={one.a} icase={one.b} {toString(one.ranges)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    class negate=1 icase=0 [[0, 97, 122], [3, 0, 0]]
    ```
"""
    return Ins(op="class", a=negate, b=icase, ranges=ranges)


def ins_lit(cp, icase):
    """A literal instruction.

    # Examples
    ```osprey
    def show():
        one = ins_lit(97, 1)
        print(f"{one.op} cp={one.a} icase={one.b}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    lit cp=97 icase=1
    ```
"""
    return Ins(op="lit", a=cp, b=icase, ranges=[])


def shift(frag, delta):
    """Rebase a fragment's internal pc targets by `delta`.

    # Examples
    ```osprey
    def show():
        branch = [ins_ab("split", 1, 3), ins_lit(97, 0), ins_a("jmp", 0)]
        moved = join(mapList(shift(branch, 5), lambda i: f"{i.op} {i.a} {i.b}"), "; ")
        kept = join(mapList(shift(branch, 0), lambda i: f"{i.op} {i.a} {i.b}"), "; ")
        print(f"{moved} | {kept}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    split 6 8; lit 97 0; jmp 5 0 | split 1 3; lit 97 0; jmp 0 0
    ```
"""
    if delta == 0:
        return frag
    else:
        return mapList(frag, lambda i: shift_ins(i, delta))


def shift_ins(i, delta):
    """One instruction with its pc-target fields shifted by `delta`."""
    if i.op == "split":
        return Ins(op=i.op, a=i.a + delta, b=i.b + delta, ranges=i.ranges)
    elif i.op == "jmp" or i.op == "lookahead" or i.op == "lookbehind" or i.op == "lookbehind_not" or i.op == "atomic":
        return Ins(op=i.op, a=i.a + delta, b=i.b, ranges=i.ranges)
    else:
        return i


def concat(left, right):
    """Concatenate fragments, rebasing every target in the right fragment.

    # Examples
    ```osprey
    def show():
        print(join(mapList(concat([ins_a("jmp", 1)], [ins_ab("split", 0, 0)]), lambda i: f"{i.op} {i.a} {i.b}"), "; "))
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    jmp 1 0; split 1 1
    ```
"""
    return listConcat(left, shift(right, len(left)))


def append_match(frag):
    """Append the accept instruction for the whole pattern.

    # Examples
    ```osprey
    def show():
        print(join(mapList(append_match([ins_lit(97, 0)]), lambda i: f"{i.op} {i.a} {i.b}"), "; "))
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    lit 97 0; match 0 0
    ```
"""
    return listAppend(frag, ins("match"))


def groups_len(prog):
    """The number of capture slots: one start/end pair per group.

    # Examples
    ```osprey
    def show():
        two = Program(code=[], groups=2, names={}, group_names=[])
        print(f"{groups_len(two)} slots for 2 groups, {groups_len(update(two, groups=0))} for the whole match alone")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    6 slots for 2 groups, 2 for the whole match alone
    ```
"""
    return 2 * prog.groups + 2


def range_piece(lo, hi):
    """A character-range class piece `[0, lo, hi]`.

    # Examples
    ```osprey
    def show():
        print(f"{toString(range_piece(97, 122))} {toString(range_piece(65, 65))}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    [0, 97, 122] [0, 65, 65]
    ```
"""
    return [0, lo, hi]


def cat_piece(code):
    """A category class piece `[code, 0, 0]`: digit/word/space, negated when
    the code is negative.

    # Examples
    ```osprey
    def show():
        print(f"{toString(cat_piece(1))} {toString(cat_piece(-2))}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    [1, 0, 0] [-2, 0, 0]
    ```
"""
    return [code, 0, 0]
