# osprey: flavor=python
# osprey: namespace=tiktoken
# osprey: module=Bpe
"""The byte-pair merge core, the canonical token key encoding and the
special-token scan.

tiktoken's vocabulary maps token bytes to ranks. An Osprey map keys on
strings, so a byte sequence gets one canonical key: each byte b becomes the
code point b + 1 (code point 0 cannot live in an Osprey string, so the shift
keeps every byte representable). The encoding is injective and order
preserving, and concatenating two keys is the key of the concatenated bytes —
which is what makes a merge a string concatenation. Training counts pairs by
`first + SEP + second`, with SEP the code point 257 that no key contains.

`bpe_encode` merges the lowest-ranked adjacent pair until none remains,
exactly the loop in `tiktoken._educational.bpe_encode` and the Rust core:
any pair a merge creates ranks higher than the merge itself, so merging every
occurrence of the best pair at once is the same sequence of merges. A piece
byte with no rank means a broken vocabulary, which errors like the Rust
core's panic.
"""

from tiktoken import Unicode

__all__ = [
    "SEP", "NO_RANK", "Ranked", "Best", "Hit", "Pair",
    "key_char", "key", "bytes_of_key", "pair_key", "base_ranks",
    "ranks_with_merges", "entries_by_rank", "key_of_rank", "merges_of",
    "bpe_encode", "merge_all", "earliest_special",
]

SEP = "ā"
"""The separator in a pair's training-count key `first + SEP + second`: code point 257, which no key character (1..256) contains.

# Examples
```osprey
from tiktoken import Bpe, Unicode

def show():
    pair = Bpe.pair_key("a", "b")
    print(f"{Unicode.code_points(Bpe.SEP)} {Bpe.key_char(255) == Bpe.SEP} {pair == "a" + Bpe.SEP + "b"}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
[257] false true
```
"""

NO_RANK = 2147483647
"""The rank of a pair the vocabulary lacks: larger than every real rank, so it loses the lowest-rank-wins search.

# Examples
```osprey
from tiktoken import Bpe

def show():
    none = Bpe.Best(rank=Bpe.NO_RANK, index=-1)
    print(f"{Bpe.NO_RANK > 255} {none.rank == Bpe.NO_RANK} {none.index}")

match attempt(show):
    case Success(_):
        pass
    case Failure(error=e):
        print(e)
```
```output
true true -1
```
"""


def key_char(b):
    """A byte's key character: the code point b + 1.

    # Examples
    ```osprey
    from tiktoken import Unicode

    def show():
        print(f"{Unicode.code_points(key_char(65))} {key_char(104)} {Unicode.code_points(key_char(0))}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [66] i [1]
    ```
    """
    return unwrap_or(fromCodePoint(b + 1), "?")


def key(bs):
    """The canonical key of a byte sequence.

    # Examples
    ```osprey
    from tiktoken import Bpe

    def show():
        print(f"[{Bpe.key([104, 105])}] [{Bpe.key([32])}] [{Bpe.key([])}]")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [ij] [!] []
    ```
    """
    return fold(range(len(bs)), "", lambda acc, i: acc + key_char(Unicode.at(bs, i)))


def bytes_of_key(k):
    """The byte sequence a canonical key stands for.

    # Examples
    ```osprey
    from tiktoken import Bpe

    def show():
        k = Bpe.key([104, 105])
        print(f"{Bpe.bytes_of_key(k)} {Bpe.bytes_of_key("")}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [104, 105] []
    ```
    """
    return mapList(Unicode.code_points(k), lambda cp: cp - 1)


def pair_key(a, b):
    """The training-count key of the adjacent pair (a, b).

    # Examples
    ```osprey
    from tiktoken import Bpe, Unicode

    def show():
        pair = Bpe.pair_key("a", "b")
        print(f"{pair == "a" + Bpe.SEP + "b"} {Unicode.cp_len(pair)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    true 3
    ```
    """
    return a + SEP + b


def base_ranks():
    """The 256 single-byte ranks every tiktoken vocabulary starts from.

    # Examples
    ```osprey
    from tiktoken import Bpe

    def show():
        ranks = Bpe.base_ranks()
        print(f"{len(ranks)} {mapGet(ranks, Bpe.key_char(65))} {mapGet(ranks, "ij")}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    256 Success(65) Failure(mapGet: key not found)
    ```
    """
    return fold(range(256), {}, lambda acc, b: mapSet(acc, key_char(b), b))


