#!/usr/bin/env python3
"""Merges LCOV reports into one on stdout: a line's or a function's hits add up
across reports, so a line or function any shard ran counts as hit. Function
records are kept so the Rust gate can read functions as well as lines (#232).

A v0-mangled Rust symbol names its crate with a disambiguator (`Cs6tTW5Rk7iea_`)
that differs between the builds of the same crate in different shards, so the
key drops it: one function is one record, not one per shard's build. A build that never uses
a generic function writes it once more with `p` for each type argument: a shell
that no caller can reach. It goes where a real instance is on the same line."""
import re
import sys
from collections import defaultdict

CRATE_DISAMBIGUATOR = re.compile(r"Cs[0-9A-Za-z]*_")
BACK_REFERENCE = re.compile(r"[Bs][0-9A-Za-z]*_")
LENGTH = re.compile(r"([1-9][0-9]*)_?")


def function_key(name):
    """`name` without its crate disambiguators: the same function in every build."""
    return CRATE_DISAMBIGUATOR.sub("C", name)


def is_shell(name):
    """Does `name` leave a type argument open? Identifiers (`5calls`) and back references (`B4_`) are stepped over, and
    `p4Item` binds an associated type."""
    at = 0
    while name.startswith("_R") and at < len(name):
        if name[at] == "p" and not name[at + 1 : at + 2].isdigit():
            return True
        reference = BACK_REFERENCE.match(name, at)
        length = LENGTH.match(name, at)
        at = reference.end() if reference else length.end() + int(length[1]) if length else at + 1
    return False


def without_shells(functions):
    """The functions of one file, less each shell beside a real instance. A generic that nothing uses keeps its shell."""
    real = {number for name, number in functions.items() if not is_shell(name)}
    return {name: number for name, number in functions.items() if number not in real or not is_shell(name)}


def merged(paths):
    """Hits per line, and per function with its first line, per source file, over every report."""
    lines = defaultdict(lambda: defaultdict(int))
    functions = defaultdict(dict)
    calls = defaultdict(lambda: defaultdict(int))
    for path in paths:
        source = None
        with open(path, encoding="utf-8") as report:
            for line in report:
                if line.startswith("SF:"):
                    source = line[3:].strip()
                elif line.startswith("DA:"):
                    number, hits = line[3:].split(",")[:2]
                    lines[source][int(number)] += int(hits)
                elif line.startswith("FN:"):
                    number, name = line[3:].strip().split(",", 1)
                    functions[source].setdefault(function_key(name), int(number))
                elif line.startswith("FNDA:"):
                    hits, name = line[5:].strip().split(",", 1)
                    calls[source][function_key(name)] += int(hits)
    return lines, {source: without_shells(found) for source, found in functions.items()}, calls


def main():
    sys.stdout.reconfigure(newline="\n")  # LCOV is LF on every host, Windows included
    lines, functions, calls = merged(sys.argv[1:])
    for source in sorted(set(lines) | set(functions)):
        print(f"SF:{source}")
        named = functions.get(source, {})
        for name, number in sorted(named.items(), key=lambda item: (item[1], item[0])):
            print(f"FN:{number},{name}")
        for name in sorted(named):
            print(f"FNDA:{calls[source][name]},{name}")
        print(f"FNF:{len(named)}")
        print(f"FNH:{sum(1 for name in named if calls[source][name])}")
        for number, hits in sorted(lines[source].items()):
            print(f"DA:{number},{hits}")
        print(f"LH:{sum(1 for hits in lines[source].values() if hits)}")
        print(f"LF:{len(lines[source])}")
        print("end_of_record")


if __name__ == "__main__":
    main()
