# osprey: flavor=python
"""batch READER FOLDER WORK: every check in FOLDER/recorded against what jq 1.7.1 said ([DEEZL-RECORDED]), with its files in WORK.

gaps.json lists the programs that are known to differ, with the reason. One that no longer differs has to leave the list.
Prints each failure, and then how many checks ran and failed. Texts travel in base64, for some hold a character 0.
"""

SECONDS = 5
# The most memory that a program may take, in thousands of bytes.
MEMORY = 1200000
SHOWN = 12
REFUSAL = "^(Line [0-9]+(, column|: .* is not defined)|Cannot use .* as object key|Invalid escape)"
# One line of bash for each check: its number, the program in base64, the program, the input, the answer and the flags. A check with a
# character 0, which bash can't hold, keeps all its texts in base64.
CHECK = """foreach inputs as $check (-1; . + 1; [., $check]) | select(.[0] % 2 == $worker) | .[0] as $number | .[1] | (.[2] | map(@sh) | join(" ")) as $flags
| if any(.[0, 1, 3]; contains("\\u0000")) then "zero \\($number) \\(.[0] | @base64) '\\(.[1] | @base64)' \\(.[3] | @base64) \\($flags)"
else "check \\($number) '\\(.[0] | @base64)' \\(.[0] | @sh) \\(.[1] | @sh) \\(.[3] | @sh) \\($flags)" end"""
# Runs the checks of one worker, and says of each whether the answer is right. The words of a refusal are free.
WORKER = f"""ulimit -v {MEMORY}
own=$1 reader=$2
found() {{ echo "$1|$2|$3" >> $own.found; }}
run() {{ timeout {SECONDS} "$reader" $own.program "$@" < $own.given > $own.said 2>&1; [ $? -ne 124 ]; }}
zero() {{
  local number=$1 program=$2; base64 -d <<< "$2" > $own.program; base64 -d <<< "$3" > $own.given; base64 -d <<< "$4" > $own.right; shift 4
  if ! run "$@"; then found $number $program 'it does not end'
  elif cmp -s $own.right $own.said; then found $number $program right
  else found $number $program 'another answer, and a character 0 is in it'; fi
}}
check() {{
  local number=$1 program=$2 right=$5 said first; printf %s "$3" > $own.program; printf %s "$4" > $own.given; shift 5
  if ! run "$@"; then found $number "$program" 'it does not end'; return; fi
  if IFS= read -r -d '' said < $own.said; then found $number "$program" 'a character 0 where none should be'; return; fi
  first=${{said%%$'\\n'*}}
  if [ "$said" = "$right" ] || {{ [ "$right" = REFUSED ] && [[ $first =~ $refusal ]]; }}; then found $number "$program" right
  else first=${{said//[$'\\n|']/ }}; found $number "$program" "${{first:0:300}}"; fi
}}
refusal='{REFUSAL}'
. ./$own
"""


class Failure:
    program: str
    how: str


def ignore(_handle, _kind, _text):
    pass


def argument(at):
    return unwrap_or(listGet(args(), at), "")


def run(command):
    match spawnProcess(command, ignore):
        case Success(value=handle):
            code = unwrap_or(awaitProcess(handle), -1)
            cleanupProcess(handle)
            return code
        case Error:
            return -1


def rows_of(name):
    return filterList(lines(unwrap_or(readFile(f"{argument(2)}/{name}"), "")), lambda row: row != "")


def script():
    """All that bash does: write the checks down, share them between two workers and gather what they found."""
    return f"""set -euo pipefail
cd '{argument(2)}'
for own in 0 1; do cat '{argument(1)}'/recorded/*.jsonl | jq -nr --argjson worker $own -f checks.jq > $own; done
cat '{argument(1)}'/recorded/*.jsonl | grep -c . > count
jq -r '.[][] | @base64' '{argument(1)}/gaps.json' > gaps
for own in 0 1; do bash worker.sh $own '{argument(0)}' & done
wait
cat 0.found 1.found | sort -n > found
"""


def part(row, at):
    return unwrap_or(listGet(unwrap_or(split(row, "|"), []), at), "")


def failure(row):
    return Failure(program=part(row, 1), how=part(row, 2))


def plain(program):
    """The text of a program, as jq writes it."""
    code = run(f"cd '{argument(2)}' && echo '{program}' | jq -R '@base64d' > shown")
    return trim(unwrap_or(readFile(f"{argument(2)}/shown"), "")) if code == 0 else program


def report(ran, wrong, known):
    differs = mapList(wrong, lambda one: one.program)
    news = filterList(wrong, lambda one: not listContains(known, one.program))
    closed = filterList(known, lambda program: not listContains(differs, program))
    said = mapList(listTake(news, SHOWN), lambda one: f"{plain(one.program)}\n  Deezl: {one.how}")
    left = mapList(listTake(closed, SHOWN), lambda program: f"no longer a gap, take it out of gaps.json: {plain(program)}")
    last = f"{ran} checks, {wrapAdd(len(news), len(closed))} failed"
    return join(listAppend(listConcat(said, left), last), "\n")


def ready():
    return is_written("worker.sh", WORKER) and is_written("checks.jq", CHECK) and is_written("batch.sh", script())


def is_written(name, content):
    match writeFile(f"{argument(2)}/{name}", content):
        case Success():
            return True
        case Error:
            return False


def answer():
    if not ready() or run(f"bash '{argument(2)}/batch.sh' 2> '{argument(2)}/errors'") != 0:
        return f"the checks did not run: {join(rows_of('errors'), ' ')}, 1 failed"
    elif join(rows_of("count"), "") != f"{len(rows_of('found'))}" or len(rows_of("found")) == 0:
        return "not every check ran, 1 failed"
    else:
        wrong = mapList(filterList(rows_of("found"), lambda row: part(row, 2) != "right"), failure)
        return report(len(rows_of("found")), wrong, rows_of("gaps"))


print(answer())