def ranks_with_merges(merges):
    """The base 256 ranks plus one merge per entry, ranked 256 + i in order.

    # Examples
    ```osprey
    from tiktoken import Bpe

    def show():
        ranks = Bpe.ranks_with_merges([[104, 105], [32, 116, 104, 101]])
        print(f"{len(ranks)} {mapGet(ranks, Bpe.key([104, 105]))} {mapGet(ranks, Bpe.key([32, 116, 104, 101]))} {len(Bpe.ranks_with_merges([]))}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    258 Success(256) Success(257) 256
    ```
    """
    return fold(range(len(merges)), base_ranks(), lambda acc, i: mapSet(acc, key(Unicode.at_list(merges, i)), 256 + i))


class Ranked:
    """One vocabulary entry: a token's key and its rank."""
    key: str
    rank: int


def entries_by_rank(ranks):
    """The entries sorted by rank, for rank-keyed binary search.

    # Examples
    ```osprey
    from tiktoken import Bpe

    def show():
        entries = Bpe.entries_by_rank(Bpe.ranks_with_merges([[104, 105]]))
        missing = Bpe.Ranked(key="", rank=-1)
        print(f"{len(entries)} {unwrap_or(listGet(entries, 65), missing)} {unwrap_or(listGet(entries, 256), missing)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    257 { key: "B", rank: 65 } { key: "ij", rank: 256 }
    ```
    """
    entries = mapList(mapKeys(ranks), lambda k: Ranked(key=k, rank=unwrap_or(mapGet(ranks, k), -1)))
    return listSortBy(entries, lambda a, b: a.rank - b.rank)


def key_of_rank(entries, rank, lo, hi) -> Result[str, str]:
    """The key of the entry with this rank, by binary search over the sorted
    entries; Error when no token has the rank.

    # Examples
    ```osprey
    from tiktoken import Bpe

    def show():
        entries = Bpe.entries_by_rank(Bpe.ranks_with_merges([[104, 105]]))
        last = len(entries) - 1
        print(f"{Bpe.key_of_rank(entries, 65, 0, last)} {Bpe.key_of_rank(entries, 256, 0, last)} {Bpe.key_of_rank(entries, 257, 0, last)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(B) Success(ij) Failure(no token with rank 257)
    ```
    """
    if lo > hi:
        return Failure(error=f"no token with rank {rank}")
    else:
        mid = (lo + hi) // 2
        entry = unwrap_or(listGet(entries, mid), Ranked(key="", rank=-1))
        if rank < entry.rank:
            return key_of_rank(entries, rank, lo, mid - 1)
        elif rank > entry.rank:
            return key_of_rank(entries, rank, mid + 1, hi)
        else:
            return Success(value=entry.key)


def merges_of(ranks):
    """The merges a vocabulary holds, in rank order, as byte lists (the base
    256 single bytes excluded).

    # Examples
    ```osprey
    from tiktoken import Bpe

    def show():
        ranks = Bpe.ranks_with_merges([[32, 116, 104, 101], [104, 105]])
        print(f"{Bpe.merges_of(ranks)} {Bpe.merges_of(Bpe.base_ranks())}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    [[32, 116, 104, 101], [104, 105]] []
    ```
    """
    entries = filterList(entries_by_rank(ranks), lambda e: e.rank >= 256)
    return mapList(entries, lambda e: bytes_of_key(e.key))


def bpe_encode(ranks, piece) -> Result[list[int], str]:
    """Byte-pair encode one piece's bytes into token ids.

    # Examples
    ```osprey
    from tiktoken import Bpe

    def show():
        ranks = Bpe.ranks_with_merges([[104, 105]])
        print(f"{Bpe.bpe_encode(ranks, [104, 105, 32])} {Bpe.bpe_encode(ranks, [])} {Bpe.bpe_encode({}, [104])}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([256, 32]) Success([]) Failure(no token for byte sequence [104])
    ```
    """
    syms = Unicode.map_indexed(piece, lambda i: key_char(Unicode.at(piece, i)))
    return encode_syms(ranks, syms)


def encode_syms(ranks, syms):
    """Merge the best-ranked adjacent pair until none remains, then read the
    ids off the symbols."""
    best = best_pair(ranks, syms)
    if best.index < 0:
        return ids_of(ranks, syms, 0, [])
    else:
        return encode_syms(ranks, merge_all(syms, Unicode.at_str(syms, best.index), Unicode.at_str(syms, best.index + 1), 0, []))


