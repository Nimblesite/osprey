# osprey: flavor=python
"""[RELEASE-DISPATCH] The manual start of release.yml: tags the commit the run started on, then starts the release on that tag.

Pushing a tag starts the same release, so this serves a machine that may push branches only:
  gh api -X POST repos/OWNER/REPO/actions/workflows/release.yml/dispatches -f ref=main -f 'inputs[tag]=v1.2.3'
A tag that exists is refused first. Then the commit must be on main with green CI, and release.yml's own gates follow.
A release that fails after its tag is there: start release.yml with that tag as its ref instead of main.

[RELEASE-PROVEN] RULE=proven asks one thing only, for a tag that somebody pushed as well: whether CI showed on this code that
MutantKit refuses the planted fakes and passes every proof that counts. release.yml's first job runs it.

Run: osprey-release scripts/ci/tag-release.py --run, with TAG and what every workflow run has: GITHUB_REPOSITORY, GITHUB_REF and
GITHUB_SHA. RULE=test tries it against a planted GitHub. The last line ends in `, 0 failed`, or the run fails.
Every value reaches the shell as a variable of its environment and is never part of a command.
"""

WORK = "target/tag-release"
COMMIT = "1111111111111111111111111111111111111111"
HEAD = "2222222222222222222222222222222222222222"
VERSION = "^v[0-9]+[.][0-9]+[.][0-9]+$"
REPO = "repos/$GITHUB_REPOSITORY"
MERGED = ".[] | select(.merged_at != null and .merge_commit_sha == env.GITHUB_SHA and .base.ref == \"main\") | .head.sha"

# CI's job that judges the proofs and has to refuse the planted fakes [PROOF-GUARD-PLANTED]. Its name, as a URL holds it.
VERDICT = "Every%20proof%20that%20counts%20passes%20MutantKit%20and%20has%20two%20signatures"
LATEST = "[.check_runs[] | select(.app.slug == \"github-actions\")] | sort_by(.started_at) | last | .conclusion"
# How many merges in a row may have changed no code.
MERGES = 30

# Why nothing was released.
EXISTS = "the tag exists already"
ELSEWHERE = "the commit is not on main"
RED = "CI has not passed on the commit or on the pull request it merged"
UNPROVEN = "CI did not show on this code that MutantKit refuses fake proofs and passes those that count"
NO_TAG = "GitHub refused the tag"
UNNAMED = "the tag is not a version such as v1.2.3"
UNKNOWN = "GitHub did not say which tags exist"
BRANCH = "this starts on main only"
UNSTARTED = "the tag is there, but its release did not start: start release.yml with the tag as its ref"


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


def holds(world, condition):
    return run(f"{world} bash -c '{condition}'") == 0


def asked(world, name, path, query):
    """Whether GitHub answered. Its answer is in the file `name`."""
    return run(f"{world} gh api \"{REPO}/{path}\" -q '{query}' > {WORK}/{name}") == 0


def told(world, name, line):
    """Whether the answer has that very line."""
    return run(f"{world} grep -qxF \"{line}\" {WORK}/{name}") == 0


def green(world, commit):
    """Whether CI passed on the commit that the shell word `commit` stands for."""
    path = f"actions/workflows/ci.yml/runs?head_sha={commit}&status=completed"
    return asked(world, "runs", path, ".workflow_runs[].conclusion") and told(world, "runs", "success")


def merged(world):
    """Whether a pull request put the commit on main. Its last commit is in the file `heads`."""
    return asked(world, "heads", "commits/$GITHUB_SHA/pulls", MERGED) and run(f"[ -s {WORK}/heads ]") == 0


def merged_green(world):
    """CI runs on a pull request's last commit; the squash merge that puts it on main has another id."""
    return merged(world) and green(world, f"$(head -1 {WORK}/heads)")


def proven(world, left):
    """Whether the job on the proofs passed on what the commit merged. A merge that changed no code skips it, so the one before answers."""
    path = f"commits/$(head -1 {WORK}/heads)/check-runs?check_name={VERDICT}&filter=latest"
    if left == 0 or not merged(world) or not asked(world, "verdict", path, LATEST):
        return False
    elif told(world, "verdict", "skipped"):
        before = asked(world, "parent", "commits/$GITHUB_SHA", ".parents[0].sha")
        return before and proven(f"{world} export GITHUB_SHA=$(cat {WORK}/parent);", left - 1)
    else:
        return told(world, "verdict", "success")


