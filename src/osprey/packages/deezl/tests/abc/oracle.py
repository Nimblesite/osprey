"""Every note of the tunes in an ABC file, from the MIDI file that abc2midi makes, in the words of the Osprey program.
Usage: python3 oracle.py PROGRAM (needs the abcmidi package). abc2midi shortens every note by a tick and starts it a tick late."""
import os, re, struct, subprocess, sys, tempfile

NAMES = "C C# D D# E F F# G G# A A# B".split()
QUARTER = 480
STRIKE = 10


def number(data, at):
    """A number in seven bits a byte, and the place after it."""
    value = 0
    while True:
        value, at = value << 7 | data[at] & 127, at + 1
        if data[at - 1] < 128:
            return value, at


def track(data, at, end):
    """The notes (start, length, pitch) of one track, and its tempos (start, millionths of a second for a quarter note)."""
    now, status, begun, notes, tempos = 0, 0, {}, [], []
    while at < end:
        wait, at = number(data, at)
        now += wait
        if data[at] in (240, 247, 255):
            kind = data[at + 1] if data[at] == 255 else 0
            size, at = number(data, at + (2 if data[at] == 255 else 1))
            if kind == 81:
                tempos.append((max(0, now - 1), int.from_bytes(data[at:at + size], "big")))
            at += size
            continue
        if data[at] >= 128:
            status, at = data[at], at + 1
        kind = status >> 4
        if kind in (12, 13):
            at += 1
            continue
        pitch, loud, at = data[at], data[at + 1], at + 2
        if kind == 9 and loud:
            begun.setdefault(pitch, []).append(now)
        elif kind in (8, 9) and begun.get(pitch):
            start = begun[pitch].pop(0)
            notes.append((start, now - start, pitch))
    return sorted(notes), tempos


def tracks(path):
    """All that one MIDI file plays, in ticks of a 480th of a quarter note."""
    data = open(path, "rb").read()
    _, count, division = struct.unpack(">HHH", data[8:14])
    at, voices, tempos = 14, [], []
    for _ in range(count):
        size = struct.unpack(">I", data[at + 4:at + 8])[0]
        notes, changes = track(data, at + 8, at + 8 + size)
        at += 8 + size
        voices.append([(start * QUARTER // division, length * QUARTER // division, pitch) for start, length, pitch in notes])
        tempos += [(start * QUARTER // division, speed) for start, speed in changes]
    return voices, tempos


def together(notes):
    """In a tune of several voices abc2midi goes on striking the notes of a chord 10 ticks apart. They still end as one."""
    first = {}
    for start, length, _ in notes:
        first[start + length] = min(first.get(start + length, start), start)
    return [(first[start + length], start + length - first[start + length], pitch) if (start - first[start + length]) % STRIKE == 0 else (start, length, pitch) for start, length, pitch in notes]


def written(voices, tempos, title):
    lines = [f"tune {title}"] + [f"tempo {start} {speed}" for start, speed in tempos]
    for voice in voices:
        lines += ["voice"] + [f"{start} {length} {NAMES[pitch % 12]}{pitch // 12 - 1}" for start, length, pitch in voice]
    return "\n".join(lines) + "\n"


def one_tune(text):
    """What abc2midi plays and what it complains about. It would strike the notes of a chord one after the other, and swing a hornpipe."""
    text = re.sub(r"(?m)^R:.*\n", "", text)
    text = re.sub(r"(?m)^K:", "%%MIDI chordattack 0\nK:", text, count=1)
    with tempfile.TemporaryDirectory() as folder:
        with open(f"{folder}/a.abc", "w", encoding="utf-8") as out:
            out.write(text + "\n")
        told = subprocess.run(["abc2midi", "a.abc", "-o", "a.mid", "-NGUI"], cwd=folder, capture_output=True, check=False).stdout.decode("latin1")
        if not os.path.exists(f"{folder}/a.mid"):
            return None, told
        voices, tempos = tracks(f"{folder}/a.mid")
    return ([together([(start - 1, length + 1, pitch) for start, length, pitch in voice]) for voice in voices if voice], tempos), told


def answer(program):
    """What the Osprey program has to print, and all that abc2midi says about the tunes."""
    out, said = "", ""
    for text in re.split(r"(?m)^(?=X:)", program)[1:]:
        text = re.split(r"\n[ \t]*\n", text)[0]
        played, told = one_tune(text)
        said += told
        if played is None:
            return None, said
        title = re.search(r"(?m)^T: *(.*?) *$", text)
        out += written(*played, f"{re.search(r'X: *(.*)', text)[1].strip()} {title[1] if title else ''}")
    return out, said


if __name__ == "__main__":
    print(answer(open(sys.argv[1], encoding="utf-8").read())[0], end="")
