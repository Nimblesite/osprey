# osprey: flavor=python
# osprey: namespace=tiktoken
# osprey: module=Unicode
"""Code point classification, iteration, ordering and UTF-8.

The pre-tokenizers classify code points as letter, number, whitespace or
punctuation exactly as the `regex` module (and the Rust core) do: \p{L} and
\p{N} are the general categories, \\s is the White_Space property. The range
tables in `tiktoken.Tables` were generated from that module; outside their
covered blocks a code point classifies as punctuation, which the README
documents. UTF-8 decoding follows CPython's `errors` semantics: `replace`
writes one U+FFFD per maximal subpart of an ill-formed sequence, `ignore`
drops it, `strict` fails. U+0000 cannot appear in an Osprey string, so
decoding it returns Error rather than corrupt the output.
"""

from tiktoken import Tables

__all__ = [
    "at", "at_str", "at_list", "max_int", "min_int", "code_points", "text_of", "cp_len",
    "is_letter", "is_number", "is_space", "is_other", "class_of",
    "utf8_of_cp", "utf8_range", "utf8_text", "decode_utf8", "cmp_text",
    "ints_text", "map_indexed",
]


def map_indexed(xs, read):
    """`xs` rebuilt with its indices: element `i` of the result is `read(i)`.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.map_indexed([10, 20], lambda i: i)} {Unicode.map_indexed([], lambda i: i)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [0, 1] []
    ```
    """
    return toList(map(range(len(xs)), read))


def at(xs, i):
    """Element i of an int list, or 0 past the end: the scanners' safe read.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.at([5, 6], 1)} {Unicode.at([5, 6], 9)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    6 0
    ```
    """
    return unwrap_or(listGet(xs, i), 0)


def at_str(xs, i):
    """Element i of a string list, or "" past the end.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"[{Unicode.at_str(["a", "b"], 1)}] [{Unicode.at_str(["a"], 1)}]")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [b] []
    ```
    """
    return unwrap_or(listGet(xs, i), "")


def at_list(xs, i):
    """Element i of a list whose elements are byte lists, or [] past the end.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.at_list([[1]], 0)} {Unicode.at_list([[1]], 1)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [1] []
    ```
    """
    return unwrap_or(listGet(xs, i), [])


def max_int(a, b):
    """The larger of two ints.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.max_int(3, 7)} {Unicode.max_int(-1, -5)} {Unicode.max_int(2, 2)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    7 -1 2
    ```
    """
    return a if a > b else b


def min_int(a, b):
    """The smaller of two ints.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.min_int(3, 7)} {Unicode.min_int(-1, -5)} {Unicode.min_int(2, 2)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    3 -5 2
    ```
    """
    return a if a < b else b


def code_points(s):
    """The code points of a string, in order.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.code_points("hé")} {Unicode.code_points("")}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [104, 233] []
    ```
    """
    return walk_cps(s, 0, [])


def walk_cps(s, i, acc):
    if i >= len(s):
        return acc
    else:
        cp = unwrap_or(codePointAt(s, i), 63)
        return walk_cps(s, i + unwrap_or(codePointWidth(cp), 1), listAppend(acc, cp))


def cp_len(s):
    """How many code points a string has.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.cp_len("hé")} {len("hé")} {Unicode.cp_len("")}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    2 3 0
    ```
    """
    return len(code_points(s))


def text_of(cps):
    """The string a code point list spells.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"[{Unicode.text_of([104, 233])}] [{Unicode.text_of([])}] [{Unicode.text_of([0])}]")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [hé] [] [?]
    ```
    """
    return fold(range(len(cps)), "", lambda acc, i: acc + unwrap_or(fromCodePoint(at(cps, i)), "?"))


def in_ranges(ranges, cp, lo, hi):
    """Whether cp lies in one of the sorted inclusive [lo, hi] ranges, by binary search."""
    if lo > hi:
        return False
    else:
        mid = (lo + hi) // 2
        r = unwrap_or(listGet(ranges, mid), [0, 0])
        if cp < at(r, 0):
            return in_ranges(ranges, cp, lo, mid - 1)
        elif cp > at(r, 1):
            return in_ranges(ranges, cp, mid + 1, hi)
        else:
            return True


def is_letter(cp):
    """\\p{L}: a Unicode letter (general category L*).

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.is_letter(65)} {Unicode.is_letter(233)} {Unicode.is_letter(32)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    true true false
    ```
    """
    return in_ranges(Tables.LETTER_RANGES, cp, 0, len(Tables.LETTER_RANGES) - 1)


