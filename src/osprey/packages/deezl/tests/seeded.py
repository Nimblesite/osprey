"""[DEEZL-SEEDED] What every seeded generator shares: where a case goes, and the first line of `expected` for a program without a fixed output.

A generator is `tests/<language>/seeded/generate SEED COUNT FOLDER`. It writes FOLDER/<case>/{program,input,expected}, and works
out `expected` with code or a tool that shares nothing with Deezl.
"""
import os
import random
import sys

REFUSED = "refused"  # refused, and every further line of `expected` occurs in what the user reads
REFUSED_EXACTLY = "refused exactly"  # refused with these sentences, in any order, and no others
EITHER = "refused or finished"  # a damaged program: refused, or the Osprey builds and ends


def arguments():
    seed, count, folder = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
    return random.Random(seed), count, folder


def write(folder, name, program, expected, given=None):
    case = os.path.join(folder, name)
    os.makedirs(case, exist_ok=True)
    files = {"program": program, "expected": expected, "input": given}
    for file, text in files.items():
        if text is not None:
            with open(os.path.join(case, file), "wb") as out:
                out.write(text if isinstance(text, bytes) else text.encode("utf-8"))


def refused(*sentences):
    return "\n".join((REFUSED,) + sentences) + "\n"
