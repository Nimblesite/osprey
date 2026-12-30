# osprey: flavor=python
"""same EXPECTED GOT: prints how two lists of tunes differ, and nothing when they play the same notes. abc2midi rounds times, so a note may
differ by six ticks of 480 to a quarter note; it does not name the voices, gives a line of notes after `&` a track of its own, and leaves out a
voice without notes."""

TICKS = 6
# A quarter note lasts so many millionths of a second until a tune says otherwise.
SPEED = 500000


class Tune:
    title: str
    tempos: Map[str, int]
    notes: list[str]


class Speeds:
    now: int
    rows: list[str]


def part(row, at):
    return unwrap_or(listGet(unwrap_or(split(row, " "), []), at), "")


def number(row, at):
    return unwrap_or(parseInt(part(row, at)), -1)


def wide(value):
    return unwrap_or(padStart(f"{value}", 12, "0"), "")


def is_note(row):
    return number(row, 0) >= 0 and number(row, 1) >= 0 and part(row, 2) != ""


def note(row):
    """A note as `pitch start length`: these sort by pitch, and then by time."""
    return f"{part(row, 2)} {wide(number(row, 0))} {wide(number(row, 1))}"


def grown(tune, row):
    if startsWith(row, "tempo "):
        return Tune(title=tune.title, tempos=mapSet(tune.tempos, wide(number(row, 1)), number(row, 2)), notes=tune.notes)
    elif is_note(row):
        return Tune(title=tune.title, tempos=tune.tempos, notes=listAppend(tune.notes, note(row)))
    else:
        return tune


def is_known(row):
    return startsWith(row, "tune ") or startsWith(row, "tempo ") or startsWith(row, "voice") or is_note(row)


def tune_of(block):
    """One tune from the text after its `tune `."""
    rows = lines(block)
    begun = Tune(title=trim(unwrap_or(listGet(rows, 0), "")), tempos={wide(0): SPEED}, notes=[])
    return foldList(listDrop(rows, 1), begun, grown)


def read(path):
    """The tunes of a file, or none when it says anything else."""
    text = unwrap_or(readFile(path), "")
    blocks = unwrap_or(split(f"\n{text}", "\ntune "), [])
    fits = len(filterList(lines(text), lambda row: not is_known(row))) == 0
    return mapList(listDrop(blocks, 1), tune_of) if fits and startsWith(text, "tune ") else []


def changed(tempos, kept, at):
    speed = unwrap_or(mapGet(tempos, at), SPEED)
    if len(kept.rows) > 0 and abs(wrapSub(kept.now, speed)) <= 1:
        return kept
    else:
        return Speeds(now=speed, rows=listAppend(kept.rows, f"at {at} {speed}"))


def speeds(tempos):
    """Only the real changes of speed."""
    return foldList(listSort(mapKeys(tempos)), Speeds(now=0, rows=[]), lambda kept, at: changed(tempos, kept, at)).rows


def is_far(one, two, room):
    return part(one, 0) != part(two, 0) or abs(wrapSub(number(one, 1), number(two, 1))) > TICKS or abs(wrapSub(number(one, 2), number(two, 2))) > room


def differ(what, want, got, room):
    """The first rows that lie too far from each other."""
    if len(want) != len(got):
        lost = filterList(want, lambda row: not listContains(got, row))
        more = filterList(got, lambda row: not listContains(want, row))
        return [f"{what}: {len(want)} expected, {len(got)} printed. Only expected {join(listTake(lost, 6), ', ')}. Only printed {join(listTake(more, 6), ', ')}"]
    else:
        pairs = mapList(toList(range(0, len(want))), lambda i: pair_of(want, got, i, room))
        return mapList(listTake(filterList(pairs, lambda said: said != ""), 6), lambda said: f"{what}: {said}")


def pair_of(want, got, i, room):
    one = unwrap_or(listGet(want, i), "")
    two = unwrap_or(listGet(got, i), "")
    return f"{one} expected, {two} printed" if is_far(one, two, room) else ""


def compared(want, got):
    if want.title != got.title:
        return [f"{want.title} expected, {got.title} printed"]
    else:
        tempos = differ(f"{want.title}, speeds", speeds(want.tempos), speeds(got.tempos), 1)
        return listConcat(tempos, differ(f"{want.title}, notes", listSort(want.notes), listSort(got.notes), TICKS))


def answer(want, got):
    if len(want) == 0 or len(want) != len(got):
        return ["one side does not play all the tunes"]
    else:
        nothing = Tune(title="", tempos={wide(0): SPEED}, notes=[])
        rows = mapList(toList(range(0, len(want))), lambda i: compared(unwrap_or(listGet(want, i), nothing), unwrap_or(listGet(got, i), nothing)))
        return foldList(rows, [], listConcat)


def told():
    return join(answer(read(unwrap_or(listGet(args(), 0), "")), read(unwrap_or(listGet(args(), 1), ""))), "\n")


match attempt(told):
    case Success(value=found):
        if found != "":
            print(found)
    case Error(message=_):
        print("a sum that is too large stopped the comparison")
