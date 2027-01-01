# osprey: flavor=python
"""[RELEASE-SIGN-OFF] No release without the sign-off of two agents on the very commit that the tag names.

A sign-off is a comment on that commit, one line of it by itself: `SIGN-OFF release <name> PASS @ <the whole SHA>`.
It counts only just like that, one for each comment, from people who may write to the repository, and never from a comment
that was edited afterwards. Every other line that signs, fails or blocks a release stops it, whoever wrote it and however
they spell it: FAIL or BLOCK until the same name says PASS after it, and a line that nobody can read until its comment is gone.
The names are taken on trust: all agents write from one account, so nothing here shows that two of them are two agents.

Run: osprey-release scripts/ci/release-signed.py --run, with COMMIT, the comments as GitHub's API gives them in the file
COMMENTS, or REPO to fetch them. RULE=test tries it on planted comments. The last line ends in `, 0 failed`, or CI fails.
"""

WORK = "target/release-signed"
NEEDED = 2
WRITERS = "\"OWNER\", \"MEMBER\", \"COLLABORATOR\""
# An agent's name in this repository: Osprey, its harness and its number.
AGENT = "Osprey[A-Z][A-Za-z]*[1-9][0-9]*"
# The words however they are joined: SIGN OFF, SIGNOFF, or with another dash.
GAP = "[^A-Za-z0-9]"
SIGN_OFF = f"SIGN{GAP}*OFF"
SHA = "1234567890abcdef1234567890abcdef12345678"


def ignore(_handle, _kind, _text):
    pass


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


def variable(name):
    """What the environment holds under `name`. Only a shell can read it."""
    return unwrap_or(readFile(f"{WORK}/variable"), "") if run(f"printf %s \"${{{name}:-}}\" > {WORK}/variable") == 0 else ""


def fetched(repo, commit):
    """Every page of the commit's comments, in the order they were written."""
    return run(f"gh api --paginate 'repos/{repo}/commits/{commit}/comments?per_page=100' > {WORK}/comments")


# The last word of each name, as `name verdict`. A block counts from its last edit, so only a later sign-off lifts it.
READER = f"""
def stops(why): {{at: .updated_at, name: why, verdict: "BLOCK"}};
def read(line; alone): . as $comment
  | if (line | test("^SIGN-OFF release {AGENT} PASS @ " + $commit + "$")) and alone then
      select(.created_at == .updated_at and ([.author_association] | inside([{WRITERS}])))
      | {{at: .created_at, name: (line | split(" ")[2]), verdict: "PASS"}}
    else (line | capture("{SIGN_OFF}{GAP}+release{GAP}+(?<name>{AGENT}){GAP}+(FAIL|BLOCK)"; "i") // {{name: ("nobody can read: " + line)}}) as $said
      | $comment | stops($said.name) end;
[.[][] | [.body | split("\\n")[] | rtrimstr("\\r") | select(test("^{GAP}*>") | not)
    | select(test("^{GAP}*{SIGN_OFF}|{SIGN_OFF}{GAP}+release"; "i") or test("(FAIL|BLOCK){GAP}+release|release.*(FAIL|BLOCK)"))] as $lines
  | read($lines[]; ($lines | length) == 1)]
| group_by(.name | ascii_downcase)[] | sort_by([.at, .verdict != "PASS"]) | last | .name + " " + .verdict
"""


def verdicts(comments, commit):
    """Writes the last word of each name down."""
    match writeFile(f"{WORK}/reader.jq", READER):
        case Success():
            return run(f"jq -s -r --arg commit '{commit}' -f {WORK}/reader.jq {comments} > {WORK}/verdicts")
        case Error:
            return -1


def said(verdict):
    rows = unwrap_or(split(unwrap_or(readFile(f"{WORK}/verdicts"), ""), "\n"), [])
    return filterList(rows, lambda row: endsWith(row, f" {verdict}"))


def judged(comments, commit):
    """Why the commit may not be released, or nothing."""
    against = said("BLOCK") if verdicts(comments, commit) == 0 else ["the comments could not be read"]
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


def counted():
    """How many agents signed, and what the third one says."""
    return [
        case("two agents signed", [one(), two()], True),
        case("nobody signed", [], False),
        case("one agent signed", [one()], False),
        case("one agent signed twice", [one(), signed("OspreyClaude1", "PASS", "2")], False),
        case("one failed it", [one(), two(), signed("OspreyPi1", "FAIL", "3")], False),
        case("one blocks it", [one(), two(), signed("OspreyPi1", "BLOCK", "3")], False),
        case("one took it back", [one(), two(), codex("FAIL", "3")], False),
        case("the one who blocked it signed", [codex("BLOCK", "0"), one(), two()], True),
    ]


BLOCK = f"SIGN-OFF release OspreyPi1 BLOCK @ {SHA}"


def pi(body):
    return comment(body, "MEMBER", "3", "3")


def rejected(name, body):
    return case(name, [pi(body)], False)


def unblocked(name, body):
    return case(name, [pi(body), signed("OspreyPi1", "PASS", "4")], True)


