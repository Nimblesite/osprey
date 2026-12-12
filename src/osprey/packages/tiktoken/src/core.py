# osprey: flavor=python
# osprey: namespace=tiktoken
# osprey: module=Core
"""`tiktoken.Encoding`: the byte-level BPE codec with special tokens.

The record holds what the Python constructor takes (name, mergeable ranks
keyed canonically, special tokens, the pattern) plus what the decoders derive
(the rank-sorted entries, the max token value and n_vocab). Encoding splits
its input with the pattern, byte-pair encodes each piece, and scans allowed
special tokens before the pattern like the Rust core does — earliest match
wins, and the alphabetically first token wins a same-position tie, which is
the sorted alternation the Rust core builds. Special tokens the caller did
not allow make `encode` fail instead of raising ValueError; unknown token
ids make the decoders fail instead of raising KeyError.
"""

from tiktoken import Bpe, Pattern, Unicode

__all__ = [
    "Encoding", "build", "encode_ordinary", "encode", "encode_range",
    "encode_single_token", "decode", "decode_errors", "decode_bytes",
    "decode_single_token_bytes", "decode_tokens_bytes", "token_byte_values",
    "is_special_token", "special_tokens_set",
]


class Encoding:
    """A byte-level BPE codec: name, mergeable ranks (canonical keys),
    special tokens, pattern, and the derived decoders' index."""
    name: str
    ranks: dict[str, int]
    special_tokens: dict[str, int]
    pattern: Pattern.Pattern
    max_token_value: int
    n_vocab: int
    entries: list[Bpe.Ranked]


def build(name, mergeable_ranks, special_tokens, pattern):
    """The `tiktoken.Encoding` constructor: derives max_token_value, n_vocab
    and the rank-sorted entries. Unlike CPython's, an empty mergeable_ranks
    does not raise; n_vocab is simply 1 plus the largest id.

    # Examples
    ```osprey
    from tiktoken import Bpe, Core, Pattern

    def show():
        ranks = Bpe.ranks_with_merges([[104, 105]])
        enc = Core.build("toy", ranks, {"<|endoftext|>": 257}, Pattern.Gpt2())
        empty = Core.build("empty", {}, {}, Pattern.Gpt2())
        print(f"{enc.name} {enc.n_vocab} {enc.max_token_value} {len(enc.entries)} {empty.n_vocab}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    toy 258 257 257 1
    ```
    """
    mx = Unicode.max_int(max_of_values(mergeable_ranks), max_of_values(special_tokens))
    return Encoding(
        name=name,
        ranks=mergeable_ranks,
        special_tokens=special_tokens,
        pattern=pattern,
        max_token_value=mx,
        n_vocab=mx + 1,
        entries=Bpe.entries_by_rank(mergeable_ranks),
    )


def max_of_values(m):
    """The largest value in a string-keyed int map, 0 when empty."""
    return foldList(mapValues(m), 0, Unicode.max_int)


def encode_ordinary(enc, text) -> Result[list[int], str]:
    """Encode text ignoring special tokens: `encode(text, disallowed_special=())`.

    # Examples
    ```osprey
    from tiktoken import Bpe, Core, Pattern

    def show():
        enc = Core.build("toy", Bpe.ranks_with_merges([[104, 105], [32, 116, 104, 101]]), {}, Pattern.Gpt2())
        print(f"{Core.encode_ordinary(enc, "hi there")} {Core.encode_ordinary(enc, "")}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([256, 32, 116, 104, 101, 114, 101]) Success([])
    ```
    """
    cps = Unicode.code_points(text)
    return encode_range(enc.ranks, enc.pattern, cps, 0, len(cps))


