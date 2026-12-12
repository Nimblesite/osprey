# osprey: flavor=python
# osprey: namespace=tokenizers
# osprey: module=Normalizers
"""The BertNormalizer: clean_text, handle_chinese_chars, strip_accents and
lowercase, operating on a NormalizedString that tracks byte alignments.

A `Norm` keeps the normalized text as a list of codepoints, and for every
codepoint the `[start, end)` byte range it came from in the original string.
Normalization changes codepoints but never loses the alignment, so the final
Encoding can report offsets into the untouched input, exactly as the real
`tokenizers` BertNormalizer does. Implements [PORT-SCOPE] normalizer behaviour
for @osprey/tokenizers.
"""
from tokenizers import Nfc
from tokenizers.Unicode import cps_text, is_chinese_char, is_control, is_whitespace, lowercase, strip_base, text_cp_starts, text_cps

__all__ = [
    "norm_each","Norm", "norm_of", "norm_text", "bert_normalize", "nfc_normalize", "replace_space", "prepend_cp", "empty_norm", "append_norm", "char_at", "start_at", "end_at"]


class Norm:
    """A normalized string with per-codepoint original byte ranges."""
    chars: list[int]
    starts: list[int]
    ends: list[int]


def empty_norm():
    """An empty Norm: no codepoints, so no ranges.

    # Examples
    ```osprey
    def show():
        print(empty_norm())

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    { chars: [], starts: [], ends: [] }
    ```
    """
    return Norm(chars=[], starts=[], ends=[])


def append_norm(cur, cp, s, e):
    """A copy of the Norm `cur` with the codepoint `cp`, covering original bytes `[s, e)`, appended.

    # Examples
    ```osprey
    def show():
        print(append_norm(empty_norm(), 65, 0, 1))

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    { chars: [65], starts: [0], ends: [1] }
    ```
    """
    return Norm(chars=listAppend(cur.chars, cp), starts=listAppend(cur.starts, s), ends=listAppend(cur.ends, e))


def char_at(n, i):
    """Codepoint `i` of a Norm, or 0 past the end.

    # Examples
    ```osprey
    def show():
        print(f"{char_at(norm_of(\"ab\"), 1)} {char_at(norm_of(\"ab\"), 9)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    98 0
    ```
    """
    return unwrap_or(listGet(n.chars, i), 0)


def start_at(n, i):
    """The original byte offset codepoint `i` of a Norm starts at, or 0 past the end.

    # Examples
    ```osprey
    def show():
        print(f"{start_at(norm_of(\"ab\"), 1)} {start_at(norm_of(\"ab\"), 9)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    1 0
    ```
    """
    return unwrap_or(listGet(n.starts, i), 0)


def end_at(n, i):
    """The original byte offset codepoint `i` of a Norm ends at, or 0 past the end.

    # Examples
    ```osprey
    def show():
        print(f"{end_at(norm_of(\"ab\"), 0)} {end_at(norm_of(\"ab\"), 1)} {end_at(norm_of(\"ab\"), 9)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    1 2 0
    ```
    """
    return unwrap_or(listGet(n.ends, i), 0)


def norm_of(s):
    """A Norm over an unmodified string: each codepoint covers its own bytes, from
    its start to the next one's. Folds, not a recursion per character, so a prompt
    of any length keeps a flat stack ([LLM-TOKENIZER])

    # Examples
    ```osprey
    def show():
        print(norm_of("hé"))

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    { chars: [104, 233], starts: [0, 1], ends: [1, 3] }
    ```
    """
    starts = text_cp_starts(s)
    ends = listAppend(slice_from(starts, 1), len(s)) if len(starts) > 0 else []
    return Norm(chars=text_cps(s), starts=starts, ends=ends)


def slice_from(xs, k):
    """The elements of `xs` from index `k` on."""
    return toList(map(range(k, len(xs)), lambda i: unwrap_or(listGet(xs, i), 0)))


def norm_text(n):
    """The normalized string, rebuilt from its codepoints.

    # Examples
    ```osprey
    def show():
        print(f"[{norm_text(norm_of(\"hé\"))}] [{norm_text(empty_norm())}]")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [hé] []
    ```
    """
    return cps_text(n.chars)


def norm_expand(n, f):
    """Apply f (codepoint -> list of codepoints) to every char; each output
    codepoint inherits the input char's original byte range."""
    return norm_each(n, lambda acc, i: expand_one(acc, n, i, f))


def expand_one(acc, n, i, f):
    cp = char_at(n, i)
    s = start_at(n, i)
    e = end_at(n, i)
    outs = f(cp)
    return fold(range(len(outs)), acc, lambda a2, k: append_norm(a2, unwrap_or(listGet(outs, k), 0), s, e))


def norm_each(n, step):
    """Every character of `n` folded into a fresh Norm by `step`.

    # Examples
    ```osprey
    def show():
        n = norm_of("ab")
        lower = norm_each(n, lambda acc, i: append_norm(acc, char_at(n, i) + 32, start_at(n, i), end_at(n, i)))
        print(lower)

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    { chars: [129, 130], starts: [0, 1], ends: [1, 2] }
    ```
    """
    return fold(range(len(n.chars)), empty_norm(), lambda acc, i: step(acc, i))


def clean_text(n):
    """Drop NUL, U+FFFD and control characters; map every whitespace to space."""
    return norm_each(n, lambda acc, i: clean_one(acc, n, i))


