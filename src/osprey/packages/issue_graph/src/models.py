# osprey: flavor=python
# osprey: namespace=issue_graph
# osprey: module=Models
"""Records generated from models.td by generate_models.py. Do not edit."""

__all__ = ["IssueGraph", "Group", "Priority", "Label", "Person", "Issue", "Edge", "Summary", "Scene", "Cluster", "Node", "Link", "Options", "RawIssue", "Cell", "Placed", "Scan", "Axial"]

class IssueGraph:
    """One repository's open issues and their relationships: the contents of graph.json [ISSUE-GRAPH-DATA]."""
    repo: str
    source_url: str
    published_at: str
    groups: list[Group]
    priorities: list[Priority]
    issues: list[Issue]
    edges: list[Edge]
    summary: Summary

class Group:
    """A set of issues drawn together; `index` is its position, which a theme maps to a colour."""
    id: str
    name: str
    index: int
    count: int

class Priority:
    """One step of the priority ladder; rank 0 is the most urgent."""
    id: str
    name: str
    rank: int
    count: int

class Label:
    """A GitHub label and its hex colour (no leading #)."""
    name: str
    color: str

class Person:
    """A GitHub user assigned to an issue."""
    login: str
    avatar: str

class Issue:
    """One open issue as the graph sees it."""
    number: int
    title: str
    url: str
    author: Person
    excerpt: str
    group: str
    priority: str
    labels: list[Label]
    assignees: list[Person]
    inbound: int
    created_at: str
    updated_at: str

class Edge:
    """A relationship from `source` to `target`: blocks, sub_issue or reference [ISSUE-GRAPH-DATA-EDGES]."""
    source: int
    target: int
    kind: str

class Summary:
    """Headline counts: open issues, issues with a relationship, relationships, and issues above normal priority."""
    open: int
    linked: int
    edges: int
    urgent: int

class Scene:
    """Everything a theme draws, positioned on a canvas of `width` by `height` [ISSUE-GRAPH-LAYOUT]."""
    width: int
    height: int
    legend_per_row: int
    repo: str
    source_url: str
    published_at: str
    summary: Summary
    priorities: list[Priority]
    clusters: list[Cluster]
    nodes: list[Node]
    links: list[Link]

class Cluster:
    """A group's honeycomb: centre, halo radius and where its label sits."""
    id: str
    name: str
    index: int
    count: int
    cx: int
    cy: int
    radius: int
    label_y: int

class Node:
    """One issue's circle at (x, y) with radius r."""
    number: int
    title: str
    url: str
    excerpt: str
    group_index: int
    priority_rank: int
    priority_name: str
    x: int
    y: int
    r: int
    inbound: int
    labels: str

class Link:
    """One relationship drawn as an SVG path."""
    source: int
    target: int
    kind: str
    path: str

class Options:
    """The parsed command line [ISSUE-GRAPH-CLI]."""
    command: str
    width: int
    repo: str
    input: str
    out: str
    data: str
    template: str
    css: str
    group_labels: list[str]
    group_prefix: str
    priority_labels: list[str]
    published_at: str

class RawIssue:
    """One issue as GitHub's REST API reports it, with its relationship numbers [ISSUE-GRAPH-FETCH]."""
    number: int
    title: str
    body: str
    url: str
    author: Person
    created_at: str
    updated_at: str
    labels: list[Label]
    assignees: list[Person]
    priority_field: str
    pull_request: bool
    sub_issues: list[int]
    blocked_by: list[int]
    blocking: list[int]
    sub_count: int
    blocked_by_count: int
    blocking_count: int

class Cell:
    """A point on the canvas."""
    x: int
    y: int

class Placed:
    """Clusters placed so far and the top of the next row."""
    clusters: list[Cluster]
    top: int

class Scan:
    """Excerpt scanner state: lines kept, inside a code fence, TL;DR heading seen, finished."""
    lines: list[str]
    in_code: bool
    found: bool
    done: bool

class Axial:
    """A honeycomb cell in axial coordinates."""
    q: int
    r: int
