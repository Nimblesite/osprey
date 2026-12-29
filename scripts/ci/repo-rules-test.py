# osprey: flavor=python
"""[CI-REPO-RULES] Plants a violation of each rule of repo-rules.py in a small repository and reads the answer: a planted
one is refused by name, and the same repository without it passes. `make _ci-contracts` runs this before the real check.
Run: OSPREY_BIN=<compiler> osprey scripts/ci/repo-rules-test.py --run, from the root. Its last line ends in `, 0 failed`.
"""

WORK = "target/repo-rules-test"
CRASHED = "the script of this plant crashed"
GIT = "git -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false"
DEBT = "scripts/ci/rule-debt.txt"
OWED = "scripts/proof/proof-guard/owed.txt"
REJECTED = "src/osprey/examples/failscompilation"
# A small repository that keeps every rule, and owes what an old one owes: a long file, a script, a slow job.
SETUP = f"""
rm -rf base && git init -q -b main base && cd base
mkdir -p scripts/ci scripts/proof/proof-guard .github/workflows docs/specs src {REJECTED}
cp "$TOOL" scripts/ci/repo-rules.py
echo target/ > .gitignore
printf '[threshold]\\nmax_duplication_percent = 3.48\\n' > .deslop.toml
seq 520 > src/old.rs
echo 'print(1)' > scripts/old.py
printf '# osprey: flavor=python\\nprint(1)\\n' > scripts/good.py
printf 'jobs:\\n  slow:\\n    timeout-minutes: 45\\n    steps:\\n  quick:\\n    timeout-minutes: 10\\n    steps:\\n  shared:\\n    uses: ./x.yml\\n' > .github/workflows/ci.yml
printf '# Rule [GOOD-NAME]\\n\\nSee [GPT-2](https://example.com). Compiler: 3%% proven. C runtime: 5%% proven.\\n' > docs/specs/a.md
printf 'sums | src/a.c | Every sum is right. (Tested (twice).)\\ncopies | src/b.c | Every copy is whole.\\n' > {OWED}
echo a > {REJECTED}/a.ospo; echo b > {REJECTED}/b.ospo; echo a > {REJECTED}/a.ospo.expectedoutput
echo '# what is owed' > {DEBT}
{GIT} add -A && {GIT} commit -qm base && {GIT} update-ref refs/remotes/origin/main HEAD
"$CHECK" --record
{GIT} add -A && {GIT} commit -qm record && {GIT} update-ref refs/remotes/origin/main HEAD
echo x > src/more.txt && {GIT} add -A && {GIT} commit -qm 'A change' && "$CHECK"
"""


class Plant:
    name: str
    change: str
    answer: str


def planted(name, change, answer):
    return Plant(name=name, change=change, answer=answer)


def ignore(_handle, _kind, _text):
    pass


def text(path):
    return unwrap_or(readFile(path), "")


