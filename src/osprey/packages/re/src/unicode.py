# osprey: flavor=python
# osprey: namespace=re
# osprey: module=Unicode
"""Code point decoding and Unicode classification for the regex matcher.

Strings are UTF-8; the matcher works over code points. `code_points` decodes
a string once, `text_of` rebuilds a span's text, and the `is_*`/`fold_*`
functions classify a code point against the range tables in `re.Tables`
(generated from CPython 3.12 by src/osprey/packages/re/oracle/re.cpython). Implements the
Unicode-awareness the brief requires: `\\d` is any Unicode decimal digit,
`\\w` any alphanumeric plus underscore, `\\s` any Unicode whitespace.
"""

from re import Tables

__all__ = [
    "at", "at_str", "code_points", "text_of", "in_ranges", "fold_lower",
    "fold_upper", "next_case", "is_digit", "is_word", "is_space", "is_newline", "utf8_of",
]


def at(xs, i):
    """Element `i` of an int list, or 0 past the end.

    # Examples
    ```osprey
    def show():
        print(f"{at([65, 233], 1)} {at([65], 1)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    233 0
    ```
"""
    return unwrap_or(listGet(xs, i), 0)


def at_str(xs, i):
    """Element `i` of a string list, or "" past the end.

    # Examples
    ```osprey
    def show():
        print(f"[{at_str(["a", "b"], 1)}] [{at_str(["a"], 1)}]")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    [b] []
    ```
"""
    return unwrap_or(listGet(xs, i), "")


def step_cps(s, i, acc):
    """Decode the code points of `s` starting at byte `i`."""
    if i >= len(s):
        return acc
    else:
        cp = unwrap_or(codePointAt(s, i), 65533)
        w = unwrap_or(codePointWidth(cp), 1)
        return step_cps(s, i + w, listAppend(acc, cp))


def code_points(s):
    """The code points of a string, in order.

    # Examples
    ```osprey
    def show():
        print(f"{toString(code_points("Aé"))} {toString(code_points(""))}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    [65, 233] []
    ```
"""
    return step_cps(s, 0, [])


def text_of(cps, start, end):
    """The string made of code points cps[start:end].

    # Examples
    ```osprey
    def show():
        cps = code_points("héllo")
        print(f"[{text_of(cps, 1, 3)}] [{text_of(cps, 0, 0)}]")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    [él] []
    ```
"""
    return text_of_from(cps, start, end, "")


def text_of_from(cps, i, end, acc):
    """Append cps[i:end] to `acc` as a string."""
    if i >= end:
        return acc
    else:
        return text_of_from(cps, i + 1, end, acc + utf8_of(at(cps, i)))


def utf8_of(cp):
    """The one-code-point string for `cp`, or U+FFFD for an invalid value.

    # Examples
    ```osprey
    def show():
        print(f"{utf8_of(233)} {utf8_of(128512)} {utf8_of(1114112)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    é 😀 �
    ```
"""
    return unwrap_or(fromCodePoint(cp), "\uFFFD")


def in_ranges(ranges, cp):
    """Whether code point `cp` falls in one of the inclusive [lo, hi] ranges.

    # Examples
    ```osprey
    def show():
        print(f"{in_ranges([[48, 57], [1632, 1641]], 53)} {in_ranges([[48, 57]], 1633)} {in_ranges([], 53)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    true false false
    ```
"""
    return ranges_hit(ranges, cp, 0)


def ranges_hit(ranges, cp, i):
    """Scan ranges[i:] for a range containing `cp`."""
    if i >= len(ranges):
        return False
    else:
        r = unwrap_or(listGet(ranges, i), [0, 0])
        return cp >= at(r, 0) and cp <= at(r, 1) or ranges_hit(ranges, cp, i + 1)


def fold_bsearch(pairs, cp, lo, hi):
    """Binary search the sorted [cp, folded] pairs; `cp` itself when absent."""
    if lo >= hi:
        return cp
    else:
        mid = intDiv(lo + hi, 2)
        p = unwrap_or(listGet(pairs, mid), [0, 0])
        key = at(p, 0)
        if cp == key:
            return at(p, 1)
        elif cp < key:
            return fold_bsearch(pairs, cp, lo, mid)
        else:
            return fold_bsearch(pairs, cp, mid + 1, hi)


def fold_lower(cp):
    """The simple lowercase of `cp`, itself when it has none.

    # Examples
    ```osprey
    def show():
        print(f"{fold_lower(65)} {fold_lower(201)} {fold_lower(97)} {fold_lower(48)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    97 233 97 48
    ```
"""
    return fold_bsearch(Tables.LOWER, cp, 0, len(Tables.LOWER))


def fold_upper(cp):
    """The simple uppercase of `cp`, itself when it has none.

    # Examples
    ```osprey
    def show():
        print(f"{fold_upper(97)} {fold_upper(233)} {fold_upper(65)} {fold_upper(46)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    65 201 65 46
    ```
"""
    return fold_bsearch(Tables.UPPER, cp, 0, len(Tables.UPPER))


def next_case(cp):
    """The next lowercase character that shares `cp`'s uppercase, itself when
    none does; three applications return to `cp` in every ring of three.

    # Examples
    ```osprey
    def show():
        print(f"{next_case(115)} {next_case(383)} {next_case(97)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    383 115 97
    ```
"""
    return fold_bsearch(Tables.NEXT_CASE, cp, 0, len(Tables.NEXT_CASE))


def is_digit(cp):
    """Whether `cp` is a Unicode decimal digit (`\\d`).

    # Examples
    ```osprey
    def show():
        print(f"{is_digit(53)} {is_digit(1633)} {is_digit(65)}")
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
    return in_ranges(Tables.DIGITS, cp)


def is_word(cp):
    """Whether `cp` is a Unicode word character (`\\w`).

    # Examples
    ```osprey
    def show():
        print(f"{is_word(95)} {is_word(233)} {is_word(32)}")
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
    return in_ranges(Tables.WORDS, cp)


def is_space(cp):
    """Whether `cp` is Unicode whitespace (`\\s`).

    # Examples
    ```osprey
    def show():
        print(f"{is_space(32)} {is_space(160)} {is_space(65)}")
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
    return in_ranges(Tables.SPACES, cp)


def is_newline(cp):
    """Whether `cp` is U+000A, the only codepoint anchors treat as a line end.

    # Examples
    ```osprey
    def show():
        print(f"{is_newline(10)} {is_newline(13)}")
    match attempt(show):
        case Success(_):
            pass
        case Error(message=e):
            print(e)
    ```
    ```output
    true false
    ```
"""
    return cp == 10
