# osprey: flavor=python
"""[CI-REPO-RULES] The rules of AGENTS.md that a look at the tracked files, the workflows and the commits can hold,
each on every pull request. `make _repo-rules` runs it with the pinned release of Osprey, so a broken compiler can't
switch it off, after repo-rules-test.py has planted a violation of each rule.

The repository already breaks some of them: files over 500 lines, scripts in other languages, jobs over 15 minutes.
Each such debt is measured twice, here and in the tree that `make _rules-base` lays in target/rules-base: where the
branch left main. A debt that is new or grew fails, wherever it stands. So there is no list of exceptions, and nothing
to record.

Run: make _repo-rules. It needs origin/main and the whole history. Its last line ends in `, 0 failed`, or CI fails.
"""

WORK = "target/repo-rules"
BASE = "target/rules-base"
NEWLINE = "\n"
OWED = "scripts/proof/proof-guard/owed.txt"
REJECTED = "src/osprey/examples/failscompilation"
MAX_FILE_LINES = 500
MAX_JOB_MINUTES = 15
# GitHub's own limit for a job that states none.
NO_LIMIT = 360
MAX_WEB_LINE = 2000
SCOPES = ["compiler", "runtime", " ir ", "language feature", "packages", "editor"]
JOINED = ["together", "combined", "overall", "altogether", "average", "in total", "as a whole", "summed", "joint", " sum ", "both"]
# A sentence that gives a share of proven code: `61% formally verified`, `score 87%`, `proven: 3%`.
PROVEN = "\\b(verified|verification|proven|proved|proofs?|theorems?|constructed|correct by construction|certified|scores?)\\b"
# A share, in figures or in words: `61%`, `sixty-one percent`, `61 of 100`, `half of the compiler`.
WORDED = "(ten|eleven|twelve|teen|ty|one|two|three|four|five|six|seven|eight|nine|hundred)"
COUNT = "(one|two|three|four|five|six|seven|eight|nine|ten|[0-9]+)"
PARTS = "(half|halves|thirds?|quarters?|fourths?|(fif|six|seven|eigh|nin|ten|hundred|thousand)ths?)"
# A share without a percent sign: `the proven share is 0.61`, `three in five`.
PLAIN = f"\\b(share|fraction|proportion|ratio|scores?|rate)\\b.{{0,60}}[^0-9.a-z-]0?[.][0-9]+([^0-9.]|[.] |[.]?$)|\\b{COUNT} (in|out of) (every )?{COUNT}\\b"
SHARE = f"([0-9]|\\b[a-z-]*{WORDED}) ?%([^a-z0-9$]|$)|[0-9] ?(of|out of|in|/) ?(every )?(100|a hundred|ten|10)([^0-9.]|[.] |$)|\\b{PARTS} of (osprey|the|its|all|every)\\b|{PLAIN}"
# The people who may stand beside an author. Everybody else is refused, whatever the name.
HUMANS = "<([0-9]+[+])?melbournedeveloper@users[.]noreply[.]github[.]com>"
# Three commits of pull request 970 that were pushed with an agent's trailer. Taking it out would rewrite every commit after them, and
# with those the commits that carry signatures. The squash merge leaves the trailers behind. ❌ Add one: nothing pushed later may stay.
PUSHED = "e61105d4e8c97180da704804032919362a405852|c6443fa9c559fedb202523f8f84f184dd9d9ea88|199c8a48204811b9a5db50bf4cc71c0a3c4f5d75"
# How much base64, hexadecimal and bare numbers a file holds, when that is 20 lines more than its other lines in one place, or
# most of the file: a program that was made text, however its lines are cut and whatever stands between them.
WRAPPED = """
function out() { if (top >= 20 || (blob >= 1500 && blob > 0.7 * all)) print "wrapped-data | " name " | " blob }
FNR == 1 { out(); blob = all = score = top = 0; name = FILENAME }
{ n = split($0, w, /[^A-Za-z0-9+\\/=]+/); mine = line = 0
  for (i = 1; i <= n; i++) { line += length(w[i])
    if (w[i] ~ /^(0?[xX])?[0-9a-fA-F]+$/ && w[i] ~ /[0-9]/) mine += length(w[i])
    else if (length(w[i]) >= 12 && w[i] !~ /\\/.*[a-z][a-z][a-z][a-z].*\\//) { left = w[i]; if (gsub(/[0-9]/, "", left) > 1) mine += length(w[i]) } }
  blob += mine; all += line
  if (mine >= 12 && mine > 0.8 * line) score++; else if (score > 0) score--
  if (score > top) top = score }
END { out() }"""
# What a test records is numbers as often as words.
RECORDED = "[.](expectedoutput|expected)$|/(expected|program)$"
# The endings of prose, data, recorded answers and what a tool writes.
DATA = "md|mdx|mdc|txt|json|jsonl|ndjson|lock|patch|csv|vtt|svg|expectedoutput|expected|expectederror|rejected|tex|bib|yml|yaml"
# A script in another language inside a build file, a workflow or a script: `python3 -c`, `node -e`, `python3 - <<`,
# `shell: python`, and a script that calls itself data: `python3 steps.txt`, `python3 < steps`. A command counts as one
# however its lines are split, quoted, or named by a variable of the same file (`P=python3`).
HOSTS = "[.](sh|bash|zsh|mk|yml|yaml|py|mjs|cjs|js|mts|cts)$|(^|/)(Makefile|Dockerfile|package.json)[^/]*$"
INLINE = """
BEGIN { tool = "((python|ruby|perl|php|lua)[0-9.]*|node|deno|bun|[$][({]?(PYTHON|NODE|RUBY|PERL)[A-Z0-9_]*[)}]?)"
  call = "(^|[^A-Za-z0-9_.-])" tool "([ \\t]+-[A-Za-z0-9_=-]+)*[ \\t]+(-[A-Za-z]*[ceEp]|--eval|--print|-)([^A-Za-z0-9_=-]|$)"
  fed = "[|][ \\t]*" tool "[ \\t]*$|[|][ \\t]+" tool "[ \\t]*[|;&)]|(^|[^A-Za-z0-9_.-])" tool "[ \\t]*<<"
  posing = "(^|[^A-Za-z0-9_.-])(" tool "|bash|zsh|sh|dash)([ \\t]+-[A-Za-z0-9_=-]+)*[ \\t]+[^ \\t|;&<>()]+[.](" DATA ")([^A-Za-z0-9_.-]|$)"
  hosted = "(^|[^A-Za-z0-9_.-])shell[^A-Za-z0-9 ]?[ \\t]*:[^,}]*" tool "([^A-Za-z0-9_-]|$)"
  given = "(^|[^A-Za-z0-9_.-])" tool "([ \\t]+-[A-Za-z0-9_=-]+)*[ \\t]*<[ \\t]*[^<(& \\t]"
  named = "(^|[^A-Za-z0-9_])[A-Za-z_][A-Za-z0-9_]*=[^ \\t;&|=]*" tool "([ \\t;&|)]|$)" }
function plain(text) { gsub("[" QUOTE "\\"]", "", text)
  if (match(text, named)) { alias = substr(text, RSTART, RLENGTH); sub(/=.*/, "", alias); gsub(/[^A-Za-z0-9_]/, "", alias); known[alias] = 1 }
  for (alias in known) gsub("[$][({]?" alias "[)}]?([^A-Za-z0-9_]|$)", "python ", text)
  return text }
function out() { if (n > 0) print "inline-script | " name " | " n }
FNR == 1 { out(); n = 0; name = FILENAME; until = ""; open = 0; held = ""; split("", known) }
until != "" { n++; line = $0; gsub(/[ \\t]/, "", line); if (line == until) until = ""; next }
open { n++; if (gsub(QUOTE, "") % 2 == 1) open = 0; next }
/^[ \\t]*(#|[/][/]|[*])/ { next }
{ $0 = held $0; held = "" }
/[\\\\]$/ { held = substr($0, 1, length($0) - 1) " "; next }
{ seen = plain($0) }
seen ~ call || seen ~ fed || seen ~ posing || seen ~ hosted || seen ~ given { n++; line = $0
  if (match(line, /<<-?[ \\t]*[^A-Za-z<]*[A-Za-z_]+/)) { until = substr(line, RSTART, RLENGTH); gsub(/[^A-Za-z_]/, "", until) }
  else if (gsub(QUOTE, "", line) % 2 == 1) open = 1 }
END { out() }"""
# What is no code. Every other text file counts as code.
NOT_CODE = f"[.]({DATA})$|^src/osprey/packages/deezl/(languages|src|tests)/.*[.](main|setup|part)$|(^|/)(expected|expectedoutput|program|input|LICENSE[^/]*)$"
# A script by its ending, anywhere. A .js, .jsx, .ts or .tsx file is one unless it belongs to the editor extensions, the website or a grammar.
SCRIPTS = "[.](mts|cts|kts|py|sh|bash|zsh|fish|ps1|cmd|bat|rb|pl|awk|sed|jq|mjs|cjs|lua|tcl|php)$"
PRODUCT_JS = "^src/toolchain/(vscode-extension/(client|test)|overwatch-vscode/(src|test)|website/(src|tests|lib))/|^src/toolchain/tree-sitter-osprey[^/]*/grammar|^src/osprey/"
# The programs that a benchmark measures are no scripts.
MEASURED = "^src/toolchain/benchmarks/cases/"
BUILT = "\\.(wasm|a|o|obj|so|dylib|dll|exe|lib|rlib|olean|class|jar|vsix|crate|whl|tgz|tar|gz|xz|zip|bz2|7z|zst|bc|pyc|node|map)$|\\.min\\.(js|css|mjs)$|(^|/)(build|dist|node_modules|__pycache__)/"
MEDIA = "\\.(png|jpe?g|gif|webp|mov|mp4|webm|m4v|ico|icns|woff2?|ttf|otf|pdf|wav|mp3|ogg|safetensors)$"
MEDIA_TYPES = "^(image|video|audio|font)/|^application/(pdf|vnd.ms-opentype|vnd.microsoft.icon|font-)"
# tree-sitter writes these from the grammar beside them, and .deslop.toml leaves them out as well.
GENERATED = "^src/toolchain/tree-sitter-osprey[^/]*/src/(parser\\.c|tree_sitter/)"
SPEC_ID = "\\[[A-Z][A-Z0-9]+(-[A-Z0-9]+)*-[0-9]+(-[A-Z0-9]+)*\\]"


