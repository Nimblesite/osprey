#!/usr/bin/env python3
"""Merges LCOV reports into one on stdout: a line's or a function's hits add up
across reports, so a line or function any shard ran counts as hit. Function
records are kept so the Rust gate can read functions as well as lines (#232).

A v0-mangled Rust symbol names its crate with a disambiguator (`Cs6tTW5Rk7iea_`)
that differs between the builds of the same crate in different shards, so the
key drops it: one function is one record, not one per shard's build. A build that never uses
a generic function writes it once more with `p` for each type argument: a shell
that no caller can reach. It goes where the same file has a real instance of
the same function: of the same path and line, whatever its type arguments."""
import re
import sys
from collections import defaultdict

CRATE_DISAMBIGUATOR = re.compile(r"Cs[0-9A-Za-z]*_")
DISAMBIGUATOR = re.compile(r"s[0-9A-Za-z]*_")
BASE_62 = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"


def function_key(name):
    """`name` without its crate disambiguators: the same function in every build."""
    return CRATE_DISAMBIGUATOR.sub("C", name)


class Mangled:
    """Reads a v0-mangled name (https://doc.rust-lang.org/rustc/symbol-mangling/v0.html) for the path of its function,
    without type arguments, and for whether one of those is left open."""

    def __init__(self, name):
        self.name, self.at, self.is_open = name, 2, False

    def take(self, pattern):
        """What `pattern` matches here. A name that isn't mangled as expected raises ValueError."""
        found = re.compile(pattern).match(self.name, self.at)
        if not found:
            raise ValueError(f"{self.name}: no {pattern} at {self.at}")
        self.at = found.end()
        return found[0]

    def function(self):
        """The function's path, once the whole name was read, up to what the compiler hangs on it."""
        path = self.path()
        here = self.is_open
        if self.name[self.at :][:1] not in ("", ".", "$"):
            self.path()
        self.take("(?=$|[.$])")
        return path, here

    def until_end(self, read):
        """What `read` reads until the list ends."""
        while not self.name.startswith("E", self.at):
            read()
        self.at += 1

    def back(self, read):
        """What `read` reads where a back reference points."""
        digits = self.take("[0-9A-Za-z]*_")[:-1]
        place = 2 + sum(BASE_62.index(digit) * 62**power for power, digit in enumerate(reversed(digits))) + bool(digits)
        if place >= self.at:
            raise ValueError(f"{self.name}: a reference to what comes later")
        here, self.at = self.at, place
        found, self.at = read(), here
        return found

    def identifier(self):
        number = self.take(f"(?:{DISAMBIGUATOR.pattern})?")
        length = int(self.take("u?(?:0|[1-9][0-9]*)_?").strip("u_"))
        self.at += length
        return f"{number}{self.name[self.at - length : self.at]}"

    def implementation(self):
        """The impl block, by its place and its number: what it is for may hold type arguments."""
        return self.take(f"(?:{DISAMBIGUATOR.pattern})?") + self.path()

    def path(self):
        kind = self.take("[CMXYNIB]")
        if kind == "C":
            return DISAMBIGUATOR.sub("", self.identifier(), count=1)
        if kind == "N":
            space = self.take("[A-Za-z]")
            return f"{self.path()}::{space}{self.identifier()}"
        if kind == "I":
            path = self.path()
            self.until_end(self.argument)
            return path
        return self.back(self.path) if kind == "B" else self.of_type(kind)

    def of_type(self, kind):
        """A path that begins with a type: in an impl block, or in a trait."""
        place = "" if kind == "Y" else self.implementation()
        self.type()
        return f"<{place}>" if kind == "M" else f"<{place} as {self.path()}>"

    def argument(self):
        if self.name[self.at] in "LK":
            return self.take("L[0-9A-Za-z]*_") if self.name[self.at] == "L" else (self.take("K"), self.constant())
        return self.type()

    def constant(self):
        if self.name[self.at] in "pB":
            return self.type()
        return self.take("[a-z]n?[0-9a-f]*_")

    def type(self):
        if self.name[self.at] in "CMXYNI":
            return self.path()
        kind = self.take("[a-zASTRQPOFDB]")
        self.is_open = self.is_open or kind == "p"
        self.inside(kind)
        return kind

    def inside(self, kind):
        """The types that a type of this kind is made of."""
        if kind == "B":
            self.back(self.type)
        elif kind == "T":
            self.until_end(self.type)
        elif kind == "F":
            self.take("(?:G[0-9A-Za-z]*_)?U?")
            self.take("(?:KC)?") or (self.name.startswith("K", self.at) and (self.take("K"), self.identifier()))
            self.until_end(self.type)
            self.type()
        elif kind == "D":
            self.take("(?:G[0-9A-Za-z]*_)?")
            self.until_end(self.bound)
            self.take("L[0-9A-Za-z]*_")
        elif kind in "ASRQPO":
            self.take("(?:L[0-9A-Za-z]*_)?" if kind in "RQ" else "")
            self.type()
            if kind == "A":
                self.constant()

    def bound(self):
        self.path()
        while self.name.startswith("p", self.at):
            self.take("p")
            self.identifier()
            self.type()


def function_of(name):
    """The path of the function that `name` is an instance of, and whether it is a shell. A name that can't be read is
    a function of its own."""
    try:
        return Mangled(name).function() if name.startswith("_R") else (name, False)
    except (ValueError, IndexError, RecursionError):
        return name, False


def without_shells(functions, instances):
    """The functions of one file, less each shell beside a real instance. A generic that nothing uses keeps its shell."""
    place = lambda name: (functions[name], instances[name][0])
    real = {place(name) for name in functions if not instances[name][1]}
    return {name: number for name, number in functions.items() if not instances[name][1] or place(name) not in real}


def merged(paths):
    """Hits per line, and per function with its first line, per source file, over every report."""
    lines = defaultdict(lambda: defaultdict(int))
    functions = defaultdict(dict)
    calls = defaultdict(lambda: defaultdict(int))
    instances = {}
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
                    key = function_key(name)
                    functions[source].setdefault(key, int(number))
                    if key not in instances:
                        instances[key] = function_of(name)
                elif line.startswith("FNDA:"):
                    hits, name = line[5:].strip().split(",", 1)
                    calls[source][function_key(name)] += int(hits)
    return lines, {source: without_shells(found, instances) for source, found in functions.items()}, calls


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
