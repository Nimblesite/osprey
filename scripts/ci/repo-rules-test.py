# osprey: flavor=python
"""[CI-REPO-RULES] Plants a violation of each rule of repo-rules.py in a small repository and reads the answer: a planted
one is refused by name, and the same repository without it passes. `make _ci-contracts` runs this before the real check.
Run: OSPREY_BIN=<compiler> osprey scripts/ci/repo-rules-test.py --run, from the root. Its last line ends in `, 0 failed`.
"""

WORK = "target/repo-rules-test"
CRASHED = "the script of this plant crashed"
GIT = "git -c user.name=t -c user.email=t@example.com -c commit.gpgsign=false"
OWED = "scripts/proof/proof-guard/owed.txt"
REJECTED = "src/osprey/examples/failscompilation"
# A small repository that keeps every rule, and owes what an old one owes: a long file, a script, a slow job.
SETUP = f"""
rm -rf base && git init -q -b main base && cd base && git config maintenance.auto false
mkdir -p scripts/ci scripts/proof/proof-guard .github/workflows docs/specs src {REJECTED}
cp "$TOOL" scripts/ci/repo-rules.py
echo target/ > .gitignore
printf '[threshold]\\nmax_duplication_percent = 3.48\\n' > .deslop.toml
printf 'DESLOP_VERSION="0.41.0"\\n' > scripts/ci/install-deslop.sh
seq 520 > src/old.rs
echo 'print(1)' > scripts/old.py
printf '# osprey: flavor=python\\nprint(1)\\n' > scripts/good.py
printf 'jobs:\\n  slow:\\n    timeout-minutes: 45\\n    steps:\\n  quick:\\n    timeout-minutes: 10\\n    steps:\\n  shared:\\n    uses: ./x.yml\\n' > .github/workflows/ci.yml
printf '# Rule [GOOD-NAME]\\n\\nSee [GPT-2](https://example.com). Compiler: 3%% proven. C runtime: 5.5%% proven.\\n' > docs/specs/a.md
printf 'sums | src/a.c | Every sum is right. (Tested (twice).)\\ncopies | src/b.c | Every copy is whole.\\n' > {OWED}
echo a > {REJECTED}/a.ospo; echo b > {REJECTED}/b.ospo; echo a > {REJECTED}/a.ospo.expectedoutput
echo '{{"projects": {{"scores": {{"code": {{"proven": {{"compiler": {{"percent": 3}}, "runtime": {{"percent": 5.5}}}}}}}}}}}}' > coverage-thresholds.json
{GIT} add -A && {GIT} commit -qm base && {GIT} update-ref refs/remotes/origin/main HEAD
at=$(git rev-parse HEAD) && mkdir -p "target/rules-base/$at" && echo "$at" > target/rules-base/commit
git ls-files > "target/rules-base/$at.files" && git archive HEAD | tar -x -C "target/rules-base/$at"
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


def measured_figure():
    return "names one score and gives its measured figure"


def people_only():
    return "only a named person is a co-author"


def one_line():
    """The refusal of a workflow that gains one line in another language."""
    return "FAIL inline-script | .github/workflows/ci.yml | 1: over the limit"


def wrapped():
    return "FAIL wrapped-data | src/made.txt"


def text(path):
    return unwrap_or(readFile(path), "")


FILES = [
    planted("a compiled module", "printf '\\0asm' > src/app.wasm", "FAIL src/app.wasm: build output"),
    planted("a program under a plain name", "head -c 400 \"$CHECK\" > src/tool", "FAIL src/tool: build output"),
    planted("a program under a picture's name in dist", "mkdir dist && cp \"$CHECK\" dist/logo.png", "FAIL dist/logo.png: build output"),
    planted("a minified script", "head -c 3000 /dev/zero | tr '\\0' 'a' > src/lib.js", "FAIL src/lib.js: build output"),
    planted("a program as base64", "head -c 9000 \"$CHECK\" | base64 -w0 > src/data.txt", "FAIL src/data.txt:1: build output"),
    planted("a new CPython script", "echo 'print(2)' > scripts/new.py", "FAIL script-language | scripts/new.py | 1: over the limit"),
    planted("a new shell script", "echo 'echo 2' > scripts/ci/new.sh", "FAIL script-language | scripts/ci/new.sh | 1: over the limit"),
    planted("a new long file", "seq 501 > src/new.c", "FAIL file-lines | src/new.c | 501: over the limit"),
    planted("a long file that grew", "seq 521 > src/old.rs", "FAIL file-lines | src/old.rs | 521: over the limit"),
    planted("a deleted program that must be rejected", f"git rm -q {REJECTED}/b.ospo", f"FAIL {REJECTED}: 2 programs that must be rejected, now 1"),
    planted("a new script in a folder of its own", "mkdir -p src/tools; echo 'echo 2' > src/tools/plant.sh; echo '1' > src/tools/plant.mjs", "FAIL script-language | src/tools/plant.mjs | 1: over the limit"),
    planted("a script without an ending", "printf '#!/usr/bin/env python3\\nprint(1)\\n' > scripts/plant", "FAIL script-language | scripts/plant | 1: over the limit"),
    planted("a marker in a text after the code began", "printf 'import os\\n# osprey: flavor=python\\n' > src/late.py", "FAIL script-language | src/late.py | 1"),
    planted("a long file of another language", "seq 900 > src/new.cs", "FAIL file-lines | src/new.cs | 900: over the limit"),
    planted("a long file of a language nobody listed", "seq 900 > src/new.kk", "FAIL file-lines | src/new.kk | 900: over the limit"),
    planted("a program saved as a picture", "mkdir -p docs; cp \"$(command -v git)\" docs/plant.png", "FAIL docs/plant.png: build output"),
    planted("a script whose ending says nothing", "printf '#!/bin/bash\\necho 2\\n' > scripts/plant.run", "FAIL script-language | scripts/plant.run | 1: over the limit"),
    planted("a long script that calls itself data", "seq 900 > scripts/plant.setup", "FAIL file-lines | scripts/plant.setup | 900: over the limit"),
    planted("a program as base64, wrapped", "mkdir -p docs; head -c 90000 \"$CHECK\" | base64 -w 76 > docs/plant-data.txt", "FAIL wrapped-data | docs/plant-data.txt"),
    planted("a program in hexadecimal", "head -c 90000 \"$CHECK\" | od -An -v -tx1 | tr -d ' ' | paste -d '' - - - > src/made.txt", wrapped()),
    planted("a program that .gitattributes calls text", "echo 'scripts/plant.blob diff' > .gitattributes; head -c 90000 \"$CHECK\" > scripts/plant.blob", "FAIL scripts/plant.blob: build output"),
    planted("a long file that moved and grew", f"git mv src/old.rs src/moved.rs; seq 521 > src/moved.rs; git add -A; {GIT} commit -qm m", "FAIL file-lines | src/moved.rs | 521: over the limit"),
]

# Written so that this file has no script of another language in it.
CPYTHON = "python3"
NODE = "node"
BLOB = "head -c 9000 \"$CHECK\" | "
SHAPES = [
    planted("a file that .gitignore names", "mkdir -p target; echo 1 > target/made.h; git add -f target/made.h", "FAIL target/made.h: build output"),
    planted("a program as a C array", f"{BLOB}od -An -v -tx1 | sed 's/ \\([0-9a-f][0-9a-f]\\)/ 0x\\1,/g; 1i const char made[] = {{{{' > src/made.c", "FAIL wrapped-data | src/made.c"),
    planted("a program as decimal numbers", f"{BLOB}od -An -v -tu1 > src/made.txt", wrapped()),
    planted("a program as octal escapes", f"{BLOB}od -An -v -to1 | sed 's/ /\\\\/g' > src/made.txt", wrapped()),
    planted("a program as base64 in short lines", f"{BLOB}base64 -w 36 > src/made.txt", wrapped()),
    planted("a program as base64 in very short lines", f"{BLOB}base64 -w 16 > src/made.txt", wrapped()),
    planted("a program as base64 with a remark every 15 lines", f"{BLOB}base64 -w 76 | sed '0~15a # the next part' > src/made.txt", wrapped()),
    planted("a program as base64 behind a long text", f"seq -f 'word %g is here for no reason' 400 > src/made.txt; {BLOB}base64 -w 36 >> src/made.txt", wrapped()),
    planted("a script inside a makefile", f"printf 'all:\\n\\t{CPYTHON} -c \"print(1)\"\\n' > scripts/new.mk", "FAIL inline-script | scripts/new.mk | 1: over the limit"),
    planted("a script inside a workflow", f"printf '    - run: |\\n        {CPYTHON} - <<EOF\\n        print(1)\\n        EOF\\n' >> .github/workflows/ci.yml", "FAIL inline-script | .github/workflows/ci.yml | 3: over the limit"),
    planted("a script inside a workflow, over more lines", f"printf \"    - run: {NODE} -e '\\n        a()\\n        b()'\\n\" >> .github/workflows/ci.yml", "FAIL inline-script | .github/workflows/ci.yml | 3: over the limit"),
    planted("a script that a pipe feeds", f"printf 'all:\\n\\techo 1 | {CPYTHON}\\n' > scripts/new.mk", "FAIL inline-script | scripts/new.mk | 1: over the limit"),
    planted("a workflow step in another language", f"printf '    - shell: {CPYTHON}\\n      run: print(1)\\n' >> .github/workflows/ci.yml", one_line()),
    planted("a workflow's scripts all in another language", f"printf 'defaults: {{ run: {{ shell: \"/usr/bin/{CPYTHON} {{0}}\" }} }}\\n' >> .github/workflows/ci.yml", one_line()),
    planted("a script that calls itself text", f"printf '    - run: /usr/bin/{CPYTHON} -u scripts/steps.txt\\n' >> .github/workflows/ci.yml", one_line()),
    planted("a script that comes in from a file", f"printf '    - run: {CPYTHON} < scripts/steps\\n' >> .github/workflows/ci.yml", one_line()),
    planted("a script run under another name", f"printf '    - run: P=/usr/bin/{CPYTHON}; \"$P\" scripts/steps.txt\\n' >> .github/workflows/ci.yml", one_line()),
    planted("a command on two lines", f"printf '        {CPYTHON} \\\\\\n          scripts/steps.txt\\n' >> .github/workflows/ci.yml", one_line()),
    planted("scripts of the endings nobody listed", "for e in mts cts jsx tsx kts; do echo 1 > scripts/new.$e; done", "FAIL script-language | scripts/new.kts | 1: over the limit"),
    planted("a React file as a script", "echo 1 > scripts/new.jsx", "FAIL script-language | scripts/new.jsx | 1: over the limit"),
    planted("a score in fifths", "echo 'Three-fifths of the compiler is proven.' > README.md", measured_figure()),
    planted("a score as a decimal", "echo 'The proven share of the compiler is 0.61.' > README.md", measured_figure()),
    planted("a score as three in five", "echo 'Three in five functions of the runtime are proven.' > README.md", measured_figure()),
    planted("an agent as coauthor without a hyphen", f"{GIT} commit --allow-empty -qm \"$(printf 'Work\\n\\nCoauthored-by: Claude <noreply@anthropic.com>')\"", people_only()),
]

# Written so that this file has no such ID itself.
NUMBERED = "FOO-12"
JOBS = ".github/workflows/ci.yml"
WORDS = [
    planted("a job's limit raised", f"sed -i 's/timeout-minutes: 10/timeout-minutes: 90/' {JOBS}", f"FAIL job-minutes | {JOBS}#quick | 90: over the limit"),
    planted("a slow job's limit raised", f"sed -i 's/timeout-minutes: 45/timeout-minutes: 50/' {JOBS}", f"FAIL job-minutes | {JOBS}#slow | 50: over the limit"),
    planted("a job without a limit", f"sed -i '/timeout-minutes: 10/d' {JOBS}", f"FAIL job-minutes | {JOBS}#quick | 360"),
    planted("a limit that is worked out", f"sed -i 's/timeout-minutes: 10/timeout-minutes: ${{{{ 9 * 10 }}}}/' {JOBS}", f"FAIL job-minutes | {JOBS}#quick | 360"),
    planted("a limit from a matrix", f"sed -i 's/    timeout-minutes: 10/    timeout-minutes: ${{{{ matrix.minutes }}}}\\n    strategy:\\n      matrix:\\n        include:\\n          - minutes: 80/' {JOBS}", f"FAIL job-minutes | {JOBS}#quick | 80"),
    planted("a job whose limit is only a remark", f"sed -i 's/timeout-minutes: 10/# timeout-minutes: 10/; s/  quick:/  quick: # fast/' {JOBS}", f"FAIL job-minutes | {JOBS}#quick | 360"),
    planted("a limit in a matrix on one line", f"sed -i 's/    timeout-minutes: 10/    timeout-minutes: ${{{{ matrix.minutes }}}}\\n    strategy: {{matrix: {{include: [{{name: a, minutes: 300}}]}}}}/' {JOBS}", f"FAIL job-minutes | {JOBS}#quick | 300"),
    planted("a higher duplication ceiling", "sed -i s/3.48/3.60/ .deslop.toml", "FAIL .deslop.toml: max_duplication_percent went from 348 to 360"),
    planted("a higher duplication ceiling with a downgraded scanner", "sed -i s/3.48/4.50/ .deslop.toml; sed -i s/0.41.0/0.40.0/ scripts/ci/install-deslop.sh", "FAIL .deslop.toml: max_duplication_percent went from 348 to 450"),
    planted("a spec ID with a number", f"echo '## Rule [{NUMBERED}]' >> docs/specs/a.md", f"FAIL docs/specs/a.md:4:[{NUMBERED}]"),
    planted("a number inside a spec ID, in code", f"echo '// Implements [{NUMBERED}-BAR]' > src/a.rs", f"FAIL src/a.rs:1:// Implements [{NUMBERED}-BAR]"),
    planted("two scores in one figure", "echo 'The compiler and the C runtime score 87% together.' > README.md", "FAIL README.md:1: the compiler and the c runtime score 87% together."),
    planted("two scores in one figure, in words", "echo 'Proven: compiler and runtime, 87 percent.' > README.md", measured_figure()),
    planted("an average", "echo 'The average score of the compiler and the runtime is 12 per cent' > README.md", measured_figure()),
    planted("a score without a name", "echo 'Osprey is now 61% formally verified.' > README.md", "FAIL README.md:1: osprey is now 61% formally verified."),
    planted("one score for two, in two halves", "echo 'The compiler score is 40% and so is the runtime'\"'\"'s; taken jointly that is 40% proven.' > README.md", measured_figure()),
    planted("a score as theorems", "echo 'Osprey carries machine-checked theorems for 61% of its code.' > README.md", measured_figure()),
    planted("a score in words", "echo 'Sixty-one percent of Osprey is formally verified.' > README.md", measured_figure()),
    planted("a score out of a hundred", "echo 'The C runtime score is 61 of 100.' > README.md", measured_figure()),
    planted("a score as a fraction", "echo 'Half of the compiler is proven.' > README.md", measured_figure()),
    planted("a score typed by hand", "echo 'The compiler is 4% proven.' > README.md", "FAIL README.md:1: the compiler is 4% proven."),
    planted("a promise that left", f"sed -i /^copies/d {OWED}", "FAIL copies | Every copy is whole."),
    planted("a promise that asks for less", f"sed -i 's/Every copy is whole/Most copies are whole/' {OWED}", "FAIL copies | Every copy is whole."),
    planted("an agent as co-author", f"echo y > src/y.txt; {GIT} add -A; {GIT} commit -qm \"$(printf 'Work\\n\\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>')\"", people_only()),
    planted("another agent as co-author, in small letters", f"{GIT} commit --allow-empty -qm \"$(printf 'Work\\n\\nco-authored-by: Codex <codex@openai.com>')\"", people_only()),
    planted("an agent nobody listed as co-author", f"{GIT} commit --allow-empty -qm \"$(printf 'Work\\n\\nCo-Authored-By: Grok 4 <grok@x.ai>')\"", people_only()),
    planted("an agent as co-author of a merge", f"git checkout -qb side HEAD^; {GIT} commit --allow-empty -qm s; git checkout -q main; {GIT} merge -q --no-ff side -m \"$(printf 'Merge\\n\\nCo-Authored-By: Claude Opus 5.6 <noreply@anthropic.com>')\"", people_only()),
]

FINE = [
    planted("numbers in a text", "seq -f 'measure %g took 0.61 s, about the same as the one before it' 300 > src/log.txt", ", 0 failed"),
    planted("a test of three files in four languages", "echo 'The proof covers the eight cases in four languages.' > README.md", ", 0 failed"),
    planted("a tool of another language that runs a file", "printf 'all:\\n\\tnode scripts/a.mjs - x\\n' > scripts/new.mk", ", 0 failed"),
    planted("a measured score with its name", "echo 'The C runtime is 5.5% proven. Their robustness improved by 34%.' > README.md", ", 0 failed"),
    planted("a long file that moved", f"git mv src/old.rs src/moved.rs; {GIT} commit -qm m", ", 0 failed"),
    planted("a remark that changed", f"sed -i 's/ (Tested (twice).)/ (Proved.)/' {OWED}", ", 0 failed"),
    planted("a person as co-author", f"{GIT} commit --allow-empty -qm \"$(printf 'Work\\n\\nCo-authored-by: Christian <16697547+MelbourneDeveloper@users.noreply.github.com>')\"", ", 0 failed"),
    planted("a debt paid off", "seq 510 > src/old.rs", ", 0 failed"),
    planted("a new program that must be rejected", f"echo c > {REJECTED}/c.ospo; git add -A", ", 0 failed"),
    planted("an Osprey script", "printf '#!/usr/bin/env osprey\\n# osprey: flavor=python\\nprint(1)\\n' > scripts/ci/more.py", ", 0 failed"),
    planted("a recalibrated duplication ceiling on a newer scanner", "sed -i s/3.48/4.50/ .deslop.toml; sed -i s/0.41.0/0.54.0/ scripts/ci/install-deslop.sh", ", 0 failed"),
]


def status_of(ended: Result[int, str]):
    """The exit status, or -1 for none. Osprey 0.51.2 answers a bare int, which this parameter takes too."""
    return unwrap_or(ended, -1)


def run(command):
    match spawnProcess(command, ignore):
        case Success(value=handle):
            code = status_of(awaitProcess(handle))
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
        bad = listConcat(listConcat(all_tried(FILES, "files"), all_tried(listConcat(WORDS, SHAPES), "words")), all_tried(FINE, "fine"))
        return join(bad, "") + f"repository rules: {len(FILES) + len(WORDS) + len(SHAPES)} violations planted, {len(FINE)} changes allowed, {len(bad)} failed"


def checked():
    """An arithmetic fault ends the test, and its Error answers the whole run ([ERR-RESULT])."""
    match attempt(tests):
        case Success(value=report):
            return report
        case Error(message=_):
            return "an arithmetic fault stopped the test, 1 failed"


print(checked())