class Entry:
    rule: str
    where: str
    number: int


def ignore(_handle, _kind, _text):
    pass


def text(path):
    return unwrap_or(readFile(path), "")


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
    """[REPO-NO-ARTIFACTS] By name, by content (a binary that is no media) by shape (minified, base64) and by .gitignore."""
    named = output("built", f"git ls-files | {{ grep -E '{BUILT}' || true; }}")
    binary = output("binary", f"{{ xargs -d '\\n' env LC_ALL=C grep -laP '\\x00' < {WORK}/regular || [ $? -eq 123 ]; }} | {{ grep -vE '{MEDIA}' || true; }}")
    ignored = output("ignored", "git ls-files -ci --exclude-standard")
    posing = output("posing", f"git ls-files | {{ grep -E '{MEDIA}' || true; }} | while IFS= read -r f; do [ ! -f \"$f\" ] || head -c 40 \"$f\" | grep -aq '^version https://git-lfs' || {{ [ \"${{f##*.}}\" = safetensors ] && [ \"$(head -c 9 \"$f\" | tail -c 1)\" = '{{' ]; }} || file -b --mime-type \"$f\" | grep -qE '{MEDIA_TYPES}' || echo \"$f\"; done")
    small = output("minified", f"git ls-files -z '*.js' '*.mjs' '*.cjs' '*.css' | xargs -0 awk 'length > {MAX_WEB_LINE} && !seen[FILENAME]++ {{ print FILENAME }}'")
    inline = output("base64", "{ LC_ALL=C git grep -nIP 'base64,[A-Za-z0-9+/]{2000}|[A-Za-z0-9+/=]{4000}' || [ $? -eq 1 ]; } | awk -F: '{ text = $0; first = substr($3, 2, 1); gsub(first, \"\", $3); if (length($3) > 1000) print $1 \":\" $2 }'")
    return said(listConcat(listConcat(listConcat(named, binary), listConcat(posing, ignored)), listConcat(small, inline)), "build output in git. Generate it while building and gitignore it [REPO-NO-ARTIFACTS]")


