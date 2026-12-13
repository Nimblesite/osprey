typeDiagram
# One repository's open issues and their relationships: the contents of graph.json [ISSUE-GRAPH-DATA].
type IssueGraph { repo: String source_url: String published_at: String groups: List<Group> priorities: List<Priority> issues: List<Issue> edges: List<Edge> summary: Summary }
# A set of issues drawn together; `index` is its position, which a theme maps to a colour.
type Group { id: String name: String index: Int count: Int }
# One step of the priority ladder; rank 0 is the most urgent.
type Priority { id: String name: String rank: Int count: Int }
# A GitHub label and its hex colour (no leading #).
type Label { name: String color: String }
# A GitHub user assigned to an issue.
type Person { login: String avatar: String }
# One open issue as the graph sees it.
type Issue { number: Int title: String url: String author: Person excerpt: String group: String priority: String labels: List<Label> assignees: List<Person> inbound: Int created_at: String updated_at: String }
# A relationship from `source` to `target`: blocks, sub_issue or reference [ISSUE-GRAPH-DATA-EDGES].
type Edge { source: Int target: Int kind: String }
# Headline counts: open issues, issues with a relationship, relationships, and issues above normal priority.
type Summary { open: Int linked: Int edges: Int urgent: Int }
# Everything a theme draws, positioned on a canvas of `width` by `height` [ISSUE-GRAPH-LAYOUT].
type Scene { width: Int height: Int legend_per_row: Int repo: String source_url: String published_at: String summary: Summary priorities: List<Priority> clusters: List<Cluster> nodes: List<Node> links: List<Link> }
# A group's honeycomb: centre, halo radius and where its label sits.
type Cluster { id: String name: String index: Int count: Int cx: Int cy: Int radius: Int label_y: Int }
# One issue's circle at (x, y) with radius r.
type Node { number: Int title: String url: String excerpt: String group_index: Int priority_rank: Int priority_name: String x: Int y: Int r: Int inbound: Int labels: String }
# One relationship drawn as an SVG path.
type Link { source: Int target: Int kind: String path: String }
# The parsed command line [ISSUE-GRAPH-CLI].
type Options { command: String width: Int repo: String input: String out: String data: String template: String css: String group_labels: List<String> group_prefix: String priority_labels: List<String> published_at: String }
# One issue as GitHub's REST API reports it, with its relationship numbers [ISSUE-GRAPH-FETCH].
type RawIssue { number: Int title: String body: String url: String author: Person created_at: String updated_at: String labels: List<Label> assignees: List<Person> priority_field: String pull_request: Bool sub_issues: List<Int> blocked_by: List<Int> blocking: List<Int> sub_count: Int blocked_by_count: Int blocking_count: Int }
# A point on the canvas.
type Cell { x: Int y: Int }
# Clusters placed so far and the top of the next row.
type Placed { clusters: List<Cluster> top: Int }
# Excerpt scanner state: lines kept, inside a code fence, TL;DR heading seen, finished.
type Scan { lines: List<String> in_code: Bool found: Bool done: Bool }
# A honeycomb cell in axial coordinates.
type Axial { q: Int r: Int }