def on_main(world):
    placed = asked(world, "place", "compare/$GITHUB_SHA...main", ".status")
    return placed and (told(world, "place", "identical") or told(world, "place", "ahead"))


def refused(world):
    """Why nothing may be tagged, or nothing."""
    if not asked(world, "tags", "git/matching-refs/tags/$TAG", ".[].ref"):
        return UNKNOWN
    elif told(world, "tags", "refs/tags/$TAG"):
        return EXISTS
    elif not holds(world, f"[[ \"$TAG\" =~ {VERSION} ]]"):
        return UNNAMED
    elif not holds(world, "[ \"$GITHUB_REF\" = refs/heads/main ]"):
        return BRANCH
    elif not on_main(world):
        return ELSEWHERE
    elif not green(world, "$GITHUB_SHA") and not merged_green(world):
        return RED
    elif not proven(world, MERGES):
        return UNPROVEN
    else:
        return ""


def tagged(world):
    """Tags the commit and starts the release. A tag made with a workflow's token starts no workflow by itself."""
    tag = f"gh api -X POST \"{REPO}/git/refs\" -f \"ref=refs/tags/$TAG\" -f \"sha=$GITHUB_SHA\" > {WORK}/tag"
    start = f"gh api -X POST \"{REPO}/actions/workflows/release.yml/dispatches\" -f \"ref=$TAG\" -f \"inputs[tag]=$TAG\" > {WORK}/start"
    if run(f"{world} {tag}") != 0:
        return NO_TAG
    elif run(f"{world} {start}") != 0:
        return UNSTARTED
    else:
        return ""


def released(world):
    why = refused(world)
    return why if why != "" else tagged(world)


# Answers what the case plants, and notes each call.
GITHUB = """#!/usr/bin/env bash
echo "$*" >> "$CALLS"
case "$*" in
  *"${DOWN:-nothing}"*) exit 1 ;;
  *matching-refs*) printf '%s\\n' $TAGS ;;
  *compare*) echo "$PLACE" ;;
  *check-runs*) [ "$(grep -c check-runs "$CALLS")" -le "$SKIPS" ] && echo skipped || echo "$VERDICT" ;;
  *parents*) echo 3333333333333333333333333333333333333333 ;;
  *head_sha="$GREEN"\\&*) printf 'failure\\nsuccess\\n' ;;
  *runs*) echo failure ;;
  *pulls*) [ -z "$PULL" ] || echo "$PULL" ;;
esac
"""


class Case:
    name: str
    planted: str
    why: str


def case(name, planted, why):
    return Case(name=name, planted=planted, why=why)


def planted_world(planted):
    good = f"GITHUB_REPOSITORY=o/r GITHUB_REF=refs/heads/main GITHUB_SHA={COMMIT} TAG=v1.2.3 TAGS= PLACE=ahead GREEN={COMMIT} PULL={HEAD} VERDICT=success SKIPS=0"
    return f"export PATH=\"$PWD/{WORK}:$PATH\" CALLS=$PWD/{WORK}/calls {good} DOWN=; export {planted};"


def ok_case(name, planted):
    return case(name, planted, "")


def not_proven(name, planted):
    return case(name, planted, UNPROVEN)


def down(name, endpoint, why):
    return case(name, f"DOWN={endpoint}", why)


def allowed():
    return [
        ok_case("a commit with green CI", "PLACE=ahead"),
        ok_case("main's own head", "PLACE=identical"),
        ok_case("a squash merge whose pull request was green", f"GREEN={HEAD} PULL={HEAD}"),
        ok_case("two merges that changed no code since the proofs were judged", "SKIPS=2"),
        ok_case("a longer version that starts the same", "TAGS=refs/tags/v1.2.30"),
    ]


def misplaced():
    return [
        case("a tag that exists", "TAGS=\"refs/tags/v1.2.30 refs/tags/v1.2.3\"", EXISTS),
        case("a commit that isn't on main", "PLACE=diverged", ELSEWHERE),
        case("a commit ahead of main", "PLACE=behind", ELSEWHERE),
        case("red CI", "GREEN=none", RED),
        case("a red pull request", f"GREEN=none PULL={HEAD}", RED),
        case("another branch", "GITHUB_REF=refs/heads/other", BRANCH),
        case("everything wrong at once", "TAGS=refs/tags/v1.2.3 GITHUB_REF=refs/heads/other PLACE=diverged GREEN=none", EXISTS),
    ]