def encode_range(ranks, pattern, cps, start, stop) -> Result[list[int], str]:
    """Split cps[start:stop] by the pattern and byte-pair encode each piece.

    # Examples
    ```osprey
    from tiktoken import Bpe, Core, Pattern, Unicode

    def show():
        enc = Core.build("toy", Bpe.ranks_with_merges([[104, 105], [32, 116, 104, 101]]), {}, Pattern.Gpt2())
        cps = Unicode.code_points("hi there")
        print(f"{Core.encode_range(enc.ranks, enc.pattern, cps, 0, 2)} {Core.encode_range(enc.ranks, enc.pattern, cps, 2, 8)} {Core.encode_range(enc.ranks, enc.pattern, cps, 8, 8)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([256]) Success([32, 116, 104, 101, 114, 101]) Success([])
    ```
    """
    pieces = Pattern.split_cps(pattern, cps, start, stop)
    return encode_pieces(ranks, pieces, 0, [])


def each_item(items, step, i, acc, combine) -> Result[list, str]:
    """`step`'s value for each of items[i:], folded into `acc` by `combine`;
    the first Error ends the walk."""
    if i >= len(items):
        return Success(value=acc)
    else:
        match step(i):
            case Success(value=value):
                return each_item(items, step, i + 1, combine(acc, value), combine)
            case Failure(error=message):
                return Failure(error=message)


def encode_pieces(ranks, pieces, i, acc):
    """Byte-pair encode each piece and concatenate the token id lists."""
    return each_item(pieces, lambda j: Bpe.bpe_encode(ranks, Unicode.at_list(pieces, j)), i, acc, lambda a, v: listConcat(a, v))


def encode(enc, text, allowed_special):
    """Encode text with special tokens. tiktoken's default policy applies:
    a special token the caller did not allow makes this fail (ValueError in
    CPython, Error here), the allowed ones are matched before the pattern.

    # Examples
    ```osprey
    from tiktoken import Bpe, Core, Pattern

    def show():
        ranks = Bpe.ranks_with_merges([[104, 105]])
        enc = Core.build("toy", ranks, {"<|endoftext|>": 257}, Pattern.Gpt2())
        text = "hi<|endoftext|>"
        print(f"{Core.encode(enc, text, ["<|endoftext|>"])} {Core.encode(enc, text, [])}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([256, 257]) Failure(Encountered text corresponding to disallowed special token '<|endoftext|>'.)
    ```
    """
    cps = Unicode.code_points(text)
    disallowed = specials_except(enc.special_tokens, allowed_special)
    hit = Bpe.earliest_special(disallowed, cps, 0)
    if hit.start >= 0:
        return Failure(error=f"Encountered text corresponding to disallowed special token '{hit.token}'.")
    else:
        return encode_specials(enc, cps, allowed_special, 0, [])


def encode_specials(enc, cps, allowed_special, i, acc):
    """The Rust core's loop: scan for the earliest allowed special, encode the
    text before it ordinarily, emit its id, continue after it."""
    allowed = specials_within(enc.special_tokens, allowed_special)
    hit = Bpe.earliest_special(allowed, cps, i)
    if hit.start < 0:
        match encode_range(enc.ranks, enc.pattern, cps, i, len(cps)):
            case Success(value=value):
                return Success(value=listConcat(acc, value))
            case Failure(error=message):
                return Failure(error=message)
    else:
        id = unwrap_or(mapGet(enc.special_tokens, hit.token), -1)
        match encode_range(enc.ranks, enc.pattern, cps, i, hit.start):
            case Success(value=value):
                return encode_specials(enc, cps, allowed_special, hit.next, listAppend(listConcat(acc, value), id))
            case Failure(error=message):
                return Failure(error=message)


def specials_except(specials, allowed):
    """The special tokens not in allowed, sorted: the order that breaks
    same-position ties when reporting the disallowed one."""
    keys = filterList(mapKeys(specials), lambda k: not listContains(allowed, k))
    return listSortBy(keys, Unicode.cmp_text)


def specials_within(specials, allowed):
    """The special tokens in allowed, sorted like the Rust core sorts its
    special-token alternation."""
    keys = filterList(mapKeys(specials), lambda k: listContains(allowed, k))
    return listSortBy(keys, Unicode.cmp_text)


