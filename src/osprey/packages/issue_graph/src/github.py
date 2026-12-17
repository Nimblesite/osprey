# osprey: flavor=python
# osprey: namespace=issue_graph
# osprey: module=GitHub
"""Reads a repository's open issues through the GitHub CLI [ISSUE-GRAPH-FETCH].

`gh` runs through `runArgv`, never a shell, so a repository name is only ever
an argument. Relationship endpoints are called only for issues whose summary
reports sub-issues, blockers or blocked work.
"""

from issue_graph import Models, Raw

__all__ = ["fetch"]


def released(out, handle) -> Result[str, str]:
    match runFree(handle):
        case Success(_):
            return out
        case Error(message=e):
            return Error(message=e)


def captured(handle, status):
    """stdout when `gh` exited 0, else its stderr as the reason."""
    return runStdout(handle) if status == 0 else andThen(runStderr(handle), lambda why: Error(message=f"gh exited with status {status}: {trim(why)}"))


def gh(arguments):
    match runArgv("gh", arguments, ""):
        case Success(value=handle):
            return released(andThen(runStatus(handle), lambda status: captured(handle, status)), handle)
        case Error(message=e):
            return Error(message=f"Could not run gh: {e}. Install the GitHub CLI and run gh auth login.")


def api(endpoint):
    return gh(["api", "--paginate", "--slurp", endpoint])


def relation(repo, number, count, path):
    return Success(value=[]) if count == 0 else andThen(api(f"repos/{repo}/issues/{number}/{path}"), Raw.open_numbers)


def all_ok(results):
    """Every value when all succeeded, else the first failure."""
    return foldList(results, Success(value=[]), lambda acc, r: andThen(acc, lambda xs: andThen(r, lambda x: Success(value=listAppend(xs, x)))))


def with_relations(repo, issue) -> Result[Models.RawIssue, str]:
    subs = relation(repo, issue.number, issue.sub_count, "sub_issues")
    blocked_by = relation(repo, issue.number, issue.blocked_by_count, "dependencies/blocked_by")
    blocking = relation(repo, issue.number, issue.blocking_count, "dependencies/blocking")
    return andThen(subs, lambda s: andThen(blocked_by, lambda b: andThen(blocking, lambda k: Success(value=update(issue, sub_issues=s, blocked_by=b, blocking=k)))))


def fetch(repo) -> Result[list[Models.RawIssue], str]:
    """Every open issue in `repo` with its sub-issues and dependencies.

    # Examples
    ```osprey native
    match fetch("Nimblesite/osprey"):
        case Success(value=found):
            print(f"{len(found)} open issues")
        case Error(message=e):
            print(e)
    ```
    """
    listed = andThen(mapError(api(f"repos/{repo}/issues?state=open&per_page=100"), lambda e: f"Could not list the open issues of {repo}: {e}. Check the repository name and run gh auth status."), Raw.issues)
    return andThen(listed, lambda xs: all_ok(mapList(xs, lambda issue: with_relations(repo, issue))))
