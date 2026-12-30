"""What jq 1.7.1 itself says about a program, in the form the tests keep it.

oracle.py FILE...    writes recorded/<name>.jsonl beside this file: one [program, input, flags, answer] on each line.
A FILE ending in .test holds jq's own tests (program, input and outputs in blocks). In any other file each line is `program ;; input ;; flags`.
The answer always comes from jq, never from Deezl. What jq does not finish, or crashes on, has no right answer and is left out.
"""
import json
import os
import re
import resource
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

REFUSED = "REFUSED"
SECONDS, MEMORY = 5, 1200 << 20


def limited():
    resource.setrlimit(resource.RLIMIT_AS, (MEMORY, MEMORY))


def told(command, given):
    """What a program prints, errors included, or None when it does not end in time."""
    try:
        done = subprocess.run(command, input=given.encode("utf-8", "surrogateescape"), stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=SECONDS, preexec_fn=limited)
    except subprocess.TimeoutExpired:
        return None, 0
    return done.stdout.decode("utf-8", "replace"), done.returncode


def plain(text):
    """jq's messages without its own name and the place in its input."""
    text = re.sub(r"^jq: error \(at [^)]*\)( \(not a string\))?: ", r"error\1: ", text, flags=re.M)
    return text.replace("jq: parse error: ", "parse error: ")


def answer(program, given, flags):
    with tempfile.NamedTemporaryFile() as file:
        file.write(program.encode("utf-8", "surrogateescape"))
        file.flush()
        text, status = told(["jq", "--unbuffered", *flags, "-f", file.name], given)
    if text is None or "Assertion" in text or "cannot allocate memory" in text:
        return None
    return REFUSED if status == 3 else plain(text)


def blocks(text):
    held = []
    for line in text.split("\n") + [""]:
        if line.startswith("#") and not held:
            continue
        if line.strip():
            held.append(line)
        elif held:
            yield held
            held = []


def checks(path):
    with open(path, encoding="utf-8", errors="surrogateescape") as file:
        text = file.read()
    if path.endswith(".test"):
        for block in blocks(text):
            fails = block[0].startswith("%%FAIL")
            yield block[1 if fails else 0], "null" if fails or len(block) < 2 else block[1], ["-c"]
        return
    for line in text.split("\n"):
        if line and not line.startswith("##"):
            program, *more = line.split(" ;; ")
            yield program, more[0] if more else "null", ["-c", *(more[1].split() if len(more) > 1 else [])]


def record(path):
    here = os.path.join(os.path.dirname(os.path.abspath(__file__)), "recorded")
    every = list(checks(path))
    with ThreadPoolExecutor() as pool:
        answers = list(pool.map(lambda one: answer(*one), every))
    name = os.path.basename(path).rsplit(".", 1)[0]
    with open(os.path.join(here, name + ".jsonl"), "w", encoding="utf-8", errors="surrogateescape") as out:
        for (program, given, flags), said in zip(every, answers):
            if said is not None:
                out.write(json.dumps([program, given, flags, said], ensure_ascii=False) + "\n")


if __name__ == "__main__":
    for one in sys.argv[1:]:
        record(one)