def encode_single_token(enc, text):
    """The id of the token whose bytes text spells: mergeable first, then
    special, else Error (KeyError in CPython).

    # Examples
    ```osprey
    from tiktoken import Bpe, Core, Pattern

    def show():
        ranks = Bpe.ranks_with_merges([[104, 105]])
        enc = Core.build("toy", ranks, {"<|endoftext|>": 257}, Pattern.Gpt2())
        print(f"{Core.encode_single_token(enc, "hi")} {Core.encode_single_token(enc, "<|endoftext|>")} {Core.encode_single_token(enc, "zz")}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(256) Success(257) Failure(token zz not in vocabulary)
    ```
    """
    match mapGet(enc.ranks, Bpe.key(Unicode.utf8_text(text))):
        case Success(value=value):
            return Success(value=value)
        case Failure:
            return single_special(enc, text)


def single_special(enc, text):
    match mapGet(enc.special_tokens, text):
        case Success(value=value):
            return Success(value=value)
        case Failure:
            return Failure(error=f"token {text} not in vocabulary")


def decode(enc, tokens):
    """Decode tokens to text with errors='replace', tiktoken's default.

    # Examples
    ```osprey
    from tiktoken import Bpe, Core, Pattern

    def show():
        ranks = Bpe.ranks_with_merges([[104, 105], [32, 116, 104, 101]])
        enc = Core.build("toy", ranks, {"<|endoftext|>": 258}, Pattern.Gpt2())
        print(f"{Core.decode(enc, [256, 257])} {Core.decode(enc, [258])} {Core.decode(enc, [255])} {Core.decode(enc, [999])}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(hi the) Success(<|endoftext|>) Success(�) Failure(Invalid token for decoding: 999)
    ```
    """
    return decode_errors(enc, tokens, "replace")


def decode_errors(enc, tokens, errors):
    """Decode tokens to text under a Python `errors` policy.

    # Examples
    ```osprey
    from tiktoken import Bpe, Core, Pattern

    def show():
        enc = Core.build("toy", Bpe.base_ranks(), {}, Pattern.Gpt2())
        print(f"{Core.decode_errors(enc, [255], "replace")} {Core.decode_errors(enc, [255], "ignore")} {Core.decode_errors(enc, [255], "strict")} {Core.decode_errors(enc, [255], "bogus")}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success(�) Success() Failure('utf-8' codec can't decode byte sequence at 0) Failure(unknown error handler name 'bogus')
    ```
    """
    match decode_bytes(enc, tokens):
        case Success(value=value):
            return Unicode.decode_utf8(value, errors)
        case Failure(error=message):
            return Failure(error=message)


def decode_bytes(enc, tokens):
    """The bytes a token list spells; an unknown token id fails (KeyError).

    # Examples
    ```osprey
    from tiktoken import Bpe, Core, Pattern

    def show():
        enc = Core.build("toy", Bpe.ranks_with_merges([[104, 105]]), {"<|e|>": 257}, Pattern.Gpt2())
        print(f"{Core.decode_bytes(enc, [256, 257])} {Core.decode_bytes(enc, [])} {Core.decode_bytes(enc, [999])}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([104, 105, 60, 124, 101, 124, 62]) Success([]) Failure(Invalid token for decoding: 999)
    ```
    """
    return bytes_of_tokens(enc, tokens, 0, [])


def bytes_of_tokens(enc, tokens, i, acc):
    return each_item(tokens, lambda j: token_bytes(enc, Unicode.at(tokens, j)), i, acc, lambda a, v: listConcat(a, v))


def token_bytes(enc, token):
    """One token's bytes: mergeable by rank, else the special token with that id."""
    match Bpe.key_of_rank(enc.entries, token, 0, len(enc.entries) - 1):
        case Success(value=value):
            return Success(value=Bpe.bytes_of_key(value))
        case Failure:
            return special_bytes(enc, token)


def special_bytes(enc, token):
    """The special token's bytes behind an id, or Error."""
    keys = mapKeys(enc.special_tokens)
    hit = fold(range(len(keys)), "", lambda acc, i: special_at(enc, token, acc, Unicode.at_str(keys, i)))
    if hit == "":
        return Failure(error=f"Invalid token for decoding: {token}")
    else:
        return Success(value=Unicode.utf8_text(hit))


