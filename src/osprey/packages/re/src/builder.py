# osprey: flavor=python
# osprey: namespace=re
# osprey: module=Builder
"""Quantifier, alternation and sub-run fragment builders.

Each builder wraps an instruction fragment in the split/jmp shape that the
backtracking matcher in `Engine` executes: greedy quantifiers prefer the body,
lazy ones prefer the exit, and alternation tries the left branch first —
CPython's leftmost-first semantics.
"""

from re import Program

__all__ = ["repeat_frag", "alt_frag", "sub_run_frag"]


def repeat_frag(body, mn, mx, greedy):
    """Wrap `body` in a greedy or lazy quantifier (mx = -1 means unbounded).

    # Examples
    ```osprey
    from re import Program

    def show():
        a = [Program.ins_lit(97, 0)]
        greedy = join(mapList(repeat_frag(a, 0, -1, True), lambda i: f"{i.op} {i.a} {i.b}"), "; ")
        lazy = join(mapList(repeat_frag(a, 0, -1, False), lambda i: f"{i.op} {i.a} {i.b}"), "; ")
        twice_or_thrice = join(mapList(repeat_frag(a, 2, 3, True), lambda i: f"{i.op} {i.a} {i.b}"), "; ")
        print(f"{greedy} | {lazy} | {twice_or_thrice}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    split 1 3; lit 97 0; jmp 0 0 | split 3 1; lit 97 0; jmp 0 0 | lit 97 0; lit 97 0; split 3 4; lit 97 0
    ```
"""
    if mx == -1 and mn == 0:
        return star_frag(body, greedy)
    elif mx == -1 and mn == 1:
        return plus_frag(body, greedy)
    elif mn == 0 and mx == 1:
        return opt_frag(body, greedy)
    else:
        return count_frag(body, mn, mx, greedy)


def sub_run_frag(op, body, operand):
    """`body` behind the instruction `op`, which runs it on its own up to `acc`;
    the main run then takes the jump past it.

    # Examples
    ```osprey
    from re import Program

    def show():
        print(join(mapList(sub_run_frag("atomic", [Program.ins_lit(97, 0)], 0), lambda i: f"{i.op} {i.a} {i.b}"), "; "))
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    atomic 2 0; jmp 4 0; lit 97 0; acc 0 0
    ```
"""
    head = [Program.ins_ab(op, 2, operand), Program.ins_a("jmp", len(body) + 3)]
    return listConcat(head, listAppend(Program.shift(body, 2), Program.ins("acc")))


def split_to(greedy, target):
    """A split that prefers `target` when greedy and falls past it when lazy."""
    return [Program.ins_ab("split", 1, target)] if greedy else [Program.ins_ab("split", target, 1)]


def star_frag(body, greedy):
    """`body*`: a split that prefers the body (greedy) or the exit (lazy)."""
    head = split_to(greedy, len(body) + 2)
    return listAppend(Program.concat(head, body), Program.ins_a("jmp", 0))


def plus_frag(body, greedy):
    """`body+`: the body once, then `body*`."""
    return Program.concat(body, star_frag(body, greedy))


def opt_frag(body, greedy):
    """`body?`: body once or not at all."""
    return Program.concat(split_to(greedy, len(body) + 1), body)


def count_frag(body, mn, mx, greedy):
    """`body{mn,mx}`: mn copies, then up to mx-mn optional copies."""
    if mn == 0:
        return star_frag(body, greedy) if mx == -1 else opt_range_frag(body, mx, greedy)
    else:
        return Program.concat(body, count_frag(body, mn - 1, -1 if mx == -1 else mx - 1, greedy))


def opt_range_frag(body, mx, greedy):
    """`body{0,mx}`: at most mx copies of the body."""
    if mx == 0:
        return []
    else:
        return Program.concat(split_to(greedy, len(body) + 1), Program.concat(body, opt_range_frag(body, mx - 1, greedy)))


def alt_frag(l, r):
    """`l|r`: try `l`, backtrack to `r`.

    # Examples
    ```osprey
    from re import Program

    def show():
        either = join(mapList(alt_frag([Program.ins_lit(97, 0)], [Program.ins_lit(98, 0)]), lambda i: f"{i.op} {i.a} {i.b}"), "; ")
        print(either)
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    split 1 3; lit 97 0; jmp 4 0; lit 98 0
    ```
"""
    return listConcat([Program.ins_ab("split", 1, len(l) + 2)], listConcat(Program.shift(l, 1), listConcat([Program.ins_a("jmp", len(l) + len(r) + 2)], Program.shift(r, len(l) + 2))))