def numbered_ids():
    """A bracketed ID in a document, or in a comment, whose name is a number. The text of a link is no ID."""
    documents = output("ids", f"git grep -nIoE '{SPEC_ID}([^(:[]|$)' -- '*.md' '*.mdx' '*.njk' || [ $? -eq 1 ]")
    comments = output("comment-ids", f"git grep -nIE '(//|#|\\*|--|;;|\"\"\").*{SPEC_ID}([^(:[]|$)' -- ':!*.md' ':!*.mdx' ':!*.njk' ':!*.json' || [ $? -eq 1 ]")
    return said(mapList(listConcat(documents, comments), lambda row: take(row, 160)), "a spec ID says what it is about, never a number")


def figures_of(sentence):
    """The percentages of a sentence, as they are written."""
    rows = unwrap_or(split(sentence, "%"), [])
    return mapList(toList(map(range(0, len(rows) - 1), lambda i: last_word(unwrap_or(listGet(rows, i), "")))), trim)


def last_word(words):
    return unwrap_or(listGet(listReverse(unwrap_or(split(trim(words), " "), [])), 0), "")


def is_combined(sentence, recorded):
    """A figure that joins scores, that names none, or that the last measurement didn't give."""
    figures = figures_of(sentence)
    scopes = count_of(SCOPES, sentence)
    typed = filterList(figures, lambda figure: not listContains(recorded, figure))
    return scopes == 0 or scopes > len(figures) or any_of(JOINED, sentence) or len(typed) > 0


