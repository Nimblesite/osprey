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


def pages(text):
    """Every element of a `gh api --paginate --slurp` response, pages flattened."""
    match jsonDecode(text):
        case Success(value=doc):
            return Success(value=foldList(Doc.items(doc), [], lambda acc, page: listConcat(acc, page_items(page)))) if Doc.kind(doc) == "list" else Error(message=f"GitHub's response is a {Doc.kind(doc)}, not a list of issues")
        case Error(message=e):
            return Error(message=f"GitHub's response is not JSON: {e}")


def label(doc):
    return Models.Label(name=Doc.text(doc, "name"), color=Doc.text(doc, "color"))


def person(doc):
    return Models.Person(login=Doc.text(doc, "login"), avatar=Doc.text(doc, "avatar_url"))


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
        url=Doc.text(doc, "html_url"), author=person(Doc.field(doc, "user")), created_at=Doc.text(doc, "created_at"), updated_at=Doc.text(doc, "updated_at"),
        labels=mapList(Doc.fieldItems(doc, "labels"), label), assignees=mapList(Doc.fieldItems(doc, "assignees"), person),
        priority_field=field_option(doc, "Priority"), pull_request=Doc.has(doc, "pull_request"),
        sub_issues=numbers(doc, "sub_issue_numbers"), blocked_by=numbers(doc, "blocked_by_numbers"),
        blocking=numbers(doc, "blocking_numbers"), sub_count=Doc.number(Doc.field(doc, "sub_issues_summary"), "total"),
        blocked_by_count=Doc.number(deps, "blocked_by"), blocking_count=Doc.number(deps, "blocking"))


def issues(text) -> Result[list[Models.RawIssue], str]:
    """The issues in a response, pull requests dropped.

    # Examples
    ```osprey
    response = '[[{"number": 7, "title": "Crash on save", "labels": [{"name": "bug", "color": "d73a4a"}]}, {"number": 8, "title": "A pull request", "pull_request": {}}]]'
    match issues(response):
        case Success(value=found):
            print(join(mapList(found, lambda i: f"#{i.number} {i.title} [{join(mapList(i.labels, lambda l: l.name), ',')}]"), "; "))
        case Error(message=e):
            print(e)
    ```
    ```output
    #7 Crash on save [bug]
    ```
    """
    match pages(text):
        case Success(value=docs):
            return Success(value=filterList(mapList(docs, raw_issue), lambda issue: not issue.pull_request))
        case Error(message=e):
            return Error(message=e)


def open_numbers(text) -> Result[list[int], str]:
    """The numbers of the open issues a relationship endpoint lists.

    # Examples
    ```osprey
    match open_numbers('[[{"number": 3, "state": "open"}, {"number": 4, "state": "closed"}], [{"number": 5, "state": "open"}]]'):
        case Success(value=numbers):
            print(numbers)
        case Error(message=e):
            print(e)
    ```
    ```output
    [3, 5]
    ```
    """
    match pages(text):
        case Success(value=docs):
            return Success(value=mapList(filterList(docs, lambda d: Doc.text(d, "state") == "open"), lambda d: Doc.number(d, "number")))
        case Error(message=e):
            return Error(message=e)
