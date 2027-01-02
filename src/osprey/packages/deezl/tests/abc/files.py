# osprey: flavor=python
"""files READER PROGRAM: what the MIDI files that the program writes hold, in the words that it prints itself. It knows nothing of Deezl: it reads
the bytes of the file, as the MIDI format describes them."""

NAMES = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"]
QUARTER = 480
TEMPO = 81


class Number:
    value: int
    next: int


class Event:
    """What happens at a time: a note begins (9) or ends (8) with its pitch, or the tempo (81) changes to a speed."""
    time: int
    kind: int
    value: int


class Track:
    """How far the reading of a track is, and what it met."""
    at: int
    now: int
    status: int
    events: list[Event]


class Played:
    """The notes that still sound, as events, and those that ended, as `start length pitch` that sort by time."""
    open: list[Event]
    notes: list[str]


def ignore(_handle, _kind, _text):
    pass


def run(command):
    match spawnProcess(command, ignore):
        case Success(value=handle):
            code = unwrap_or(awaitProcess(handle), -1)
            cleanupProcess(handle)
            return code
        case Error:
            return -1


def text(path):
    return unwrap_or(readFile(path), "")


def argument(at):
    return unwrap_or(listGet(args(), at), "")


def whole(word):
    return unwrap_or(parseInt(trim(word)), -1)


def bytes_of(path):
    """The bytes of a file as numbers. A MIDI file is no text, so od writes them down first."""
    code = run(f"od -An -v -tu1 '{path}' | grep -oE '[0-9]+' > '{path}.bytes'")
    return mapList(lines(text(f"{path}.bytes")), whole) if code == 0 else []


def byte(data, at):
    return unwrap_or(listGet(data, at), 0)


def big(data, at, size):
    """A number of `size` bytes, the highest first."""
    return foldList(toList(range(at, at + size)), 0, lambda total, i: total * 256 + byte(data, i))


def number(data, at, before):
    """A number in seven bits a byte: every byte but the last is 128 or more."""
    one = byte(data, at)
    value = before * 128 + one % 128
    return Number(value=value, next=at + 1) if one < 128 else number(data, at + 1, value)


def message(data, read, at, now):
    """A message that has no channel: a tempo, or one that says nothing of the notes."""
    meta = byte(data, at) == 255
    size = number(data, at + 2 if meta else at + 1, 0)
    tempo = [Event(time=now, kind=TEMPO, value=big(data, size.next, size.value))] if meta and byte(data, at + 1) == TEMPO else []
    return Track(at=size.next + size.value, now=now, status=read.status, events=listConcat(read.events, tempo))


def played(data, read, status, at, now):
    """A message of a channel. A note that begins with no force ends. Two kinds have one byte behind them, all others two."""
    kind = status // 16
    short = kind == 12 or kind == 13
    sounds = 9 if kind == 9 and byte(data, at + 1) > 0 else 8
    note = [Event(time=now, kind=sounds, value=byte(data, at))] if kind == 8 or kind == 9 else []
    return Track(at=at + 1 if short else at + 2, now=now, status=status, events=listConcat(read.events, note))


def step(data, read):
    wait = number(data, read.at, 0)
    now = read.now + wait.value
    first = byte(data, wait.next)
    if first == 240 or first == 247 or first == 255:
        return message(data, read, wait.next, now)
    elif first >= 128:
        return played(data, read, first, wait.next + 1, now)
    else:
        return played(data, read, read.status, wait.next, now)


def events(data, read, end):
    return read.events if read.at >= end else events(data, step(data, read), end)


def wide(value):
    return unwrap_or(padStart(f"{value}", 9, "0"), "")


def without(sounding, pitch):
    """The notes that go on when the first one of this pitch ends."""
    first = unwrap_or(listGet(sounding, 0), Event(time=0, kind=0, value=pitch))
    rest = listDrop(sounding, 1)
    return rest if first.value == pitch else listConcat([first], without(rest, pitch))


def heard(so_far, event):
    same = filterList(so_far.open, lambda one: one.value == event.value)
    if event.kind == 9:
        return Played(open=listAppend(so_far.open, event), notes=so_far.notes)
    elif event.kind == 8 and len(same) > 0:
        start = unwrap_or(listGet(same, 0), event).time
        note = f"{wide(start)} {wide(event.time - start)} {wide(event.value)}"
        return Played(open=without(so_far.open, event.value), notes=listAppend(so_far.notes, note))
    else:
        return so_far


def part(row, at):
    return whole(unwrap_or(listGet(unwrap_or(split(row, " "), []), at), ""))


def note_line(row, division):
    pitch = part(row, 2)
    return f"{part(row, 0) * QUARTER // division} {part(row, 1) * QUARTER // division} {unwrap_or(listGet(NAMES, pitch % 12), '')}{pitch // 12 - 1}"


def voice(met, division):
    notes = foldList(met, Played(open=[], notes=[]), heard).notes
    return listConcat(["voice"], mapList(listSort(notes), lambda row: note_line(row, division)))


def tempo_line(event, division):
    return f"tempo {max(0, event.time - 1) * QUARTER // division} {event.value}"


def tracks(data, at, left):
    """The events of each track."""
    if left == 0:
        return []
    else:
        end = at + 8 + big(data, at + 4, 4)
        met = events(data, Track(at=at + 8, now=0, status=0, events=[]), end)
        return listConcat([met], tracks(data, end, left - 1))


def written(data, title):
    division = big(data, 12, 2)
    each = tracks(data, 14, big(data, 10, 2))
    tempos = filterList(foldList(each, [], listConcat), lambda event: event.kind == TEMPO)
    voices = foldList(mapList(each, lambda met: voice(met, division)), [], listConcat)
    return listConcat(listConcat([f"tune {title}"], mapList(tempos, lambda event: tempo_line(event, division))), voices)


def file_of(title, many):
    return f"play-{unwrap_or(listGet(unwrap_or(split(title, ' '), []), 0), '')}.mid" if many else "play.mid"


def held(folder, titles):
    """What the file of each tune holds."""
    many = len(titles) > 1
    each = mapList(titles, lambda title: written(bytes_of(f"{folder}/{file_of(title, many)}"), title))
    return join(foldList(each, [], listConcat), "\n")


def told():
    folder = argument(2)
    asked = f"'{argument(0)}' '{argument(1)}'"
    _shown = run(f"{asked} > '{folder}/printed'")
    printed = text(f"{folder}/printed")
    titles = mapList(filterList(lines(printed), lambda row: startsWith(row, "tune ")), lambda row: trim(unwrap_or(substring(row, 5, length(row)), "")))
    if len(titles) == 0:
        return trim(printed)
    else:
        return held(folder, titles) if run(f"cd '{folder}' && {asked} play.mid > played") == 0 else "the program does not write its files"


match attempt(told):
    case Success(value=answer):
        print(answer)
    case Error(message=_):
        print("the file is no MIDI file")