def failed_with(name, body, who, edited):
    return case(name, [one(), comment(body, who, "2", edited)], False)


def unsigned():
    """Lines that look like a signature and are none."""
    line = f"SIGN-OFF release OspreyPi1 PASS @ {SHA}"
    return [
        failed_with("a signature of another commit", f"SIGN-OFF release OspreyPi1 PASS @ 9{SHA}", "MEMBER", "2"),
        failed_with("a signature of a short SHA", "SIGN-OFF release OspreyPi1 PASS @ 12345678", "MEMBER", "2"),
        failed_with("a stranger's signature", line, "NONE", "2"),
        failed_with("a signature written into an old comment", line, "MEMBER", "3"),
        failed_with("a quoted signature", f"> {line}", "MEMBER", "2"),
        case("a name that is no agent", [one(), signed("me", "PASS", "2")], False),
        case("a quoted block", [one(), two(), pi(f"> {BLOCK}")], True),
        case("a comment about signing", [one(), two(), pi("The SIGN-OFF is due tomorrow.")], True),
        case("a stranger's signature beside two others", [one(), two(), comment(line, "NONE", "3", "3")], True),
    ]


def blocks():
    """Blocks that are not written as the rule says."""
    return [
        case("a block that was edited afterwards", [comment(BLOCK, "MEMBER", "3", "4")], False),
        rejected("a block with a reason after it", f"{BLOCK}: memory bug"),
        rejected("a block with its reason in place of the commit", "SIGN-OFF release OspreyPi1 BLOCK: memory bug"),
        rejected("a block of a short SHA", "SIGN-OFF release OspreyPi1 BLOCK @ 12345678"),
        case("a block from an app", [comment(BLOCK, "NONE", "3", "3")], False),
        rejected("a lower-case block", f"sign-off release ospreypi1 block @ {SHA}"),
        rejected("a block in bold", f"**{BLOCK}**"),
        rejected("a block with a space before it", f"  {BLOCK}"),
        rejected("a block without a name", f"SIGN-OFF release BLOCK @ {SHA}"),
        rejected("a line that says neither", "SIGN-OFF release OspreyPi1 not yet"),
        rejected("a third agent under a wrong number", f"SIGN-OFF release OspreyPi01 PASS @ {SHA}"),
    ]


def spelled():
    """Blocks in other spellings."""
    return [
        rejected("a block after other words", f"Verdict: {BLOCK}"),
        rejected("a block without its dash", f"SIGN OFF release OspreyPi1 BLOCK @ {SHA}"),
        rejected("a block in one word", f"SIGNOFF release OspreyPi1 BLOCK @ {SHA}"),
        rejected("a block with another dash", f"SIGN\\u2011OFF release OspreyPi1 BLOCK @ {SHA}"),
        rejected("a block and nothing about signing", f"BLOCK release OspreyPi1 @ {SHA}"),
    ]


def lifted():
    """A block and the same name's signature, in both orders."""
    return [
        case("a block after its lifting", [signed("OspreyPi1", "PASS", "3"), comment(BLOCK, "MEMBER", "1", "4")], False),
        case("a block and its lifting at once", [signed("OspreyPi1", "PASS", "3"), pi(BLOCK)], False),
        unblocked("a block that was lifted", f"{BLOCK}: memory bug"),
        unblocked("a block after other words that was lifted", f"Verdict: {BLOCK}"),
        unblocked("a lower-case block that was lifted", "sign-off release ospreypi1 block"),
    ]


def one_agent():
    """One agent who looks like two."""
    two_names = f"SIGN-OFF release OspreyClaude1 PASS @ {SHA}\\nSIGN-OFF release OspreyCodex1 PASS @ {SHA}"
    return [
        case("one agent under two numbers", [one(), signed("OspreyClaude01", "PASS", "2")], False),
        case("one agent in two spellings", [one(), signed("OspreyCLAUDE1", "PASS", "2")], False),
        case("one comment for two names", [comment(two_names, "MEMBER", "1", "1")], False),
    ]


def beside_two(c):
    """The case, with the signatures of two other agents."""
    return Case(name=c.name, comments=listConcat([one(), two()], c.comments), released=c.released)


def every_case():
    planted = mapList(listConcat(blocks(), listConcat(spelled(), lifted())), beside_two)
    return foldList([unsigned(), one_agent(), planted], counted(), listConcat)


def is_right(c):
    planted = f"{WORK}/planted"
    match writeFile(planted, f"[{join(c.comments, ', ')}]"):
        case Success():
            return (judged(planted, SHA) == "") == c.released
        case Error:
            return False


def tested():
    bad = filterList(every_case(), lambda c: not is_right(c))
    broken = judged(f"{WORK}/nowhere", SHA) != ""
    failed = len(bad) + (0 if broken else 1)
    return join(mapList(bad, lambda c: f"FAIL {c.name}\n"), "") + f"release sign-off: {len(every_case()) + 1} cases, {failed} failed"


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
