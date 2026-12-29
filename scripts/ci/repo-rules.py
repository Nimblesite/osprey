# osprey: flavor=python
"""[CI-REPO-RULES] The rules of AGENTS.md that a look at the tracked files, the workflows and the commits can hold,
each on every pull request. `make _ci-contracts` runs it with the pinned release of Osprey, so a broken compiler
can't switch it off, and repo-rules-test.py plants a violation of each rule first.

What the repository already breaks is counted in rule-debt.txt, `rule | where | number`:
  a debt    the number only falls, and a place that isn't listed owes nothing
  a floor   (`floor-…`) the number only rises
The count of each must be the measured one, so what was paid off can't come back. `--record` writes it, and the check
against the base refuses a worse number, whoever recorded it. The base is main's list. Until main has one it is the
list as its first commit wrote it.

Run: osprey scripts/ci/repo-rules.py --run [-- --record]. It needs origin/main and the commits since.
Its last line ends in `, 0 failed`, or CI fails.
"""

WORK = "target/repo-rules"
DEBT = "scripts/ci/rule-debt.txt"
NEWLINE = "\n"
OWED = "scripts/proof/proof-guard/owed.txt"
REJECTED = "src/osprey/examples/failscompilation"
MAX_FILE_LINES = 500
MAX_JOB_MINUTES = 15
# GitHub's own limit for a job that states none.
NO_LIMIT = 360
MAX_WEB_LINE = 2000
# The rules measured here. The others in rule-debt.txt belong to osprey-rules, which reads syntax trees.
OWN = ["duplication-ceiling", "file-lines", "script-language", "job-minutes", "floor-rejected-programs"]
SCOPES = ["compiler", "runtime", " ir ", "packages", "editor"]
SCORE_WORDS = ["score", "proven", "proved", "verified", "verification", "constructed", "correct by construction"]
JOINED = ["together", "combined", "overall", "altogether", "average", "in total", "as a whole", "summed"]
CODE = "'*.rs' '*.c' '*.h' '*.m' '*.metal' '*.osp' '*.ospml' '*.ospo' '*.py' '*.ts' '*.tsx' '*.js' '*.mjs' '*.cjs' '*.sh' '*.lean' '*.swift' '*.kt' '*.css' '*.mk' '*.clj'"
SCRIPTS = "'*.py' 'scripts/*.sh' 'scripts/*.mjs' 'scripts/*.js' 'scripts/*.cjs' 'scripts/*.ts' 'scripts/*.rb' 'scripts/*.pl' 'scripts/*.awk'"
BUILT = "\\.(wasm|a|o|obj|so|dylib|dll|exe|lib|rlib|olean|class|jar|vsix|crate|whl|tgz|tar|gz|xz|zip|bz2|7z|zst|bc|pyc|node|map)$|\\.min\\.(js|css|mjs)$|(^|/)(build|dist|node_modules|__pycache__)/"
MEDIA = "\\.(png|jpe?g|gif|webp|mov|mp4|webm|m4v|ico|icns|woff2?|ttf|otf|pdf|wav|mp3|ogg|safetensors)$"
# tree-sitter writes these from the grammar beside them, and .deslop.toml leaves them out as well.
GENERATED = " src/toolchain/tree-sitter-osprey[^/]*/src/(parser\\.c|tree_sitter/)"
SPEC_ID = "\\[[A-Z][A-Z0-9]+(-[A-Z0-9]+)*-[0-9]+(-[A-Z0-9]+)*\\]"


class Entry:
    rule: str
    where: str
    number: int


class Reading:
    job: str
    timed: bool
    found: list[Entry]


def ignore(_handle, _kind, _text):
    pass


def text(path):
    return unwrap_or(readFile(path), "")


def run(command):
    match spawnProcess(command, ignore):
        case Success(value=handle):
            code = awaitProcess(handle)
            cleanupProcess(handle)
            return code
        case Error:
            return -1


def output(name, command):
    """The lines `command` prints, or one that no rule accepts when it fails."""
    kept = f"{WORK}/{name}"
    match writeFile(f"{kept}.sh", f"set -euo pipefail\n{command}\n"):
        case Success():
            code = run(f"bash {kept}.sh > {kept} 2> {kept}.err")
            return filled(lines(text(kept))) if code == 0 else [f"{name} could not be read: {trim(text(f'{kept}.err'))}"]
        case Error:
            return [f"{name} could not be written"]


def filled(rows):
    return filterList(rows, lambda row: trim(row) != "")


def part(row, mark, at):
    return trim(unwrap_or(listGet(unwrap_or(split(row, mark), []), at), ""))