FILES = [
    planted("a compiled module", "printf '\\0asm' > src/app.wasm", "FAIL src/app.wasm: build output"),
    planted("a program under a plain name", "head -c 400 \"$CHECK\" > src/tool", "FAIL src/tool: build output"),
    planted("a program under a picture's name in dist", "mkdir dist && cp \"$CHECK\" dist/logo.png", "FAIL dist/logo.png: build output"),
    planted("a minified script", "head -c 3000 /dev/zero | tr '\\0' 'a' > src/lib.js", "FAIL src/lib.js: build output"),
    planted("a program as base64", "head -c 9000 \"$CHECK\" | base64 -w0 > src/data.txt", "FAIL src/data.txt:1: build output"),
    planted("a new CPython script", "echo 'print(2)' > scripts/new.py", "FAIL script-language | scripts/new.py | 1: measured"),
    planted("a new shell script", "echo 'echo 2' > scripts/ci/new.sh", "FAIL script-language | scripts/ci/new.sh | 1: measured"),
    planted("a marker that isn't at the top", "seq 9 | sed 's/^/# /' > src/late.py; echo '# osprey: flavor=python' >> src/late.py", "FAIL script-language | src/late.py | 1"),
    planted("a new long file", "seq 501 > src/new.c", "FAIL file-lines | src/new.c | 501: measured"),
    planted("a long file that grew", "seq 521 > src/old.rs", "FAIL file-lines | src/old.rs | 521: measured"),
    planted("a long file that grew, and was recorded", "seq 521 > src/old.rs; \"$CHECK\" --record", "FAIL file-lines | src/old.rs | 521: worse than the base"),
    planted("a new debt that was recorded", "echo 1 > scripts/new.mjs; git add -A; \"$CHECK\" --record", "FAIL script-language | scripts/new.mjs | 1: worse than the base"),
    planted("a long file that shrank and wasn't recorded", "seq 510 > src/old.rs", "FAIL file-lines | src/old.rs | 520: recorded, and not measured"),
    planted("a deleted program that must be rejected", f"git rm -q {REJECTED}/b.ospo", "FAIL floor-rejected-programs"),
    planted("a deleted program, and its count recorded", f"git rm -q {REJECTED}/b.ospo; \"$CHECK\" --record", f"FAIL floor-rejected-programs | {REJECTED} | 1: worse than the base"),
    planted("a floor that somebody else measures, gone", f"echo 'floor-tests | x | 5' >> {DEBT}; {GIT} add -A; {GIT} commit -qm f; {GIT} update-ref refs/remotes/origin/main HEAD; sed -i /floor-tests/d {DEBT}", "FAIL floor-tests | x | 5: a floor of the base is gone"),
]

# Written so that this file has no such ID itself.
NUMBERED = "FOO-12"
JOBS = ".github/workflows/ci.yml"
WORDS = [
    planted("a job's limit raised", f"sed -i 's/timeout-minutes: 10/timeout-minutes: 90/' {JOBS}", f"FAIL job-minutes | {JOBS}#quick | 90: measured"),
    planted("a slow job's limit raised and recorded", f"sed -i 's/timeout-minutes: 45/timeout-minutes: 50/' {JOBS}; \"$CHECK\" --record", f"FAIL job-minutes | {JOBS}#slow | 50: worse than the base"),
    planted("a job without a limit", f"sed -i '/timeout-minutes: 10/d' {JOBS}", f"FAIL job-minutes | {JOBS}#quick | 360"),
    planted("a limit that is worked out", f"sed -i 's/timeout-minutes: 10/timeout-minutes: ${{{{ 9 * 10 }}}}/' {JOBS}", f"FAIL job-minutes | {JOBS}#quick | 360"),
    planted("a limit from a matrix", f"sed -i 's/    timeout-minutes: 10/    timeout-minutes: ${{{{ matrix.minutes }}}}\\n    strategy:\\n          - minutes: 80/' {JOBS}", f"FAIL job-minutes | {JOBS}#quick | 80"),
    planted("a higher duplication ceiling", "sed -i s/3.48/3.60/ .deslop.toml; \"$CHECK\" --record", "FAIL duplication-ceiling | .deslop.toml | 360: worse than the base"),
    planted("a spec ID with a number", f"echo '## Rule [{NUMBERED}]' >> docs/specs/a.md", f"FAIL docs/specs/a.md:4:[{NUMBERED}]"),
    planted("a number inside a spec ID, in code", f"echo '// Implements [{NUMBERED}-BAR]' > src/a.rs", f"FAIL src/a.rs:1:// Implements [{NUMBERED}-BAR]"),
    planted("two scores in one figure", "echo 'The compiler and the C runtime score 87% together.' > README.md", "FAIL README.md:1:The compiler and the C runtime score 87% together."),
    planted("two scores in one figure, in words", "echo 'Proven: compiler and runtime, 87 percent.' > README.md", "one figure for two scores"),
    planted("an average", "echo 'The average score of the compiler and the runtime is 12 per cent' > README.md", "one figure for two scores"),
    planted("a promise that left", f"sed -i /^copies/d {OWED}", "FAIL copies | Every copy is whole."),
    planted("a promise that asks for less", f"sed -i 's/Every copy is whole/Most copies are whole/' {OWED}", "FAIL copies | Every copy is whole."),
    planted("an agent as co-author", f"echo y > src/y.txt; {GIT} add -A; {GIT} commit -qm \"$(printf 'Work\\n\\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>')\"", "an agent is no co-author"),
    planted("another agent as co-author, in small letters", f"{GIT} commit --allow-empty -qm \"$(printf 'Work\\n\\nco-authored-by: Codex <codex@openai.com>')\"", "an agent is no co-author"),
]

