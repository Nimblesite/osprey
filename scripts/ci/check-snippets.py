# osprey: flavor=python
"""[CI-SNIPPETS-LINT] Osprey code in Markdown is held to the lints that Osprey files are held to.

Every ```osprey, ```osp, ```osprey-ml and ```ospml block of every tracked .md file goes through the compiler on its own. One that is
a program must have no warning. One that shows a warning on purpose names its rules, and must have exactly those:
    ```osprey warns=repeated-literal,unused-private
Many blocks are no program: they use a name that the text around them explains, or show code that is refused. The compiler stops at
their errors, before it lints, so the last line says how many of the blocks were linted.
Run: OSPREY_BIN=<compiler> osprey scripts/ci/check-snippets.py --run
"""

WORK = "target/check-snippets"
COMPILER = "\"${OSPREY_BIN:-target/release/osprey}\""
FENCE = "```"
WARNS = "warns="


class Snippet:
    place: str
    suffix: str
    warns: str
    code: str


class Scan:
    line: int
    closing: str
    open: Snippet
    found: list[Snippet]


def nothing():
    return Snippet(place="", suffix="", warns="", code="")


def ignore(_handle, _kind, _text):
    pass


def text(path):
    return unwrap_or(readFile(path), "")


def run(command):
    match spawnProcess(command, ignore):
        case Success(value=handle):
            code = unwrap_or(awaitProcess(handle), -1)
            cleanupProcess(handle)
            return code
        case Error:
            return -1


def suffix_of(language):
    if language == "osprey" or language == "osp":
        return "osp"
    elif language == "osprey-ml" or language == "ospml":
        return "ospml"
    else:
        return ""


def after(whole, mark):
    """What follows the first `mark`, or nothing."""
    return drop(whole, unwrap_or(indexOf(whole, mark), len(whole)) + len(mark)) if contains(whole, mark) else ""


def opened(path, number, fence):
    words = unwrap_or(split(trim(drop(fence, len(FENCE))), " "), [])
    return Snippet(place=f"{path}:{number}", suffix=suffix_of(unwrap_or(listGet(words, 0), "")), warns=trim(after(fence, WARNS)), code="")


def longer(snippet, line):
    return Snippet(place=snippet.place, suffix=snippet.suffix, warns=snippet.warns, code=snippet.code + line + "\n")


def step(path, scan, line):
    number = scan.line + 1
    fence = trim(line)
    if scan.closing == "" and startsWith(fence, FENCE):
        return Scan(line=number, closing=FENCE, open=opened(path, number, fence), found=scan.found)
    elif scan.closing == "":
        return Scan(line=number, closing="", open=scan.open, found=scan.found)
    elif fence == scan.closing:
        return Scan(line=number, closing="", open=scan.open, found=listAppend(scan.found, scan.open))
    else:
        return Scan(line=number, closing=scan.closing, open=longer(scan.open, line), found=scan.found)


def snippets_in(path):
    scan = foldList(lines(text(path)), Scan(line=0, closing="", open=nothing(), found=[]), lambda s, line: step(path, s, line))
    return filterList(scan.found, lambda s: s.suffix != "")


def put(path, content):
    """1 for a file that can't be written: its snippet then leaves no answer, and fails."""
    match writeFile(path, content):
        case Success():
            return 0
        case Error:
            return 1


def written(index, snippet):
    """The snippet and the script that compiles it."""
    name = f"{WORK}/{index}"
    compile = f"{COMPILER} {name}.{snippet.suffix} --llvm --quiet"
    lint = f"{compile} --warnings-as-errors > /dev/null 2> {name}.log"
    command = f"{compile} > /dev/null 2> {name}.log\ncode=$?\n[ $code != 0 ] || {lint} || code=2\necho $code > {name}.code\n"
    return put(f"{name}.{snippet.suffix}", snippet.code) + put(f"{name}.sh", command)


def rules_in(log):
    """The rules that the compiler names under its warnings: `2 warnings (consecutive-print, unused-private)`."""
    counts = filterList(lines(log), lambda line: contains(line, " warning") and endsWith(line, ")") and not contains(line, ": "))
    listed = after(unwrap_or(listGet(counts, 0), ""), "(")
    return join(mapList(unwrap_or(split(take(listed, len(listed) - 1), ","), []), trim), ",") if listed != "" else ""


def code_of(index):
    """0 for a program without a warning, 2 for one that has some, and 1 for code that is no program."""
    return unwrap_or(parseInt(trim(text(f"{WORK}/{index}.code"))), -1)


def problem(index, snippet):
    log = text(f"{WORK}/{index}.log")
    code = code_of(index)
    if code < 0 or code > 2:
        return f"FAIL {snippet.place}\n    the compiler gave no answer (exit {code})\n"
    elif code == 1:
        return "" if snippet.warns == "" else f"FAIL {snippet.place}\n    it must warn of {snippet.warns}, and does not compile\n{log}\n"
    elif rules_in(log) == snippet.warns and (code == 0) == (snippet.warns == ""):
        return ""
    else:
        return f"FAIL {snippet.place}: warns of [{rules_in(log)}], and may warn of [{snippet.warns}]\n{log}\n"


def report(snippets):
    indices = toList(range(0, len(snippets)))
    found = filterList(mapList(indices, lambda i: problem(i, unwrap_or(listGet(snippets, i), nothing()))), lambda said: said != "")
    linted = len(filterList(indices, lambda i: code_of(i) == 0 or code_of(i) == 2))
    return join(found, "") + f"{len(snippets)} snippets, {linted} programs linted, {len(found)} failed"


def checked_snippets(workers):
    snippets = foldList(lines(text(f"{WORK}/files.txt")), [], lambda all, path: listConcat(all, snippets_in(path)))
    _scripts = mapList(toList(range(0, len(snippets))), lambda i: written(i, unwrap_or(listGet(snippets, i), nothing())))
    _pool = run(f"find {WORK} -name '*.sh' | xargs -P {workers} -n 1 sh")
    return report(snippets)


def main_report():
    workers = unwrap_or(env("OSPREY_TEST_JOBS"), "16")
    listed = run(f"rm -rf {WORK} && mkdir -p {WORK} && git ls-files '*.md' > {WORK}/files.txt")
    return checked_snippets(workers) if listed == 0 else "the Markdown files can't be listed, 1 failed"


def checked():
    """An arithmetic fault ends the check, and its Error answers the whole run ([ERR-RESULT])."""
    match attempt(main_report):
        case Success(value=said):
            return said
        case Error(message=_):
            return "an arithmetic fault stopped the check, 1 failed"


print(checked())
