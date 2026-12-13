# osprey: flavor=python
# osprey: namespace=issue_graph
# osprey: module=Raw
"""The JSON boundary for GitHub's REST issue payload [ISSUE-GRAPH-FETCH].

Every `Json` read in the package happens here: a `gh api` response becomes
`RawIssue` records and nothing past this module sees a JSON value.
"""

from ui import Doc
from issue_graph import Models

__all__ = ["issues", "open_numbers"]


def page_items(page):
    """`--slurp` wraps each page in a list; a saved flat list is one page of issues."""
    return Doc.items(page) if Doc.kind(page) == "list" else [page]


def pages(text) -> Result[list[Json], str]:
    """Every element of a `gh api --paginate --slurp` response, pages flattened."""
    match jsonDecode(text):
        case Success(value=doc):
            return Success(value=foldList(Doc.items(doc), [], lambda acc, page: listConcat(acc, page_items(page)))) if Doc.kind(doc) == "list" else Failure(error=f"GitHub's response is a {Doc.kind(doc)}, not a list of issues")
        case Failure(error=e):
            return Failure(error=f"GitHub's response is not JSON: {e}")


def label(doc):
    return Models.Label(name=Doc.text(doc, "name"), color=Doc.text(doc, "color"))


def assignee(doc):
    return Models.Assignee(login=Doc.text(doc, "login"), avatar=Doc.text(doc, "avatar_url"))


def numbers(doc, key):
    return mapList(Doc.fieldItems(doc, key), lambda item: unwrap_or(jsonInt(item), 0))


def field_option(doc, name):
    """The single-select option set on the issue field `name`, or "" when unset."""
    values = filterList(Doc.fieldItems(doc, "issue_field_values"), lambda v: Doc.text(v, "issue_field_name") == name)
    options = mapList(values, lambda v: Doc.text(Doc.field(v, "single_select_option"), "name"))
    return unwrap_or(listGet(options, 0), "")


def raw_issue(doc):
    deps = Doc.field(doc, "issue_dependencies_summary")
    return Models.RawIssue(
        number=Doc.number(doc, "number"), title=Doc.text(doc, "title"), body=Doc.text(doc, "body"),
        url=Doc.text(doc, "html_url"), created_at=Doc.text(doc, "created_at"), updated_at=Doc.text(doc, "updated_at"),
        labels=mapList(Doc.fieldItems(doc, "labels"), label), assignees=mapList(Doc.fieldItems(doc, "assignees"), assignee),
        priority_field=field_option(doc, "Priority"), pull_request=Doc.has(doc, "pull_request"),
        sub_issues=numbers(doc, "sub_issue_numbers"), blocked_by=numbers(doc, "blocked_by_numbers"),
        blocking=numbers(doc, "blocking_numbers"), sub_count=Doc.number(Doc.field(doc, "sub_issues_summary"), "total"),
        blocked_by_count=Doc.number(deps, "blocked_by"), blocking_count=Doc.number(deps, "blocking"))


def issues(text) -> Result[list[Models.RawIssue], str]:
    """The issues in a response, pull requests dropped."""
    match pages(text):
        case Success(value=docs):
            return Success(value=filterList(mapList(docs, raw_issue), lambda issue: not issue.pull_request))
        case Failure(error=e):
            return Failure(error=e)


def open_numbers(text) -> Result[list[int], str]:
    """The numbers of the open issues a relationship endpoint lists."""
    match pages(text):
        case Success(value=docs):
            return Success(value=mapList(filterList(docs, lambda d: Doc.text(d, "state") == "open"), lambda d: Doc.number(d, "number")))
        case Failure(error=e):
            return Failure(error=e)