def without_place(row):
    """What the line says, without the `path:number:` that stands before it."""
    return join(drop_first(unwrap_or(split(row, ":"), []), 2), ":")


def drop_first(items, n):
    return toList(map(range(n, len(items)), lambda i: unwrap_or(listGet(items, i), "")))


def scores():
    """[PROOF-GUARD-SCORES] A published share of proven code names its one score and is the measured figure of it."""
    recorded = output("recorded", "jq -r '.projects.scores[][][].percent' coverage-thresholds.json")
    sentences = "awk -F: '{ place = $1 \":\" $2 \":\"; line = tolower(substr($0, length(place) + 1)); gsub(/https?:[^ )>]*/, \"\", line); gsub(/ ?per ?cent/, \"%\", line); gsub(/[*_`]/, \"\", line); n = split(line, part, /[.;] /); for (i = 1; i <= n; i++) print place \" \" part[i] \" \" }'"
    rows = output("figures", f"git grep -nI -e '' -- '*.md' '*.mdx' '*.njk' '*.html' ':!docs/plans' | {sentences} | {{ grep -E '{SHARE}' || true; }} | {{ grep -E '{PROVEN}' || true; }}")
    bad = filterList(rows, lambda row: is_combined(without_place(row), recorded))
    return said(mapList(bad, lambda row: take(row, 220)), "a share of proven code names one score and gives its measured figure. No sum, no average, no figure typed by hand [PROOF-GUARD-SCORES]")


