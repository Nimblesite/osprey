# osprey: flavor=python
"""[CI-SNIPPETS-LINT] check-snippets.py on a small repository: it lints the blocks that are programs, takes a warning only where the
block names it, and refuses a block that names one it doesn't have.
Run: OSPREY_BIN=<compiler> osprey scripts/ci/check-snippets-test.py --run, from the root. Its last line ends in `, 0 failed`.
"""

ROOT = "target/check-snippets-test"
OUT = f"{ROOT}/out.txt"
SETUP = f"rm -rf {ROOT} && mkdir -p {ROOT}/scripts && git init -q {ROOT} && cp scripts/ci/check-snippets.py {ROOT}/scripts/"
CHECK = f"cd {ROOT} && git add a.md b.md && \"$OSPREY_BIN\" scripts/check-snippets.py --run --quiet > out.txt 2>&1"
NAMED = "fn twice(x) = x * 2\n"
TYPED = "fn both(a: string) = a + \"!\"\n"
PRINTS = "print(1)\nprint(2)\n"


class Case:
    fence: str
    code: str
    said: str


def cases():
    return [
        Case(fence="osprey", code=NAMED, said=""),
        Case(fence="osprey", code=TYPED, said="warns of [redundant-annotation], and may warn of []"),
        Case(fence="osp warns=redundant-annotation", code=TYPED, said=""),
        Case(fence="osprey", code=PRINTS, said="warns of [consecutive-print], and may warn of []"),
        Case(fence="osprey warns=unused-private", code=PRINTS, said="warns of [consecutive-print], and may warn of [unused-private]"),
        Case(fence="osprey warns=consecutive-print", code=NAMED, said="warns of [], and may warn of [consecutive-print]"),
        Case(fence="osprey-ml", code="print 1\nprint 2\n", said="warns of [consecutive-print], and may warn of []"),
        Case(fence="ospml", code="twice x = x * 2\n", said=""),
        Case(fence="osprey", code="missing(1)\n", said=""),
        Case(fence="osprey warns=unused-private", code="missing(1)\n", said="it must warn of unused-private, and does not compile"),
        Case(fence="python", code=PRINTS, said=""),
    ]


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


def written(path, content):
    match writeFile(path, content):
        case Success():
            return 0
        case Error:
            return 1


def block(case):
    return f"{case.said}\n\n```{case.fence}\n{case.code}```\n\n"


def wrong(answer, case):
    """1 when the check says something of a sound block, or not what it should of another."""
    return 0 if case.said == "" or contains(answer, case.said) else 1


def checked():
    _made = run(SETUP)
    _written = written(f"{ROOT}/a.md", join(mapList(cases(), block), "")) + written(f"{ROOT}/b.md", "No code here.\n")
    _ran = run(CHECK)
    answer = unwrap_or(readFile(OUT), "")
    refused = len(filterList(cases(), lambda case: case.said != ""))
    total = f"{len(cases()) - 1} snippets, 8 programs linted, {refused} failed"
    failed = foldList(cases(), 0, lambda sum, case: sum + wrong(answer, case)) + (0 if endsWith(trim(answer), total) else 1)
    return (f"{answer}\nit had to end in: {total}\n" if failed > 0 else "") + f"{len(cases()) + 1} checks of check-snippets.py, {failed} failed"


match attempt(checked):
    case Success(value=said):
        print(said)
    case Error(message=_):
        print("an arithmetic fault stopped the test, 1 failed")
