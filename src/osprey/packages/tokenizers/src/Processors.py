# osprey: flavor=python
# osprey: namespace=tokenizers
# osprey: module=Processors
"""The TemplateProcessing post-processor for the BERT template.

Implements tokenizers' TemplateProcessing semantics for the templates
single = `[CLS]:0 $A:0 [SEP]:0` and pair = `[CLS]:0 $A:0 [SEP]:0 $B:1 [SEP]:1`.
Special tokens get offset (0, 0); sequence A tokens get type id 0 and sequence
B tokens type id 1, with the final [SEP] also 1.
"""

from tokenizers.Unicode import map_indexed

__all__ = [
    "Offset", "Encoding", "empty_encoding", "concat_two", "bert_template",
]


class Offset:
    """A [start, end) span in the original input (char offsets in an Encoding)."""
    start: int
    end: int


class Encoding:
    """ids, tokens, offsets and type ids of one encoded sequence."""
    ids: list[int]
    tokens: list[str]
    offsets: list[Offset]
    type_ids: list[int]


def empty_encoding():
    """An Encoding with no tokens.

    # Examples
    ```osprey
    def show():
        print(empty_encoding())

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    { ids: [], tokens: [], offsets: [], type_ids: [] }
    ```
    """
    return Encoding(ids=[], tokens=[], offsets=[], type_ids=[])


def set_type_ids(enc, tid):
    """A copy of enc whose every token has type id `tid`."""
    return Encoding(ids=enc.ids, tokens=enc.tokens, offsets=enc.offsets, type_ids=map_indexed(enc.ids, lambda _: tid))


def special_encoding(id, token, tid):
    """A one-token special Encoding at offset (0, 0)."""
    return Encoding(ids=[id], tokens=[token], offsets=[Offset(start=0, end=0)], type_ids=[tid])


def concat_encodings(encs):
    """One Encoding concatenating a list of Encodings."""
    return fold(range(len(encs)), empty_encoding(), lambda acc, i: concat_two(acc, unwrap_or(listGet(encs, i), empty_encoding())))


def concat_two(a, b):
    """One Encoding concatenating a and b.

    # Examples
    ```osprey
    def show():
        print(concat_two(special_encoding(1, "[CLS]", 0), special_encoding(2, "[SEP]", 1)))

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    { ids: [1, 2], tokens: ["[CLS]", "[SEP]"], offsets: [{ start: 0, end: 0 }, { start: 0, end: 0 }], type_ids: [0, 1] }
    ```
    """
    return Encoding(
        ids=listConcat(a.ids, b.ids),
        tokens=listConcat(a.tokens, b.tokens),
        offsets=listConcat(a.offsets, b.offsets),
        type_ids=listConcat(a.type_ids, b.type_ids),
    )


def bert_template(encodings, cls_id, sep_id):
    """[CLS] $A [SEP] for one sequence, [CLS] $A [SEP] $B [SEP] for a pair,
    with type ids 0 for A and 1 for B.

    # Examples
    ```osprey
    def show():
        enc = Encoding(ids=[7, 8], tokens=["a", "b"], offsets=[Offset(start=0, end=1), Offset(start=1, end=2)], type_ids=[0, 0])
        print(f"{bert_template([enc], 1, 2)} {bert_template([enc, enc], 1, 2).type_ids}")

    match attempt(show):
        case Success(_):
            pass
        case Failure(error=e):
            print(e)
    ```
    ```output
    { ids: [1, 7, 8, 2], tokens: ["[CLS]", "a", "b", "[SEP]"], offsets: [{ start: 0, end: 0 }, { start: 0, end: 1 }, { start: 1, end: 2 }, { start: 0, end: 0 }], type_ids: [0, 0, 0, 0] } [0, 0, 0, 0, 1, 1, 1]
    ```
    """
    if len(encodings) == 1:
        a = set_type_ids(unwrap_or(listGet(encodings, 0), empty_encoding()), 0)
        return concat_encodings([special_encoding(cls_id, "[CLS]", 0), a, special_encoding(sep_id, "[SEP]", 0)])
    else:
        a = set_type_ids(unwrap_or(listGet(encodings, 0), empty_encoding()), 0)
        b = set_type_ids(unwrap_or(listGet(encodings, 1), empty_encoding()), 1)
        return concat_encodings([
            special_encoding(cls_id, "[CLS]", 0),
            a,
            special_encoding(sep_id, "[SEP]", 0),
            b,
            special_encoding(sep_id, "[SEP]", 1),
        ])