def co_authors():
    """Only a named person is a commit's co-author. Commits from before this file came in are pushed and stay, as do the three of `PUSHED`."""
    since = "start=$(git log --format=%H --diff-filter=A -- scripts/ci/repo-rules.py | tail -1)"
    log = "git log ${start:+^$start} HEAD ^origin/main --format='commit %H%n%B'"
    trailers = "awk '/^commit [0-9a-f]+$/ { at = $2; next } { line = tolower($0) } line ~ /^[ >]*(co[- ]?authored[- ]by|co[- ]?author|signed[- ]off[- ]by|assisted[- ]by|generated[- ]by) *:/ { print at \" \" line }'"
    rows = output("trailers", f"{since}\n{log} | {trailers} | {{ grep -vE '{HUMANS}|^({PUSHED}) ' || true; }}")
    return said(rows, "only a named person is a co-author of a commit, never an agent: take the trailer out")


def owed_lines(name, command):
    """`name | file | promise` of each line, without the remark in brackets at its end."""
    return output(name, f"{{ {command}; }} | awk -F' *[|] *' '/^#/ || NF < 3 {{ next }} {{ sub(/ \\([^()]*(\\([^()]*\\)[^()]*)*\\)$/, \"\", $3); print $1 \" | \" $3 }}'")


def owed_goes():
    """[PROOF-GUARD-MISSING] What the base owes is still owed, in the same words."""
    now = owed_lines("owed-now", f"cat {OWED}")
    before = owed_lines("owed-before", f"cat {base()}/{OWED} && git show origin/main:{OWED}")
    return said(filterList(before, lambda row: not listContains(now, row)), f"left {OWED} or asks for something else now. A line never leaves and never asks for less")


def base():
    """The folder of the tree that old debt is measured against. Its list of files stands beside it, as `.files`."""
    return f"{BASE}/{trim(text(f'{BASE}/commit'))}"


def entry(row):
    return Entry(rule=part(row, "|", 0), where=part(row, "|", 1), number=number(part(row, "|", 2)))


def entries(rows):
    return mapList(filterList(rows, lambda row: not startsWith(row, "#")), entry)


def shown(e):
    return f"{e.rule} | {e.where} | {e.number}"


def file_lines(tree, files):
    counted = f"grep -vE '{NOT_CODE}' {files} | grep -vE '{GENERATED}' | while IFS= read -r f; do [ ! -f \"$f\" ] || [ -L \"$f\" ] || echo \"$f\"; done > {files}.code"
    long = f"{{ n[FILENAME]++ }} END {{ for (f in n) if (n[f] > {MAX_FILE_LINES}) print \"file-lines | \" f \" | \" n[f] }}"
    texts = f"xargs -d '\\n' grep -Il '' < {files}.code"
    return entries(output("long", f"cd {tree}\n{counted}\n{texts} | xargs -d '\\n' awk '{long}' | sort"))


def script_language(tree, files):
    """Each script in another language than Osprey is a debt of 1. scripts/ci/check-programs.py compiles every marked file,
    so the marker counts where that check reads it: in the comments that open the file, and nowhere else."""
    marked = "awk 'FNR == 1 { open = 1 } open && /^[ \\t]*(#|$)/ { if ($0 ~ /^# ?osprey: flavor=python/) print FILENAME; next } { open = 0 }'"
    named = f"{{ grep -E '{SCRIPTS}' {files} || true; grep -E '[.](jsx?|tsx?)$' {files} | grep -vE '{PRODUCT_JS}' || true; }} | {{ grep -vE '{MEASURED}' || true; }}"
    by_line = f"while IFS= read -r f; do [ ! -f \"$f\" ] || [ -L \"$f\" ] || echo \"$f\"; done < {files} | xargs -d '\\n' env LC_ALL=C awk 'FNR == 1 && /^#! ?[/]/ && !/osprey/ {{ print FILENAME }}' | {{ grep -vE '{MEASURED}' || true; }}"
    osprey = f"{{ grep -E '[.]py$' {files} || true; }} | xargs -r -d '\\n' {marked} | sort"
    rows = output("scripts", f"cd {tree}\n{osprey} > {files}.osprey\n{{ {named}; {by_line}; }} | sort -u | comm -23 - {files}.osprey | sed 's/^/script-language | /; s/$/ | 1/'")
    return entries(rows)