def special_at(enc, token, acc, k):
    return k if acc == "" and unwrap_or(mapGet(enc.special_tokens, k), -1) == token else acc


def decode_single_token_bytes(enc, token):
    """The bytes one token spells; unknown ids fail (KeyError).

    # Examples
    ```osprey
    from tiktoken import Bpe, Core, Pattern

    def show():
        enc = Core.build("toy", Bpe.ranks_with_merges([[104, 105]]), {"<|e|>": 257}, Pattern.Gpt2())
        print(f"{Core.decode_single_token_bytes(enc, 256)} {Core.decode_single_token_bytes(enc, 257)} {Core.decode_single_token_bytes(enc, -1)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([104, 105]) Success([60, 124, 101, 124, 62]) Failure(Invalid token for decoding: -1)
    ```
    """
    return token_bytes(enc, token)


def decode_tokens_bytes(enc, tokens):
    """Each token's bytes, in order; unknown ids fail (KeyError).

    # Examples
    ```osprey
    from tiktoken import Bpe, Core, Pattern

    def show():
        enc = Core.build("toy", Bpe.ranks_with_merges([[104, 105], [32, 116, 104, 101]]), {}, Pattern.Gpt2())
        print(f"{Core.decode_tokens_bytes(enc, [256, 257])} {Core.decode_tokens_bytes(enc, [])} {Core.decode_tokens_bytes(enc, [258])}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    Success([[104, 105], [32, 116, 104, 101]]) Success([]) Failure(Invalid token for decoding: 258)
    ```
    """
    return tokens_bytes_of(enc, tokens, 0, [])


def tokens_bytes_of(enc, tokens, i, acc):
    return each_item(tokens, lambda j: token_bytes(enc, Unicode.at(tokens, j)), i, acc, lambda a, v: listAppend(a, v))


def token_byte_values(enc):
    """Every mergeable token's bytes in lexicographic byte order, like the
    Rust core; special tokens are not included.

    # Examples
    ```osprey
    from tiktoken import Bpe, Core, Pattern

    def show():
        enc = Core.build("toy", Bpe.ranks_with_merges([[104, 105]]), {"<|endoftext|>": 257}, Pattern.Gpt2())
        values = Core.token_byte_values(enc)
        print(f"{len(values)} {unwrap_or(listGet(values, 0), [])} {unwrap_or(listGet(values, 105), [])} {unwrap_or(listGet(values, 256), [])}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    257 [0] [104, 105] [255]
    ```
    """
    entries = listSortBy(enc.entries, lambda a, b: Unicode.cmp_text(a.key, b.key))
    return mapList(entries, lambda e: Bpe.bytes_of_key(e.key))


def is_special_token(enc, token):
    """Whether an id belongs to a special token.

    # Examples
    ```osprey
    from tiktoken import Bpe, Core, Pattern

    def show():
        enc = Core.build("toy", Bpe.ranks_with_merges([[104, 105]]), {"<|endoftext|>": 257}, Pattern.Gpt2())
        print(f"{Core.is_special_token(enc, 257)} {Core.is_special_token(enc, 256)} {Core.is_special_token(enc, 999)}")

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
    return listContains(mapValues(enc.special_tokens), token)


def special_tokens_set(enc):
    """The special token strings, sorted (CPython's is a set).

    # Examples
    ```osprey
    from tiktoken import Bpe, Core, Pattern

    def show():
        specials = {"<|endoftext|>": 300, "<|fim_prefix|>": 301}
        enc = Core.build("toy", Bpe.base_ranks(), specials, Pattern.Gpt2())
        none = Core.build("none", Bpe.base_ranks(), {}, Pattern.Gpt2())
        print(f"{Core.special_tokens_set(enc)} {Core.special_tokens_set(none)}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    ["<|endoftext|>", "<|fim_prefix|>"] []
    ```
    """
    return listSortBy(mapKeys(enc.special_tokens), Unicode.cmp_text)
