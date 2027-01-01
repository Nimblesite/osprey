# osprey: flavor=python
# osprey: namespace=re
# osprey: module=Flags
"""Inline flag groups `(?i)`, `(?im)`, `(?i:...)`, `(?-i:...)`, `(?i-m:...)`.

`scan_global_flags` consumes leading `(?flags)` groups (CPython only allows
those at the very start of the pattern); `parse_flag_group` parses any flag
group the parser meets, so a non-leading global group raises "global flags
not at the start of the expression" with CPython's message and position.
The IGNORECASE/MULTILINE/DOTALL/VERBOSE flags are supported, and `u` (UNICODE,
already every str pattern's mode) is accepted as a no-op; `L` is refused with
CPython's str-pattern message. The `a` (ASCII) flag is reported as "unknown flag"
(a documented divergence).
"""

from re import Program

__all__ = ["parse_flag_group", "scan_global_flags", "flag_bit", "FlagGroup", "is_alpha", "LOCALE_FLAG"]

U_BIT = 32
"""CPython's `re.UNICODE`: the default for str patterns, so no matcher reads it."""

LOCALE_FLAG = 76
"""`L`, which CPython refuses on a str pattern.

    # Examples
    ```osprey
    def show():
        print(f"{LOCALE_FLAG} sets bit {flag_bit(LOCALE_FLAG)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    76 sets bit 0
    ```
"""


class FlagGroup:
    """A parsed flag group: global or scoped, the add/drop bits, the next index."""
    kind: str
    add: int
    dele: int
    next: int


def is_alpha(cp):
    """Whether a code point is an ASCII letter.

    # Examples
    ```osprey
    def show():
        print(f"{is_alpha(65)} {is_alpha(122)} {is_alpha(48)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    true true false
    ```
"""
    return (cp >= 65 and cp <= 90) or (cp >= 97 and cp <= 122)


def flag_bit(ch):
    """The flag bit for `i`, `m`, `s` or `x`, or 0.

    # Examples
    ```osprey
    def show():
        print(f"{flag_bit(105)} {flag_bit(109)} {flag_bit(115)} {flag_bit(120)} {flag_bit(97)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    2 8 16 64 0
    ```
"""
    if ch == 105:
        return Program.I_BIT
    elif ch == 109:
        return Program.M_BIT
    elif ch == 115:
        return Program.S_BIT
    elif ch == 120:
        return Program.X_BIT
    elif ch == 117:
        return U_BIT
    else:
        return 0


def read_flag_run(cps, j, n):
    """[bits, stop]: the flag bits of the run at `j`, and where it stopped."""
    return read_flag_run_from(cps, j, n, 0)


def read_flag_run_from(cps, j, n, acc):
    """Accumulate flag bits from `j`."""
    if j < n and flag_bit(Program.at(cps, j)) != 0:
        return read_flag_run_from(cps, j + 1, n, Program.add_bit(acc, flag_bit(Program.at(cps, j))))
    else:
        return [acc, j]


def parse_flag_group(cps, i, n):
    """Parse the flag group at `i` (where cps[i+1] is `?`).

    # Examples
    ```osprey
    from re import Unicode

    def outcome(result, show):
        match result:
            case Success(value=value):
                return "ok " + show(value)
            case Error(message=message):
                return "error " + message

    def show():
        shown = lambda g: f"{g.kind} add={g.add} dele={g.dele} next={g.next}"
        whole = outcome(parse_flag_group(Unicode.code_points("(?i)"), 0, 4), shown)
        scoped_group = outcome(parse_flag_group(Unicode.code_points("(?i-m:x)"), 0, 7), shown)
        unknown = outcome(parse_flag_group(Unicode.code_points("(?a)"), 0, 4), shown)
        print(f"{whole}\\n{scoped_group}\\n{unknown}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    ok global add=2 dele=0 next=4
    ok scoped add=2 dele=8 next=6
    error unknown flag at position 2
    ```
"""
    if Program.at(cps, i + 2) == 45:
        return del_group(cps, i + 3, n, 0)
    else:
        return add_group(cps, i, i + 2, n)


def flag_group_error(c, k, n, missing):
    """Report a missing delimiter or unknown flag at the end of a flag run."""
    if k >= n:
        return Program.fail(missing, k)
    elif is_alpha(c):
        return Program.fail("unknown flag", k)
    else:
        return Program.fail(missing, k)


def add_group(cps, _i, j, n):
    """Parse `(?flags...)` starting its flag run at `j`."""
    run = read_flag_run(cps, j, n)
    add = Program.pair_value(run)
    k = Program.pair_next(run, j)
    c = Program.at(cps, k)
    if c == 41:
        return Success(value=FlagGroup(kind="global", add=add, dele=0, next=k + 1))
    elif c == 58:
        return Success(value=FlagGroup(kind="scoped", add=add, dele=0, next=k + 1))
    elif c == 45:
        return del_group(cps, k + 1, n, add)
    elif c == LOCALE_FLAG:
        return Program.fail("bad inline flags: cannot use 'L' flag with a str pattern", k + 1)
    else:
        return flag_group_error(c, k, n, "missing -, : or )")


def del_group(cps, j, n, add):
    """Parse the `-flags:` tail of a flag group."""
    run = read_flag_run(cps, j, n)
    dele = Program.pair_value(run)
    k = Program.pair_next(run, j)
    c = Program.at(cps, k)
    if k == j and not is_alpha(c):
        return Program.fail("missing flag", k)
    elif type_flag_at(cps, j, k + 1) >= 0:
        return Program.fail("bad inline flags: cannot turn off flags 'a', 'u' and 'L'", type_flag_at(cps, j, k + 1) + 1)
    elif c == 58:
        return Success(value=FlagGroup(kind="scoped", add=add, dele=dele, next=k + 1))
    else:
        return flag_group_error(c, k, n, "missing :")


def type_flag_at(cps, j, stop):
    """The index of the first `a`, `u` or `L` in cps[j:stop], or -1: type flags
    cannot be turned off."""
    c = Program.at(cps, j)
    if j >= stop:
        return -1
    elif c == 97 or c == 117 or c == LOCALE_FLAG:
        return j
    else:
        return type_flag_at(cps, j + 1, stop)


def scan_global_flags(cps, i, n, flags):
    """Consume leading `(?flags)` groups; return [flags, next].

    # Examples
    ```osprey
    from re import Unicode

    def show():
        leading = scan_global_flags(Unicode.code_points("(?i)(?m)ab"), 0, 10, 0)
        later = scan_global_flags(Unicode.code_points("a(?i)"), 0, 5, 0)
        print(f"{toString(leading)} {toString(later)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    [10, 8] [0, 0]
    ```
"""
    if is_global_group(cps, i, n):
        run = read_flag_run(cps, i + 2, n)
        add = Program.pair_value(run)
        k = Program.pair_next(run, i + 2)
        return scan_global_flags(cps, k + 1, n, Program.add_bit(flags, add))
    else:
        return [flags, i]


def is_global_group(cps, i, n):
    """Whether cps[i:] starts with a complete `(?flags)` group."""
    if i + 2 >= n or Program.at(cps, i) != 40 or Program.at(cps, i + 1) != 63:
        return False
    else:
        run = read_flag_run(cps, i + 2, n)
        return Program.at(cps, Program.pair_next(run, i + 2)) == 41 and Program.pair_value(run) != 0