def job_minutes(tree, files):
    """The longest limit of each job that is over the rule's, read as YAML. A job without a plain number has GitHub's limit."""
    # Two programs go by the name yq, and only one of them takes -o.
    json = "{ yq -o=json . \"$f\" 2> /dev/null || yq . \"$f\"; }"
    of_matrix = "([.strategy.matrix // {} | .. | objects | select(has(\"minutes\")) | .minutes | if type == \"array\" then .[] else . end] | if length == 0 then [\"none\"] else . end)"
    limits = f"if .[\"timeout-minutes\"] == \"${{{{ matrix.minutes }}}}\" then {of_matrix} + ([.strategy.matrix.include // [] | .[] | select(has(\"minutes\") | not) | \"none\"]) else [.[\"timeout-minutes\"]] end"
    minutes = f"if .uses then (if .uses | startswith(\"./\") then 0 else {NO_LIMIT} end) else ({limits} | map(if type == \"number\" then . else {NO_LIMIT} end) | max) end"
    each = f"to_entries[] | .key as $job | (.value | {minutes}) as $n | select($n > {MAX_JOB_MINUTES}) | \"job-minutes | \\($file)#\\($job) | \\($n)\""
    rows = output("jobs", f"cd {tree}\ngrep -E '^[.]github/workflows/.*[.]ya?ml$' {files} | while IFS= read -r f; do {json} | jq -r --arg file \"$f\" '.jobs | {each}'; done")
    return entries(rows)


def awk_debts(name, tree, files, program):
    """What the awk `program` prints of the regular files that `files` picks."""
    regular = "while IFS= read -r f; do [ ! -f \"$f\" ] || [ -L \"$f\" ] || echo \"$f\"; done"
    return entries(output(name, f"cd {tree}\n{{ {files} || true; }} | {regular} | xargs -r -d '\\n' grep -Il '' | LC_ALL=C xargs -r -d '\\n' awk -v QUOTE=\"'\" -v 'DATA={DATA}' '{program}'"))


def exists(found, holds):
    return foldList(found, False, lambda yes, e: yes or holds(e))


def debts(tree, files):
    """`files` lists what `tree` tracks. Its name counts from the root of the file system, and the commands run in `tree`."""
    wrapped = awk_debts("wrapped", tree, f"grep -vE '{RECORDED}' {files}", WRAPPED)
    inline = awk_debts("inline", tree, f"grep -E '{HOSTS}' {files} | grep -vE '{MEASURED}'", INLINE)
    return foldList([script_language(tree, files), job_minutes(tree, files), wrapped, inline], file_lines(tree, files), listConcat)


def old_name(moved, e):
    """What the base calls the file of this entry."""
    rows = filterList(moved, lambda row: part(row, "\t", 2) == part(e.where, "#", 0))
    path = part(unwrap_or(listGet(rows, 0), ""), "\t", 1)
    return e.where if path == "" else unwrap_or(replace(e.where, part(e.where, "#", 0), path), e.where)


def is_worse(before, moved, e):
    """An entry without a number is a command that failed, and nothing excuses that."""
    return e.number < 0 or not exists(before, lambda o: o.rule == e.rule and o.where == old_name(moved, e) and o.number >= e.number)


def grown():
    """[CI-RULE-DEBT] No debt is new, and none is worse than the base's."""
    root = trim(text(f"{WORK}/root"))
    moved = output("moved", f"git diff -M --diff-filter=R --name-status $(cat {BASE}/commit) HEAD")
    before = debts(base(), f"{root}/{base()}.files")
    now = debts(".", f"{root}/{WORK}/files")
    print(owes(now))
    return said(mapList(filterList(now, lambda e: is_worse(before, moved, e)), shown), "over the limit, and new or worse than on the base. Split it, port it to Osprey, make it faster or generate it while building [CI-RULE-DEBT]")