class Best:
    """The best pair found: its rank and where; index -1 when none merges."""
    rank: int
    index: int


def best_pair(ranks, syms):
    """The leftmost adjacent pair with the lowest merge rank."""
    return fold(range(0, len(syms) - 1), Best(rank=NO_RANK, index=-1), lambda best, i: better_pair(ranks, syms, best, i))


def better_pair(ranks, syms, best, i):
    """Whether the pair at i beats the best so far: strictly lower rank wins,
    so the leftmost occurrence of the minimum is kept."""
    rank = unwrap_or(mapGet(ranks, Unicode.at_str(syms, i) + Unicode.at_str(syms, i + 1)), NO_RANK)
    return Best(rank=rank, index=i) if rank < best.rank else best


def merge_all(syms, first, second, i, acc) -> list[str]:
    """Merge every non-overlapping occurrence of (first, second), left to
    right; the merged symbol's key is the pair's concatenated key.

    # Examples
    ```osprey
    from tiktoken import Bpe

    def show():
        syms = ["a", "b", "a", "b", "a"]
        print(f"{Bpe.merge_all(syms, "a", "b", 0, [])} {Bpe.merge_all([], "a", "b", 0, [])}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["ab", "ab", "a"] []
    ```
    """
    if i >= len(syms):
        return acc
    else:
        s = Unicode.at_str(syms, i)
        if s == first and i + 1 < len(syms) and Unicode.at_str(syms, i + 1) == second:
            return merge_all(syms, first, second, i + 2, listAppend(acc, first + second))
        else:
            return merge_all(syms, first, second, i + 1, listAppend(acc, s))


def ids_of(ranks, syms, i, acc) -> Result[list[int], str]:
    """The id of each symbol; a symbol with no rank means the vocabulary is
    missing a byte, which errors like the Rust core's panic."""
    if i >= len(syms):
        return Success(value=acc)
    else:
        match mapGet(ranks, Unicode.at_str(syms, i)):
            case Success(value=value):
                return ids_of(ranks, syms, i + 1, listAppend(acc, value))
            case Failure:
                return Failure(error=f"no token for byte sequence {Unicode.ints_text(bytes_of_key(Unicode.at_str(syms, i)))}")


class Hit:
    """The earliest special-token match: where it starts, its text and where
    it ends; start -1 when nothing matched."""
    start: int
    token: str
    next: int


def earliest_special(tokens, cps, start):
    """The earliest match of any of the tokens (a list already in the order
    ties break in) at or after `start`, or start -1.

    # Examples
    ```osprey
    from tiktoken import Bpe, Unicode

    def show():
        cps = Unicode.code_points("a<|end|>")
        tokens = ["<|endoftext|>", "<|end|>"]
        print(f"{Bpe.earliest_special(tokens, cps, 0)} {Bpe.earliest_special(tokens, cps, 2)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    { start: 1, token: "<|end|>", next: 8 } { start: -1, token: "", next: -1 }
    ```
    """
    tcps = mapList(tokens, Unicode.code_points)
    return scan_from(tokens, tcps, cps, start)


def scan_from(tokens, tcps, cps, i) -> Hit:
    if i >= len(cps):
        return Hit(start=-1, token="", next=-1)
    else:
        hit = scan_at(tokens, tcps, cps, i)
        if hit.start >= 0:
            return hit
        else:
            return scan_from(tokens, tcps, cps, i + 1)


def scan_at(tokens, tcps, cps, i):
    """The first token in list order that matches at exactly position i."""
    return fold(range(len(tokens)), Hit(start=-1, token="", next=-1), lambda acc, t: try_token(tokens, tcps, cps, i, acc, t))


def try_token(tokens, tcps, cps, i, acc, t):
    if acc.start >= 0:
        return acc
    elif match_at(cps, i, Unicode.at_list(tcps, t), 0):
        return Hit(start=i, token=Unicode.at_str(tokens, t), next=i + len(Unicode.at_list(tcps, t)))
    else:
        return acc


def match_at(cps, p, tcps, k):
    """Whether cps[p:] starts with the token's code points from k on."""
    if k >= len(tcps):
        return True
    else:
        return p + k < len(cps) and Unicode.at(cps, p + k) == Unicode.at(tcps, k) and match_at(cps, p, tcps, k + 1)


class Pair:
    """An adjacent token pair during training."""
    first: str
    second: str