def number(word):
    return unwrap_or(parseInt(trim(word)), -1)


def any_of(words, sentence):
    return foldList(words, False, lambda found, word: found or contains(sentence, word))


def count_of(words, sentence):
    return foldList(words, 0, lambda total, word: total + (1 if contains(sentence, word) else 0))


def said(rows, message):
    return mapList(rows, lambda row: f"{row}: {message}")


def build_output():
    """[REPO-NO-ARTIFACTS] By name, by content (a binary that is no media) and by shape (minified, base64)."""
    named = output("built", f"git ls-files | {{ grep -E '{BUILT}' || true; }}")
    binary = output("binary", f"git grep -I --name-only -e '' | sort > {WORK}/texts; git ls-files | while IFS= read -r f; do [ ! -s \"$f\" ] || [ -L \"$f\" ] || echo \"$f\"; done | sort | comm -23 - {WORK}/texts | {{ grep -vE '{MEDIA}' || true; }}")
    small = output("minified", f"git ls-files -z '*.js' '*.mjs' '*.cjs' '*.css' | xargs -0 awk 'length > {MAX_WEB_LINE} && !seen[FILENAME]++ {{ print FILENAME }}'")
    inline = output("base64", "{ git grep -nIE 'base64,[A-Za-z0-9+/]{2000}|[A-Za-z0-9+/=]{4000}' || true; } | awk -F: '{ text = $0; first = substr($3, 2, 1); gsub(first, \"\", $3); if (length($3) > 1000) print $1 \":\" $2 }'")
    return said(listConcat(listConcat(named, binary), listConcat(small, inline)), "build output in git. Generate it while building and gitignore it [REPO-NO-ARTIFACTS]")


def numbered_ids():
    """A bracketed ID in a document, or in a comment, whose name is a number. The text of a link is no ID."""
    documents = output("ids", f"git grep -nIoE '{SPEC_ID}([^(:[]|$)' -- '*.md' '*.mdx' '*.njk' || [ $? -eq 1 ]")
    comments = output("comment-ids", f"git grep -nIE '(//|#|\\*|--|;;|\"\"\").*{SPEC_ID}([^(:[]|$)' -- {CODE} '*.yml' 'Makefile' '*.toml' '*.ll' || [ $? -eq 1 ]")
    return said(mapList(listConcat(documents, comments), lambda row: take(row, 160)), "a spec ID says what it is about, never a number")


def is_combined(sentence, line):
    """One percentage for more than one score, or for a score that it doesn't name."""
    figures = len(unwrap_or(split(sentence, "%"), [])) - 1
    if figures < 1:
        return False
    elif any_of(JOINED, sentence):
        return any_of(SCORE_WORDS, line) and any_of(SCOPES, line)
    else:
        return any_of(SCORE_WORDS, sentence) and count_of(SCOPES, sentence) > figures


def prose(row):
    """What the line says, without the `path:number:` that git puts before it."""
    return join(drop_first(unwrap_or(split(toLowerCase(row), ":"), []), 2), ":")


def drop_first(items, n):
    return toList(map(range(n, len(items)), lambda i: unwrap_or(listGet(items, i), "")))


def combined_in(row):
    said_there = prose(row)
    spelled = unwrap_or(replace(unwrap_or(replace(said_there, " per cent", "%"), said_there), " percent", "%"), said_there)
    sentences = unwrap_or(split(spelled, ". "), [])
    return len(filterList(sentences, lambda sentence: is_combined(f" {sentence} ", spelled))) > 0


def combined_scores():
    """[PROOF-COVERAGE-SCORES] The scores are never added or averaged, so no sentence gives one figure for two."""
    rows = output("figures", "git grep -nIiE '[0-9] ?(%|per ?cent)' -- '*.md' '*.mdx' '*.njk' '*.html' ':!docs/plans' || [ $? -eq 1 ]")
    return said(mapList(filterList(rows, combined_in), lambda row: take(row, 200)), "one figure for two scores: give each its own and name it [PROOF-COVERAGE-SCORES]")


def co_authors():
    """No agent is a commit's co-author. Commits from before this file came in are pushed and stay."""
    since = "start=$(git log --format=%H --diff-filter=A -- scripts/ci/repo-rules.py | tail -1)"
    log = "git log ${start:+^$start} HEAD ^origin/main --no-merges --format='%h %(trailers:key=Co-authored-by,valueonly,separator=%x3B)%x20%(trailers:key=Signed-off-by,valueonly,separator=%x3B)'"
    rows = output("trailers", f"{since}\n{log} | {{ grep -iE '^[0-9a-f]+ .*(claude (opus|sonnet|haiku|fable|code)|anthropic|codex|openai|gpt|gemini|copilot|cursor|devin|glm|kimi|deepseek|\\[bot\\]| agent|osprey[a-z]+[0-9])' || true; }}")
    return said(rows, "an agent is no co-author of a commit: take the trailer out")