def owes(now):
    kinds = mapList(["file-lines", "script-language", "job-minutes", "inline-script", "wrapped-data"], lambda rule: f"{len(filterList(now, lambda e: e.rule == rule))} {rule}")
    return f"what the repository still owes: {join(kinds, ', ')}"


def counted(name, command):
    return number(unwrap_or(listGet(output(name, command), 0), ""))


def deslop_version(name, path):
    """The pinned Deslop release as major*10000 + minor*100 + patch, or 0 when absent."""
    awk = "awk -F'\"' '/^DESLOP_VERSION=/ { split($2, v, \"[.]\"); printf \"%d\\n\", v[1]*10000 + v[2]*100 + v[3] }'"
    return counted(name, f"[ -f {path} ] && {awk} {path} || echo 0")


def loosened():
    """The ceiling of the duplication gate, in hundredths of a percent, only goes down [DESLOP-HEADROOM]. A newer scanner counts
    differently, so with one it may rise. `make _deslop-base` then holds it under what that scanner measures on the base."""
    ceiling = "awk -F= '/^max_duplication_percent *=/ { printf \"%d\\n\", $2 * 100 + 0.5 }'"
    before = counted("ceiling-before", f"{ceiling} {base()}/.deslop.toml")
    now = counted("ceiling", f"{ceiling} .deslop.toml")
    old_ver = deslop_version("deslop-ver-before", f"{base()}/scripts/ci/install-deslop.sh")
    new_ver = deslop_version("deslop-ver-now", "scripts/ci/install-deslop.sh")
    fine = 0 < now and (now <= before or (0 < old_ver and old_ver < new_ver))
    return [] if fine else [f".deslop.toml: max_duplication_percent went from {before} to {now} hundredths. It only goes down, or changes with a newer scanner"]


def rejected_programs():
    """Programs that the compiler must reject. Each one of the base is still here, or another took its place."""
    count = f"awk 'index($0, \"{REJECTED}/\") == 1 && /[.]osp[a-z]*$/ {{ n++ }} END {{ print n + 0 }}'"
    before = counted("rejected-before", f"{count} {base()}.files")
    now = counted("rejected", f"{count} {WORK}/files")
    fine = now >= before and before > 0
    return [] if fine else [f"{REJECTED}: {before} programs that must be rejected, now {now}. Never delete one"]


def eagles():
    """[REPO-NO-EAGLE] Osprey's mark is its own logo. The eagle emoji stands nowhere but in the line of `AGENTS.md` that bans it: not in text, not in a test, not in a file's name."""
    return said(output("eagles", "bird=$(printf '\\360\\237\\246\\205'); { git grep -nIF -e \"$bird\" | grep -v '^AGENTS.md:[0-9]*:.* = BANNED' | cut -c1-160 || true; git -c core.quotePath=false ls-files | { grep -F -e \"$bird\" || true; }; }"), "the eagle emoji is banned. Use Osprey's logo, or another four-byte character in a test [REPO-NO-EAGLE]")


def check():
    found = foldList([build_output(), numbered_ids(), scores(), co_authors(), eagles(), owed_goes(), rejected_programs(), loosened(), grown()], [], listConcat)
    return join(mapList(found, lambda row: f"FAIL {row}\n"), "") + f"repository rules: {len(found)} broken, {len(found)} failed"


def answer():
    ready = f"mkdir -p {WORK} && git rev-parse --verify --quiet origin/main > /dev/null && git ls-files > {WORK}/files && while IFS= read -r f; do [ ! -f \"$f\" ] || [ -L \"$f\" ] || echo \"$f\"; done < {WORK}/files > {WORK}/regular && pwd > {WORK}/root"
    if run(f"{ready} && [ -s \"{base()}.files\" ]") != 0:
        return "origin/main or target/rules-base is missing: git fetch origin main && make _rules-base, 1 failed"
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