def unproven():
    """The rest of CI is green each time."""
    return [
        not_proven("fakes that got through", "VERDICT=failure"),
        not_proven("a judge that was cancelled", "VERDICT=cancelled"),
        not_proven("a judge that never ran", "VERDICT=null"),
        not_proven("a failure under a merge that changed no code", "SKIPS=1 VERDICT=failure"),
        not_proven("a judge that is always skipped", "SKIPS=99"),
        not_proven("a commit that no pull request merged", "PULL="),
        not_proven("no answer about the proofs", "DOWN=check-runs"),
        not_proven("no answer about the merge before", "SKIPS=1 DOWN=parents"),
    ]


def silent():
    """GitHub answers nothing where the case says so."""
    return [
        down("no answer about the tags", "matching-refs", UNKNOWN),
        down("no answer about main", "compare", ELSEWHERE),
        down("no answer about CI", "head_sha", RED),
        down("a tag that GitHub refuses", "git/refs", NO_TAG),
        down("a release that does not start", "dispatches", UNSTARTED),
    ]


def unnamed(tag):
    return case(f"the tag {tag}", f"TAG={tag}", UNNAMED)


def every_case():
    names = mapList(["1.2.3", "v1.2", "v1.2.3-rc1", "\"v1.2.3;id\"", "\"\"", "\"$(printf \"v1.2.3\\\\nv1.2.4\")\""], unnamed)
    return foldList([misplaced(), unproven(), silent(), names], allowed(), listConcat)


def wrote(times):
    return run(f"[ \"$(grep -c -- '-X POST' {WORK}/calls)\" = {times} ]") == 0


def writes(why):
    """How often GitHub is asked to change something: never when a check refuses."""
    if why == "" or why == UNSTARTED:
        return 2
    elif why == NO_TAG:
        return 1
    else:
        return 0


def is_right(c):
    cleared = run(f": > {WORK}/calls") == 0
    return cleared and released(planted_world(c.planted)) == c.why and wrote(writes(c.why))


def tags_that_commit():
    """The tag names the commit, the release runs on the tag, and a tag that exists is the only thing asked about."""
    done = is_right(case("", "PLACE=ahead", ""))
    named = told("", "calls", f"api -X POST repos/o/r/git/refs -f ref=refs/tags/v1.2.3 -f sha={COMMIT}")
    started = told("", "calls", "api -X POST repos/o/r/actions/workflows/release.yml/dispatches -f ref=v1.2.3 -f inputs[tag]=v1.2.3")
    first = is_right(case("", "TAGS=refs/tags/v1.2.3", EXISTS)) and run(f"[ \"$(wc -l < {WORK}/calls)\" -eq 1 ]") == 0
    return done and named and started and first


def tried():
    bad = filterList(every_case(), lambda c: not is_right(c))
    failed = len(bad) + (0 if tags_that_commit() else 1)
    return join(mapList(bad, lambda c: f"FAIL {c.name}\n"), "") + f"tag release: {len(every_case()) + 1} cases, {failed} failed"


def tested():
    match writeFile(f"{WORK}/gh", GITHUB):
        case Success():
            return tried() if run(f"chmod +x {WORK}/gh") == 0 else "no planted GitHub, 1 failed"
        case Error:
            return "no planted GitHub, 1 failed"


def asks(rule):
    return holds("", f"[ \"${{RULE:-}}\" = {rule} ]")


def told_proven():
    """The answer for a tag that is there already."""
    return "tag release: MutantKit judged this code in CI, 0 failed" if proven("", MERGES) else f"::error::{UNPROVEN}\n1 failed"


def report():
    why = released("")
    return "tag release: the commit is tagged and its release has started, 0 failed" if why == "" else f"::error::{why}\n1 failed"


def answer():
    if run(f"mkdir -p {WORK}") != 0:
        return "no folder to work in, 1 failed"
    elif asks("test"):
        return tested()
    else:
        return told_proven() if asks("proven") else report()


def checked():
    """An arithmetic fault ends the run, and its Error answers for all of it ([ERR-RESULT])."""
    match attempt(answer):
        case Success(value=said):
            return said
        case Error(message=_):
            return "an arithmetic fault stopped the run, 1 failed"


print(checked())
