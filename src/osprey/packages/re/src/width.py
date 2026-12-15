# osprey: flavor=python
# osprey: namespace=re
# osprey: module=Width
"""Fixed-width analysis for lookbehind assertions.

`frag_width` reads the width off the compiled fragment, as CPython's
`SubPattern.getwidth` reads it off the parsed pattern: every path through the
fragment must reach each instruction having matched the same number of code
points. Branches of unequal width and repeats that add width disagree where
they join, so the fragment is variable-width.
"""

from re import Program

__all__ = ["frag_width"]


class Walk:
    """Code points matched on arrival at each pc (its text is the key), and
    whether all paths agree."""
    seen: dict[str, int]
    fixed: bool


def frag_width(frag, widths):
    """The number of code points `frag` always matches, or -1 when it varies.
    `widths` holds the width of each closed group, for backreferences.

    # Examples
    ```osprey
    from re import Builder, Program

    def show():
        a = [Program.ins_lit(97, 0)]
        aa = Program.concat(a, a)
        same = frag_width(Builder.alt_frag(aa, aa), {})
        unequal = frag_width(Builder.alt_frag(a, aa), {})
        star = frag_width(Builder.repeat_frag(a, 0, -1, True), {})
        again = frag_width([Program.ins_a("backref", 1)], {"1": 3})
        print(f"{same} {unequal} {star} {again}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    2 -1 -1 3
    ```
"""
    walk = fold(range(len(frag)), Walk(seen={"0": 0}, fixed=True), lambda acc, pc: visit(acc, frag, pc, widths))
    return unwrap_or(mapGet(walk.seen, toString(len(frag))), 0) if walk.fixed else -1


def visit(walk, frag, pc, widths):
    """Carry the width at `pc` to every instruction that follows it. A pc no
    path reached is an assertion's body, which matches nothing itself."""
    match mapGet(walk.seen, toString(pc)):
        case Error(_):
            return walk
        case Success(value=width):
            return follow(walk, unwrap_or(listGet(frag, pc), Program.ins("acc")), pc, width, widths)


def follow(walk, ins, pc, width, widths):
    """Arrive at each successor of the instruction at `pc`."""
    if ins.op == "split":
        return arrive(arrive(walk, ins.a, width), ins.b, width)
    elif ins.op == "jmp" or ins.op == "atomic":
        return arrive(walk, ins.a, width)
    elif ins.op == "lit" or ins.op == "any" or ins.op == "class":
        return arrive(walk, pc + 1, width + 1)
    elif ins.op == "backref":
        group = unwrap_or(mapGet(widths, toString(ins.a)), -1)
        return arrive(walk, pc + 1, width + group) if group >= 0 else Walk(seen=walk.seen, fixed=False)
    else:
        return arrive(walk, pc + 1, width)


def arrive(walk, pc, width):
    """Record the width at `pc`; a second path with another width breaks it."""
    known = unwrap_or(mapGet(walk.seen, toString(pc)), width)
    return Walk(seen=mapSet(walk.seen, toString(pc), known), fixed=walk.fixed and known == width)