def is_number(cp):
    """\\p{N}: a Unicode number (general category N*).

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.is_number(48)} {Unicode.is_number(1632)} {Unicode.is_number(65)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    true true false
    ```
    """
    return in_ranges(Tables.NUMBER_RANGES, cp, 0, len(Tables.NUMBER_RANGES) - 1)


def is_space(cp):
    """\\s: Unicode White_Space.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.is_space(32)} {Unicode.is_space(160)} {Unicode.is_space(65)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    true true false
    ```
    """
    return in_ranges(Tables.SPACE_RANGES, cp, 0, len(Tables.SPACE_RANGES) - 1)


def is_other(cp):
    """The pre-tokenizers' fourth class: anything but whitespace, letter or number.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.is_other(33)} {Unicode.is_other(32)} {Unicode.is_other(65)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    true false false
    ```
    """
    return not (is_letter(cp) or is_number(cp) or is_space(cp))


def class_of(cp):
    """0 letter, 1 number, 2 space, 3 other.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.class_of(65)} {Unicode.class_of(48)} {Unicode.class_of(32)} {Unicode.class_of(33)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    0 1 2 3
    ```
    """
    if is_letter(cp):
        return 0
    elif is_number(cp):
        return 1
    elif is_space(cp):
        return 2
    else:
        return 3


