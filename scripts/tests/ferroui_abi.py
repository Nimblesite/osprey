#!/usr/bin/env python3
"""[FERROUI-RAW] Every C call @osprey/ferroui emits has the ABI Clang gives the pinned ferroui.h (C11).

Compiles the package's suite (which calls every binding) to LLVM IR and compares each `declare ... @ferro_*`
with Clang's lowering of the same functions from ferroui.h: one mismatch, or fewer than all of the header's
functions, fails. Every Osprey function handed to a `Ferro*Fn` parameter must also have the ABI Clang gives
that callback typedef, since the declaration alone erases it to a pointer. Ported from Osprey Native's host test (src/toolchain/hosts/ferroui/tests/signatures.py).

    python3 scripts/tests/ferroui_abi.py <osprey binary> <suite dir> <ferroui.h> <gc|arc>
"""

import pathlib
import re
import subprocess
import sys


def abi_type(spelling: str) -> str:
    # The Osprey text backend still spells pointer pointees; modern Clang emits opaque pointers.
    word = spelling.split()[0]
    return "ptr" if word.endswith("*") else word


def signature(returns: str, arguments: str) -> tuple[str, tuple[str, ...]]:
    return abi_type(returns.split()[-1]), tuple(abi_type(a) for a in arguments.split(", ") if a)


def declarations(ir: str, prefix: str = "ferro_") -> dict[str, tuple[str, tuple[str, ...]]]:
    found = re.findall(r"^declare ([^\n@]+)@(" + prefix + r"\w+)\(([^)]*)\)", ir, re.M)
    return {name: signature(returns, arguments) for returns, name, arguments in found}


def callback_parameters(header: str) -> dict[str, dict[int, str]]:
    """Each function's parameters of a callback typedef (`Ferro*Fn`), by position."""
    result = {}
    for name, params in re.findall(r"\b(ferro_\w+)\s*\(([^)]*)\)\s*;", header):
        typed = {i: m[1] for i, p in enumerate(params.split(",")) if (m := re.match(r"\s*(Ferro\w+Fn)\b", p))}
        if typed:
            result[name] = typed
    return result


def passed_callbacks(ir: str, function: str, position: int) -> list[str]:
    """The LLVM signature of every Osprey function the IR passes at `position` of a call to `function`."""
    found = []
    for body in re.findall(r"^define [^\n]*\{\n(.*?)^}", ir, re.M | re.S):
        casts = dict(re.findall(r"(%[\w.]+) = bitcast (\w+ \([^)]*\))\* @\S+ to i8\*", body))
        for args in re.findall(r"\bcall [^\s@]+ @" + function + r"\(([^)]*)\)", body):
            operand = args.split(", ")[position].split()[-1]
            found += [casts[operand]] if operand in casts else []
    return found


def callback_mismatches(ir: str, header: pathlib.Path) -> tuple[list[str], int]:
    """Every passed callback against its typedef; a typedef no call site exercises is a mismatch too."""
    uses = callback_parameters(header.read_text())
    typedefs = sorted({t for typed in uses.values() for t in typed.values()})
    source = '#include "ferroui.h"\n' + "".join(f"__typeof__(*({t})0) probe_{t};\nvoid *keep_{t} = (void *)&probe_{t};\n"
                                                 for t in typedefs)
    expected = declarations(clang(source, header), "probe_")
    mismatches, sites, exercised = [], 0, set()
    for function, typed in sorted(uses.items()):
        for position, typedef in typed.items():
            for passed in passed_callbacks(ir, function, position):
                sites += 1
                exercised.add(typedef)
                returns, arguments = passed.removesuffix(")").split(" (", 1)
                if signature(returns, arguments) != expected[f"probe_{typedef}"]:
                    mismatches.append(f"{function} #{position}: {passed} is not {typedef} {expected[f'probe_{typedef}']}")
    mismatches += [f"{t}: no Osprey function is ever passed for it" for t in typedefs if t not in exercised]
    return mismatches, sites


def clang(source: str, header: pathlib.Path) -> str:
    return subprocess.check_output(
        ["clang", "-std=c11", "-Werror", "-I", str(header.parent), "-S", "-emit-llvm", "-x", "c", "-", "-o", "-"],
        input=source, text=True, timeout=60)


def header_functions(header: pathlib.Path) -> set[str]:
    return set(re.findall(r"^\w[\w\s\*]*?\b(ferro_\w+)\s*\(", header.read_text(), re.M))


def main() -> int:
    osprey, suite, header, memory = sys.argv[1], sys.argv[2], pathlib.Path(sys.argv[3]), sys.argv[4]
    ir = subprocess.check_output([osprey, suite, "--llvm", f"--memory={memory}"], text=True, timeout=300)
    observed = declarations(ir)
    source = '#include "ferroui.h"\n' + "".join(f"__typeof__(&{n}) check_{n} = &{n};\n" for n in sorted(observed))
    expected = declarations(clang(source, header))
    missing = header_functions(header) - observed.keys()
    callbacks, sites = callback_mismatches(ir, header)
    if not expected or expected != observed or missing or callbacks or not sites:
        print(f"FerroUI ABI mismatch ({memory}): {sorted(expected.items() ^ observed.items())}; "
              f"never called: {sorted(missing)}; callbacks ({sites} passed): {callbacks}", file=sys.stderr)
        return 1
    print(f"{memory}: all {len(observed)} ferroui.h functions and {sites} passed callbacks match Clang's C11 ABI.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