def clean_one(acc, n, i):
    cp = char_at(n, i)
    s = start_at(n, i)
    e = end_at(n, i)
    if cp == 0 or cp == 65533 or is_control(cp):
        return acc
    elif is_whitespace(cp):
        return append_norm(acc, 32, s, e)
    else:
        return append_norm(acc, cp, s, e)


def handle_chinese(n):
    """Put a space on each side of every CJK character, all three chars sharing
    the original char's byte range."""
    return norm_each(n, lambda acc, i: chinese_one(acc, n, i))


def chinese_one(acc, n, i):
    cp = char_at(n, i)
    s = start_at(n, i)
    e = end_at(n, i)
    if is_chinese_char(cp):
        return Norm(
            chars=listAppend(listAppend(listAppend(acc.chars, 32), cp), 32),
            starts=listAppend(listAppend(listAppend(acc.starts, s), s), s),
            ends=listAppend(listAppend(listAppend(acc.ends, e), e), e),
        )
    else:
        return append_norm(acc, cp, s, e)


def strip_accents_norm(n):
    """NFD minus nonspacing marks, keeping each base char's byte range."""
    return norm_expand(n, strip_base)


def lowercase_norm(n):
    """to_lowercase per char; every output char shares the input char's range."""
    return norm_expand(n, lowercase)


def replace_space(n, replacement):
    """Replace each space with a single codepoint (Metaspace's step)

    # Examples
    ```osprey
    def show():
        print(f"[{norm_text(replace_space(norm_of(\"a b\"), 9601))}] [{norm_text(replace_space(norm_of(\"ab\"), 9601))}]")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [a▁b] [ab]
    ```
    """
    return norm_expand(n, lambda cp: [replacement] if cp == 32 else [cp])


def prepend_cp(n, cp):
    """Prepend a codepoint that shares the first char's byte range (Metaspace's
    add_prefix_space step; no-op on an empty string)

    # Examples
    ```osprey
    def show():
        print(f"{prepend_cp(norm_of(\"hi\"), 32)} {prepend_cp(empty_norm(), 32)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    { chars: [32, 104, 105], starts: [0, 0, 1], ends: [1, 1, 2] } { chars: [], starts: [], ends: [] }
    ```
    """
    if len(n.chars) == 0:
        return n
    else:
        s0 = unwrap_or(listGet(n.starts, 0), 0)
        e0 = unwrap_or(listGet(n.ends, 0), 0)
        return Norm(chars=listConcat([cp], n.chars), starts=listConcat([s0], n.starts), ends=listConcat([e0], n.ends))


def bert_normalize(text, clean, handle, strip, lower):
    """BertNormalizer's normalize: clean, space out CJK, strip accents, lower.

    # Examples
    ```osprey
    def show():
        a = bert_normalize("Héllo  World", True, True, True, True)
        b = bert_normalize("a中b", False, True, False, False)
        print(f"[{norm_text(a)}] [{norm_text(b)}]")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [hello  world] [a 中 b]
    ```
    """
    n = norm_of(text)
    a = clean_text(n) if clean else n
    b = handle_chinese(a) if handle else a
    c = strip_accents_norm(b) if strip else b
    d = lowercase_norm(c) if lower else c
    return d


def nfc_normalize(n) -> Norm:
    """The NFC normalizer over a Norm, keeping each character's original bytes.

    An output character takes the span of the original character its canonical
    decomposition starts in and consumes that decomposition's length, which is
    the alignment the reference reports: a composed character covers the base
    character it absorbed its marks from, and the marks themselves are skipped.

    # Examples
    ```osprey
    from tokenizers import Unicode

    def show():
        print(nfc_normalize(norm_of(Unicode.cps_text([101, 769]))))

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    { chars: [233], starts: [0], ends: [1] }
    ```
    """
    return align_by_decomposition(n, Nfc.nfc_cps(n.chars))


def at_cps(cps, i):
    return unwrap_or(listGet(cps, i), 63)


class Aligned:
    """The aligned Norm so far and how much of the original decomposition it has
    consumed."""
    norm: Norm
    pos: int


def align_by_decomposition(n, cps):
    owners = decomposition_owners(n.chars)
    return fold(range(len(cps)), Aligned(norm=empty_norm(), pos=0), lambda acc, j: align_char(n, owners, cps, acc, j)).norm


def align_char(n, owners, cps, st, j):
    cp = at_cps(cps, j)
    owner = owner_at(owners, st.pos)
    return Aligned(norm=append_norm(st.norm, cp, start_at(n, owner), end_at(n, owner)), pos=st.pos + len(Nfc.decompose_cp(cp)))


def decomposition_owners(chars):
    """For every character of the canonical decomposition, the index of the
    character it came from."""
    return fold(range(len(chars)), [], lambda acc, i: owners_of_char(acc, i, len(Nfc.decompose_cp(at_cps(chars, i)))))


def owners_of_char(acc, i, count):
    return fold(range(count), acc, lambda a, _k: listAppend(a, i))


def owner_at(owners, pos):
    """The original character a decomposition position belongs to: the last one
    when the output ran past the decomposition."""
    if pos < len(owners):
        return unwrap_or(listGet(owners, pos), 0)
    else:
        return unwrap_or(listGet(owners, len(owners) - 1), 0)