def owed_lines(name, command):
    """`name | file | promise` of each line, without the remark in brackets at its end."""
    return output(name, f"{command} | awk -F' *[|] *' '/^#/ || NF < 3 {{ next }} {{ sub(/ \\([^()]*(\\([^()]*\\)[^()]*)*\\)$/, \"\", $3); print $1 \" | \" $3 }}'")


def owed_goes():
    """[PROOF-GUARD-MISSING] What the base owes is still owed, in the same words."""
    now = owed_lines("owed-now", f"cat {OWED}")
    before = owed_lines("owed-before", f"{{ git show origin/main:{OWED}; {first_copy(OWED)}; }}")
    return said(filterList(before, lambda row: not listContains(now, row)), f"left {OWED} or asks for something else now. A line never leaves and never asks for less")


def first_copy(path):
    """Prints `path` as the commit that added it on this branch wrote it, and nothing when main has it."""
    return f"git cat-file -e origin/main:{path} 2> /dev/null || git show $(git log --format=%H --diff-filter=A origin/main..HEAD -- {path} | tail -1):{path}"


def entry(row):
    return Entry(rule=part(row, "|", 0), where=part(row, "|", 1), number=number(part(row, "|", 2)))


def entries(rows):
    return mapList(filterList(rows, lambda row: not startsWith(row, "#")), entry)


def shown(e):
    return f"{e.rule} | {e.where} | {e.number}"


def is_floor(e):
    return startsWith(e.rule, "floor-")


def file_lines():
    rows = output("long", f"git ls-files -z {CODE} | xargs -0 awk 'FNR == 1 {{ if (n > {MAX_FILE_LINES}) print \"file-lines | \" f \" | \" n; f = FILENAME }} {{ n = FNR }} END {{ if (n > {MAX_FILE_LINES}) print \"file-lines | \" f \" | \" n }}' | {{ grep -vE '{GENERATED}' || true; }}")
    return entries(rows)


def script_language():
    """Each script in another language than Osprey is a debt of 1, so a new one has no line."""
    osprey = "awk 'FNR <= 5 && /^# ?osprey: flavor=python/ { print FILENAME }'"
    rows = output("scripts", f"git ls-files {SCRIPTS} | sort > {WORK}/all-scripts; git ls-files -z '*.py' | xargs -0 {osprey} | sort | comm -23 {WORK}/all-scripts - | awk '{{ print \"script-language | \" $0 \" | 1\" }}'")
    return entries(rows)


def rejected_programs():
    rows = output("rejected", f"git ls-files '{REJECTED}/*.osp*' | grep -cv expectedoutput")
    return mapList(rows, lambda row: Entry(rule="floor-rejected-programs", where=REJECTED, number=number(row)))


def duplication_ceiling():
    """The ceiling of the duplication gate in hundredths of a percent. It only goes down [DESLOP-HEADROOM]."""
    rows = output("ceiling", "awk -F= '/^max_duplication_percent *=/ { printf \"%d\\n\", $2 * 100 + 0.5 }' .deslop.toml")
    return mapList(rows, lambda row: Entry(rule="duplication-ceiling", where=".deslop.toml", number=number(row)))


def job_name(row):
    return take(trim(row), len(trim(row)) - 1)


def limit(row):
    """The minutes of `timeout-minutes: 15 # why`. What is no plain number counts as no limit."""
    minutes = number(part(part(row, ":", 1), "#", 0))
    return minutes if minutes >= 0 else NO_LIMIT


def closed(reading, workflow):
    """A job that ended without a limit has GitHub's."""
    if reading.job == "" or reading.timed:
        return reading.found
    else:
        return listAppend(reading.found, Entry(rule="job-minutes", where=f"{workflow}#{reading.job}", number=NO_LIMIT))


def timed(reading, workflow, row):
    found = Entry(rule="job-minutes", where=f"{workflow}#{reading.job}", number=limit(row))
    return Reading(job=reading.job, timed=True, found=listAppend(reading.found, found))


def read_row(reading, workflow, row):
    """One line of the jobs: their names stand two spaces in, their keys four."""
    if startsWith(row, "  ") and not startsWith(row, "   ") and endsWith(trim(row), ":") and not startsWith(trim(row), "#"):
        return Reading(job=job_name(row), timed=False, found=closed(reading, workflow))
    elif startsWith(row, "    uses:") or startsWith(row, "    timeout-minutes: ${{ matrix.minutes }}"):
        return Reading(job=reading.job, timed=True, found=reading.found)
    elif startsWith(row, "    timeout-minutes:") or startsWith(trim(row), "minutes:") or startsWith(trim(row), "- minutes:"):
        return timed(reading, workflow, row)
    else:
        return reading