FINE = [
    planted("a remark that changed", f"sed -i 's/ (Tested (twice).)/ (Proved.)/' {OWED}", ", 0 failed"),
    planted("a person as co-author", f"{GIT} commit --allow-empty -qm \"$(printf 'Work\\n\\nCo-authored-by: Ann <ann@example.com>')\"", ", 0 failed"),
    planted("a debt paid off and recorded", "seq 510 > src/old.rs; \"$CHECK\" --record", ", 0 failed"),
    planted("a new program that must be rejected", f"echo c > {REJECTED}/c.ospo; git add -A; \"$CHECK\" --record", ", 0 failed"),
    planted("an Osprey script", "printf '#!/usr/bin/env osprey\\n# osprey: flavor=python\\nprint(1)\\n' > scripts/ci/more.py", ", 0 failed"),
]


def run(command):
    match spawnProcess(command, ignore):
        case Success(value=handle):
            code = awaitProcess(handle)
            cleanupProcess(handle)
            return code
        case Error:
            return -1


def written(name, body):
    """The script of one plant: its output is in `name.out`, with `failed` on a line of its own when a command failed."""
    head = f"set -eu\nexport TOOL=$PWD/scripts/ci/repo-rules.py CHECK=$PWD/{WORK}/check\ncd {WORK}\nexec > {name}.out 2>&1\ntrap 'if [ $? -ne 0 ]; then echo {CRASHED}; fi' EXIT"
    match writeFile(f"{WORK}/{name}.sh", f"{head}\n{body}\n"):
        case Success():
            return 0
        case Error:
            return 1


def holds(name, answer):
    said = text(f"{WORK}/{name}.out")
    return contains(said, answer) and not contains(said, CRASHED)


def written_plant(plants, at, kind):
    plant = unwrap_or(listGet(plants, at), planted("?", "false", "?"))
    name = f"{kind}-{at}"
    return written(name, f"rm -rf {name} && cp -R base {name} && cd {name}\n{plant.change}\ngit add -A\n\"$CHECK\"")


def judged(plants, at, kind):
    plant = unwrap_or(listGet(plants, at), planted("?", "false", "?"))
    name = f"{kind}-{at}"
    return "" if holds(name, plant.answer) else f"FAIL {plant.name}: expected `{plant.answer}`, got\n{text(f'{WORK}/{name}.out')}\n"


def all_tried(plants, kind):
    """Every plant runs in a copy of its own, one for each processor at a time."""
    places = toList(map(range(0, len(plants)), lambda at: at))
    _scripts = mapList(places, lambda at: written_plant(plants, at, kind))
    _pool = run(f"find {WORK} -maxdepth 1 -name '{kind}-*.sh' | xargs -P \"$(getconf _NPROCESSORS_ONLN)\" -n 1 bash")
    return filterList(mapList(places, lambda at: judged(plants, at, kind)), lambda said: said != "")


def tests():
    built = run(f"rm -rf {WORK} && mkdir -p {WORK} && \"${{OSPREY_BIN:-osprey}}\" scripts/ci/repo-rules.py --compile --quiet -o {WORK}/check")
    clean = written("base", SETUP) + run(f"bash {WORK}/base.sh")
    if built != 0 or clean != 0 or not holds("base", "repository rules: 0 broken, 0 failed"):
        return f"the repository without a violation is refused ({built}, {clean}):\n{text(f'{WORK}/base.out')}\n1 failed"
    else:
        bad = listConcat(listConcat(all_tried(FILES, "files"), all_tried(WORDS, "words")), all_tried(FINE, "fine"))
        return join(bad, "") + f"repository rules: {len(FILES) + len(WORDS)} violations planted, {len(FINE)} changes allowed, {len(bad)} failed"


def checked():
    """An arithmetic fault ends the test, and its Error answers the whole run ([ERR-RESULT])."""
    match attempt(tests):
        case Success(value=report):
            return report
        case Error(message=_):
            return "an arithmetic fault stopped the test, 1 failed"


print(checked())
