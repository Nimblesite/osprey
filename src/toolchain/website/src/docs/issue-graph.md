---
layout: page
title: "Osprey issue graph"
description: "Every open Osprey issue and how the issues relate, drawn from GitHub by @osprey/issue-graph, a command-line tool written in Osprey."
---

# Issue graph

This picture shows every open issue in the [Osprey repository](https://github.com/Nimblesite/osprey/issues), grouped by urgency. Each circle is one issue: bigger circles have more issues pointing at them, and a ring marks a showstopper. Solid arrows show which issue blocks another or which is a sub-issue; dashed lines show one issue mentioning another. Hover over an issue, or tab to it, to light up its links and read its summary. Select it to open it on GitHub.

{% if issueGraph.svg %}
<figure class="prose-figure">
{{ issueGraph.svg | safe }}
</figure>
{% else %}
<p><strong>This build has no graph.</strong> Run <code>make -C src/osprey/packages issue-graph</code> with the GitHub CLI signed in, then rebuild the site.</p>
{% endif %}

## Draw any repository

The graph comes from [`@osprey/issue-graph`](https://github.com/Nimblesite/osprey/tree/main/src/osprey/packages/issue_graph), a command-line package written in Osprey's Python flavor. It reads issues through the [GitHub CLI](https://cli.github.com/), so it works for any repository you can see:

```sh
cd src/osprey/packages/issue_graph
osprey . --run -- build --repo OWNER/NAME --group-labels bug,enhancement --out graph
```

That writes two files. `graph/graph.json` holds the facts: issues, priorities, groups and relationships, in the shape declared by the package's [typeDiagram](https://typediagram.dev/) model. `graph/graph.svg` is the picture, drawn from that data by a Jinja template and a stylesheet. Swap the stylesheet with `--css` to restyle it, or render the same data again with `render --data graph/graph.json`. This page uses the Osprey website's own stylesheet.

| Flag | What it does |
| --- | --- |
| `--group-labels a,b` | Groups each issue by the first of these labels it has |
| `--group-prefix lane/` | Groups by labels such as `lane/editor` |
| `--priority-labels a,b` | Ranks issues by these labels, most urgent first, after GitHub's Priority field |
| `--input FILE` | Reads a saved `gh api --paginate --slurp` response instead of calling GitHub |
| `--template FILE`, `--css FILE` | Uses your own theme |

The [issue graph specification](/spec/issuegraph/) covers the data, layout and theme contracts.
