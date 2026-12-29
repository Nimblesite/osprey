# osprey: flavor=python
"""[RELEASE-SIGN-OFF] No release without the sign-off of two agents on the very commit that the tag names.

A sign-off is a comment on that commit, one line of it by itself: `SIGN-OFF release <name> PASS @ <the whole SHA>`.
FAIL or BLOCK in place of PASS stops the release until the same name says PASS. Only the last word of each name counts,
only from people who may write to the repository, and never from a comment that was edited afterwards.

Run: osprey-release scripts/ci/release-signed.py --run, with COMMIT, the comments as GitHub's API gives them in the file
COMMENTS, or REPO to fetch them. RULE=test tries it on planted comments. The last line ends in `, 0 failed`, or CI fails.
"""

WORK = "target/release-signed"
NEEDED = 2
WRITERS = "\"OWNER\", \"MEMBER\", \"COLLABORATOR\""
# An agent's name in this repository: Osprey, its harness and its number.
AGENT = "Osprey[A-Z][A-Za-z]*[0-9]+"
SHA = "1234567890abcdef1234567890abcdef12345678"


def ignore(_handle, _kind, _text):
    pass


def run(command):
    match spawnProcess(command, ignore):
        case Success(value=handle):
            code = awaitProcess(handle)
            cleanupProcess(handle)
            return code
        case Error:
            return -1


def variable(name):
    """What the environment holds under `name`. Only a shell can read it."""
    return unwrap_or(readFile(f"{WORK}/variable"), "") if run(f"printf %s \"${{{name}:-}}\" > {WORK}/variable") == 0 else ""


def fetched(repo, commit):
    """Every page of the commit's comments, in the order they were written."""
    return run(f"gh api --paginate 'repos/{repo}/commits/{commit}/comments?per_page=100' > {WORK}/comments")


def verdicts(comments, commit):
    """`name verdict` of the last word of each agent."""
    counted = f"sort_by(.created_at)[] | select(.created_at == .updated_at) | select([.author_association] | inside([{WRITERS}])) | .body | split(\"\\n\")[] | rtrimstr(\"\\r\")"
    line = f"^SIGN-OFF release {AGENT} (PASS|FAIL|BLOCK) @ {commit}$"
    command = f"jq -s -r '[.[][]] | {counted}' {comments} | {{ grep -E '{line}' || true; }} | awk '{{ last[$3] = $4 }} END {{ for (name in last) print name, last[name] }}' | sort > {WORK}/verdicts"
    return run(f"bash -o pipefail -c \"$(cat <<'EOS'\n{command}\nEOS\n)\"")


def said(verdict):
    rows = unwrap_or(split(unwrap_or(readFile(f"{WORK}/verdicts"), ""), "\n"), [])
    return filterList(rows, lambda row: endsWith(row, f" {verdict}"))


def judged(comments, commit):
    """Why the commit may not be released, or nothing."""
    against = listConcat(said("FAIL"), said("BLOCK")) if verdicts(comments, commit) == 0 else ["the comments could not be read"]
    signed = len(said("PASS"))
    if len(against) > 0:
        return f"FAIL {commit}: {join(against, ', ')}"
    elif signed < NEEDED:
        return f"FAIL {commit}: {signed} of at least {NEEDED} agents signed this commit off. Each one comments on it: SIGN-OFF release <name> PASS @ {commit}"
    else:
        return ""


def comment(body, who, at, edited):
    return f"{{\"body\": \"{body}\", \"author_association\": \"{who}\", \"created_at\": \"{at}\", \"updated_at\": \"{edited}\"}}"


def signed(name, verdict, at):
    return comment(f"Reviewed.\\r\\nSIGN-OFF release {name} {verdict} @ {SHA}\\r\\n", "MEMBER", at, at)


class Case:
    name: str
    comments: list[str]
    released: bool


def case(name, comments, released):
    return Case(name=name, comments=comments, released=released)


def one():
    return signed("OspreyClaude1", "PASS", "1")


def codex(verdict, at):
    return signed("OspreyCodex1", verdict, at)


def two():
    return codex("PASS", "2")


def cases():
    line = f"SIGN-OFF release OspreyPi1 PASS @ {SHA}"
    return [
        case("two agents signed", [one(), two()], True),
        case("nobody signed", [], False),
        case("one agent signed", [one()], False),
        case("one agent signed twice", [one(), signed("OspreyClaude1", "PASS", "2")], False),
        case("one failed it", [one(), two(), signed("OspreyPi1", "FAIL", "3")], False),
        case("one blocks it", [one(), two(), signed("OspreyPi1", "BLOCK", "3")], False),
        case("one took it back", [one(), two(), codex("FAIL", "3")], False),
        case("the one who blocked it signed", [codex("BLOCK", "0"), one(), two()], True),
        case("a signature of another commit", [one(), comment(f"SIGN-OFF release OspreyPi1 PASS @ 9{SHA}", "MEMBER", "2", "2")], False),
        case("a signature of a short SHA", [one(), comment("SIGN-OFF release OspreyPi1 PASS @ 12345678", "MEMBER", "2", "2")], False),
        case("a stranger's signature", [one(), comment(line, "NONE", "2", "2")], False),
        case("a signature written into an old comment", [one(), comment(line, "MEMBER", "2", "3")], False),
        case("a quoted signature", [one(), comment(f"> {line}", "MEMBER", "2", "2")], False),
        case("a name that is no agent", [one(), signed("me", "PASS", "2")], False),
    ]


def is_right(c):
    planted = f"{WORK}/planted"
    match writeFile(planted, f"[{join(c.comments, ', ')}]"):
        case Success():
            return (judged(planted, SHA) == "") == c.released
        case Error:
            return False


def tested():
    bad = filterList(cases(), lambda c: not is_right(c))
    broken = judged(f"{WORK}/nowhere", SHA) != ""
    failed = len(bad) + (0 if broken else 1)
    return join(mapList(bad, lambda c: f"FAIL {c.name}\n"), "") + f"release sign-off: {len(cases()) + 1} cases, {failed} failed"


def released():
    commit = variable("COMMIT")
    got = fetched(variable("REPO"), commit)
    why = judged(f"{WORK}/comments", commit) if got == 0 else f"FAIL {commit}: its comments could not be fetched"
    return f"release sign-off: {join(said('PASS'), ', ')}, 0 failed" if why == "" else f"{why}\n1 failed"


def answer():
    if run(f"mkdir -p {WORK}") != 0:
        return "no folder to work in, 1 failed"
    else:
        return tested() if variable("RULE") == "test" else released()


def checked():
    """An arithmetic fault ends the check, and its Error answers the whole run ([ERR-RESULT])."""
    match attempt(answer):
        case Success(value=report):
            return report
        case Error(message=_):
            return "an arithmetic fault stopped the check, 1 failed"


print(checked())