def utf8_of_cp(cp, acc):
    """The UTF-8 bytes of one code point, appended to acc.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.utf8_of_cp(233, [104])} {Unicode.utf8_of_cp(65, [])} {Unicode.utf8_of_cp(128512, [])}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [104, 195, 169] [65] [240, 159, 152, 128]
    ```
    """
    if cp < 128:
        return listAppend(acc, cp)
    elif cp < 2048:
        return listAppend(listAppend(acc, 192 + cp // 64), 128 + cp % 64)
    elif cp < 65536:
        return listAppend(listAppend(listAppend(acc, 224 + cp // 4096), 128 + cp % 4096 // 64), 128 + cp % 64)
    else:
        rem = cp % 262144
        return listAppend(
            listAppend(
                listAppend(listAppend(acc, 240 + cp // 262144), 128 + rem // 4096),
                128 + rem % 4096 // 64,
            ),
            128 + rem % 64,
        )


def utf8_range(cps, start, stop):
    """The UTF-8 bytes of the code points cps[start:stop].

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        cps = Unicode.code_points("hé")
        print(f"{Unicode.utf8_range(cps, 0, 2)} {Unicode.utf8_range(cps, 1, 2)} {Unicode.utf8_range(cps, 0, 0)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [104, 195, 169] [195, 169] []
    ```
    """
    return fold(range(start, stop), [], lambda acc, i: utf8_of_cp(at(cps, i), acc))


def utf8_text(s):
    """The UTF-8 bytes of a string.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.utf8_text("h")} {Unicode.utf8_text("é")} {Unicode.utf8_text("")}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [104] [195, 169] []
    ```
    """
    return utf8_range(code_points(s), 0, cp_len(s))


def ints_text(values):
    """`[1, 2, 3]`: an int list as Python prints it.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.ints_text([1, 2, 3])} {Unicode.ints_text([])}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [1, 2, 3] []
    ```
    """
    return "[" + join(map_indexed(values, lambda i: toString(at(values, i))), ", ") + "]"


class Chunk:
    """One decode step's output text and the byte it resumes at."""
    text: str
    next: int


def decode_utf8(octets, errors):
    """Decode UTF-8 bytes like CPython: `replace` writes U+FFFD per maximal
    subpart, `ignore` drops them, `strict` errors; unknown handlers error.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.decode_utf8([104, 195], "replace")} {Unicode.decode_utf8([104, 195], "ignore")}\\n{Unicode.decode_utf8([104, 195], "strict")} {Unicode.decode_utf8([104], "bogus")}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(h�) Success(h)
    Failure('utf-8' codec can't decode byte sequence at 1) Failure(unknown error handler name 'bogus')
    ```
    """
    if errors != "replace" and errors != "ignore" and errors != "strict":
        return Failure(error=f"unknown error handler name '{errors}'")
    else:
        return decode_chunks(octets, 0, "", errors)


def decode_chunks(octets, i, acc, errors):
    if i >= len(octets):
        return Success(value=acc)
    else:
        match decode_one(octets, i, errors):
            case Success(value=value):
                return decode_chunks(octets, value.next, acc + value.text, errors)
            case Failure(error=message):
                return Failure(error=message)


def decode_one(octets, i, errors):
    """Decode the sequence starting at byte i: one code point, or the maximal
    subpart of an ill-formed one."""
    b = at(octets, i)
    if b < 128:
        return ascii_chunk(b, i)
    elif b >= 194 and b <= 223:
        return decode_two(octets, i, errors)
    elif b >= 224 and b <= 239:
        return decode_three(octets, i, errors)
    elif b >= 240 and b <= 244:
        return decode_four(octets, i, errors)
    else:
        return malformed(octets, i, i + 1, errors)


def ascii_chunk(b, i):
    """A one-byte code point; U+0000 is unrepresentable and errors."""
    if b == 0:
        return Failure(error="cannot decode U+0000: an Osprey string cannot hold NUL")
    else:
        return Success(value=Chunk(text=unwrap_or(fromCodePoint(b), "?"), next=i + 1))


def decode_two(octets, i, errors):
    return decode_sequence(octets, i, errors, 2, 192)


def decode_three(octets, i, errors):
    return decode_sequence(octets, i, errors, 3, 224)


def decode_four(octets, i, errors):
    return decode_sequence(octets, i, errors, 4, 240)


def decode_sequence(octets, i, errors, width, lead):
    b = at(octets, i)
    lo = 128 if width == 2 else second_lo(b)
    hi = 191 if width == 2 else second_hi(b)
    if not bounded_at(octets, i + 1, lo, hi):
        return malformed(octets, i, i + 1, errors)
    else:
        return decode_tail(octets, i, errors, width, 2, (b - lead) * 64 + at(octets, i + 1) - 128)


def decode_tail(octets, i, errors, width, consumed, cp):
    if consumed >= width:
        return Success(value=Chunk(text=unwrap_or(fromCodePoint(cp), "?"), next=i + width))
    elif not continuation_at(octets, i + consumed):
        return malformed(octets, i, i + consumed, errors)
    else:
        return decode_tail(octets, i, errors, width, consumed + 1, cp * 64 + at(octets, i + consumed) - 128)


def continuation_at(octets, i):
    """Whether byte i exists and is a continuation byte (0x80..0xBF)."""
    return i < len(octets) and at(octets, i) >= 128 and at(octets, i) <= 191


def bounded_at(octets, i, lo, hi):
    """Whether byte i exists and lies in lo..hi (a lead byte's valid second byte)."""
    return i < len(octets) and at(octets, i) >= lo and at(octets, i) <= hi


def second_lo(b):
    """The lowest valid second byte for a multi-byte lead."""
    if b == 224:
        return 160
    elif b == 237:
        return 128
    elif b == 240:
        return 144
    else:
        return 128


def second_hi(b):
    """The highest valid second byte for a multi-byte lead."""
    if b == 224:
        return 191
    elif b == 237:
        return 159
    elif b == 240:
        return 191
    elif b == 244:
        return 143
    else:
        return 191


def malformed(octets, start, at_byte, errors):
    """The maximal subpart octets[start:at_byte] is ill-formed: replace it with
    U+FFFD, drop it, or fail, then resume at the offending byte."""
    end = min_int(at_byte, len(octets))
    if errors == "replace":
        return Success(value=Chunk(text="�", next=end))
    elif errors == "ignore":
        return Success(value=Chunk(text="", next=end))
    else:
        return Failure(error=f"'utf-8' codec can't decode byte sequence at {start}")


def cmp_text(a, b):
    """-1, 0 or 1: lexicographic order, by UTF-8 bytes (which is also code
    point order). The order the Rust core sorts special tokens in.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.cmp_text("a", "b")} {Unicode.cmp_text("b", "a")} {Unicode.cmp_text("ab", "ab")} {Unicode.cmp_text("ab", "abc")}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    -1 1 0 -1
    ```
    """
    return cmp_from(a, b, 0)


def cmp_from(a, b, i):
    if i >= len(a) or i >= len(b):
        if i >= len(a) and i >= len(b):
            return 0
        else:
            return -1 if i >= len(a) else 1
    else:
        ca = unwrap_or(byteAt(a, i), 0)
        cb = unwrap_or(byteAt(b, i), 0)
        if ca < cb:
            return -1
        elif ca > cb:
            return 1
        else:
            return cmp_from(a, b, i + 1)
