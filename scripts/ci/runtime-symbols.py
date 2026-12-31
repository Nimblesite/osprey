# osprey: flavor=python
"""[FFI-LINK-OLDEST-GLIBC] What we ship for Linux links and runs with the oldest C library the spec names.

The archives and the compiler are built on a newer system than some users have. A symbol that only its C library has builds there
without a word, and then no program links on an older one. This looks up each undefined symbol in the C library of the build.
Run: osprey scripts/ci/runtime-symbols.py --run, with FILES="<archives and programs>" to look at others, LIBC="<libc.so.6>"
to look them up in another one, and OLDEST=<minor version> for another limit.
"""

WORK = "target/runtime-symbols"
FILES = "${FILES:-target/release/osprey src/toolchain/compiler/lib/*.a}"
LIBC = "${LIBC:-$(ldconfig -p | awk '/libc\\.so\\.6 .*x86-64/ {print $NF; exit}')}"
OFFERED = f"objdump -T \"{LIBC}\" | grep -oE 'GLIBC_2\\.[0-9]+\\)? +[A-Za-z0-9_]+$' | tr -d ')' | sed 's/^GLIBC_2\\.//' > {WORK}/offered.txt"
NEEDED = f"for file in {FILES}; do case $file in *.a) nm -u $file;; *) nm -D -u $file;; esac || exit 1; done > {WORK}/raw.txt"
NAMES = f"awk '$1 == \"U\" || $1 == \"w\" {{sub(/@.*/, \"\", $2); print $2}}' {WORK}/raw.txt | sort -u > {WORK}/needed.txt"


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


def listed(name):
    return filterList(lines(unwrap_or(readFile(f"{WORK}/{name}.txt"), "")), lambda line: line != "")


def word(line, at):
    return unwrap_or(listGet(filterList(unwrap_or(split(line, " "), []), lambda part: part != ""), at), "")


def number(said, otherwise):
    match parseInt(said):
        case Success(value=read):
            return read
        case Error:
            return otherwise


def oldest():
    return number(unwrap_or(env("OLDEST"), ""), 39)


def refusal(needed, line):
    name = word(line, 1)
    return f"FAIL `{name}` is new in glibc 2.{word(line, 0)}\n" if len(filterList(needed, lambda one: one == name)) > 0 else ""


def report():
    offered = listed("offered")
    needed = listed("needed")
    found = filterList(mapList(filterList(offered, lambda line: number(word(line, 0), 0) > oldest()), lambda line: refusal(needed, line)), lambda said: said != "")
    if len(offered) == 0 or len(needed) == 0:
        return "no symbols were read, 1 failed"
    else:
        return join(found, "") + f"{len(needed)} symbols looked up for glibc 2.{oldest()}, {len(found)} failed"


ready = run(f"rm -rf {WORK} && mkdir -p {WORK} && {OFFERED} && {NEEDED} && {NAMES}")
print(report() if ready == 0 else "the symbols can't be read, 1 failed")
