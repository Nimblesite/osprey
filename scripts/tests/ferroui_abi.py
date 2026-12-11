#!/usr/bin/env python3
"""[FERROUI-RAW] Every C call @osprey/ferroui emits has the ABI Clang gives the pinned ferroui.h (C11).

Compiles the package's suite (which calls every binding) to LLVM IR and compares each `declare ... @ferro_*`
with Clang's lowering of the same functions from ferroui.h: one mismatch, or fewer than all of the header's
functions, fails. Ported from Osprey Native's host test (src/toolchain/hosts/ferroui/tests/signatures.py).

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


def declarations(ir: str) -> dict[str, tuple[str, tuple[str, ...]]]:
    result = {}
    for returns, name, arguments in re.findall(r"^declare ([^\n@]+)@(ferro_\w+)\(([^)]*)\)", ir, re.M):
        result[name] = (abi_type(returns.split()[-1]), tuple(abi_type(a) for a in arguments.split(", ") if a))
    return result


def header_functions(header: pathlib.Path) -> set[str]:
    return set(re.findall(r"^\w[\w\s\*]*?\b(ferro_\w+)\s*\(", header.read_text(), re.M))


def main() -> int:
    osprey, suite, header, memory = sys.argv[1], sys.argv[2], pathlib.Path(sys.argv[3]), sys.argv[4]
    ir = subprocess.check_output([osprey, suite, "--llvm", f"--memory={memory}"], text=True, timeout=300)
    observed = declarations(ir)
    source = '#include "ferroui.h"\n' + "".join(f"__typeof__(&{n}) check_{n} = &{n};\n" for n in sorted(observed))
    expected = declarations(subprocess.check_output(
        ["clang", "-std=c11", "-Werror", "-I", str(header.parent), "-S", "-emit-llvm", "-x", "c", "-", "-o", "-"],
        input=source, text=True, timeout=60))
    missing = header_functions(header) - observed.keys()
    if not expected or expected != observed or missing:
        print(f"FerroUI ABI mismatch ({memory}): {sorted(expected.items() ^ observed.items())}; "
              f"never called: {sorted(missing)}", file=sys.stderr)
        return 1
    print(f"{memory}: all {len(observed)} ferroui.h functions match Clang's C11 ABI.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