def workflow_minutes(path):
    rows = output("jobs", f"awk 'inside {{ print }} /^[^ #]/ {{ inside = /^jobs:/ }}' '{path}'")
    last = foldList(rows, Reading(job="", timed=False, found=[]), lambda reading, row: read_row(reading, path, row))
    return closed(last, path)


def longest(found):
    """One entry for each job: its longest limit, when that is over the rule's."""
    return filterList(found, lambda e: e.number > MAX_JOB_MINUTES and not exists(found, lambda o: o.where == e.where and o.number > e.number))


def exists(found, holds):
    return foldList(found, False, lambda yes, e: yes or holds(e))


def unique(rows):
    return foldList(rows, [], lambda kept, row: kept if listContains(kept, row) else listAppend(kept, row))


def job_minutes():
    workflows = output("workflows", "git ls-files '.github/workflows/*.yml' '.github/workflows/*.yaml'")
    return entries(unique(mapList(longest(foldList(workflows, [], lambda all, path: listConcat(all, workflow_minutes(path)))), shown)))


def measured():
    return listConcat(listConcat(file_lines(), script_language()), listConcat(job_minutes(), listConcat(rejected_programs(), duplication_ceiling())))


def recorded(rows):
    return filterList(rows, lambda row: listContains(OWN, part(row, "|", 0)))


def worse(now, before):
    """The base's number for the same thing is better, or a debt is new."""
    same = filterList(before, lambda e: e.rule == now.rule and e.where == now.where)
    if is_floor(now):
        return exists(same, lambda e: e.number > now.number)
    else:
        return not exists(same, lambda e: e.number >= now.number)


def against_base(rows):
    """The whole list, the entries of osprey-rules too, is no worse than the base's."""
    before = entries(output("base", f"git show origin/main:{DEBT} 2> /dev/null || {first_copy(DEBT)}"))
    now = entries(rows)
    lost = filterList(before, lambda e: is_floor(e) and not exists(now, lambda o: o.rule == e.rule and o.where == e.where))
    return listConcat(
        said(mapList(filterList(now, lambda e: worse(e, before)), shown), "worse than the base. Nobody records a debt that grew: pay it off"),
        said(mapList(lost, shown), "a floor of the base is gone"))


def ledger():
    """The list says what is measured, line for line."""
    rows = filterList(filled(lines(text(DEBT))), lambda row: not startsWith(row, "#"))
    now = mapList(measured(), shown)
    own = recorded(rows)
    grown = said(filterList(now, lambda row: not listContains(own, row)), f"measured, and {DEBT} doesn't have it. Longer, new or worse → fix it. Better → make _rules-record")
    stale = said(filterList(own, lambda row: not listContains(now, row)), "recorded, and not measured any more: make _rules-record")
    return listConcat(listConcat(grown, stale), against_base(rows))


def record():
    rows = lines(text(DEBT))
    kept = filterList(filled(rows), lambda row: not listContains(OWN, part(row, "|", 0)))
    body = output("sorted", f"cat <<'END' | LC_ALL=C sort\n{join(listConcat(mapList(measured(), shown), filterList(kept, lambda row: not startsWith(row, '#'))), NEWLINE)}\nEND")
    match writeFile(DEBT, join(listConcat(filterList(kept, lambda row: startsWith(row, "#")), body), NEWLINE) + NEWLINE):
        case Success():
            return f"{DEBT}: {len(body)} lines, 0 failed"
        case Error:
            return f"{DEBT} could not be written, 1 failed"


def check():
    found = foldList([build_output(), numbered_ids(), combined_scores(), co_authors(), owed_goes(), ledger()], [], listConcat)
    return join(mapList(found, lambda row: f"FAIL {row}\n"), "") + f"repository rules: {len(found)} broken, {len(found)} failed"


def answer():
    if run(f"mkdir -p {WORK} && git rev-parse --verify --quiet origin/main > /dev/null") != 0:
        return "origin/main is unknown: git fetch origin main, 1 failed"
    elif listContains(args(), "--record"):
        return record()
    else:
        return check()


def checked():
    """An arithmetic fault ends the check, and its Error answers the whole run ([ERR-RESULT])."""
    match attempt(answer):
        case Success(value=report):
            return report
        case Error(message=_):
            return "an arithmetic fault stopped the check, 1 failed"


print(checked())
