# Issue Graph [ISSUE-GRAPH]

`@osprey/issue-graph` is a command-line package that draws a picture of a GitHub repository's open issues and how they relate. It reads the issues with the GitHub CLI, writes the facts as typed data, and then renders that data through a template and a stylesheet. The data knows nothing about colour, layout or markup, so one fetch can feed any number of looks. Delivery: [the issue graph plan](../../plans/delivery/packages-and-split-repositories.md). Source: [`src/osprey/packages/issue_graph`](../../../src/osprey/packages/issue_graph/README.md).

It began as the [Deslop issue atlas](https://github.com/Nimblesite/Deslop/tree/main/site/src/assets/js/issues) (`graph.js` and `scripts/issues/generate_issue_report.py`, MIT, NIMBLESITE PTY LTD). That version was tied to Deslop's own lanes and priority field and drew the graph in the browser. This package works for any repository and renders ahead of time.

## Pipeline [ISSUE-GRAPH-PIPELINE]

```mermaid
flowchart LR
  gh["gh api"] --> fetch["fetch"]
  fetch --> data["graph.json<br/>(IssueGraph, models.td)"]
  data --> layout["layout"]
  layout --> scene["Scene"]
  scene --> tpl["Jinja template + CSS"]
  tpl --> svg["graph.svg"]
```

Each stage is a pure function of its input except `fetch`, which calls `gh`. The two files between the stages are the contract: a theme reads only the `Scene`, and the `Scene` is computed only from the `IssueGraph`.

## Running it [ISSUE-GRAPH-CLI]

The package has a `main` entry, so it runs directly:

```sh
osprey src/osprey/packages/issue_graph --run -- build --repo OWNER/NAME --out target/issue-graph
```

| Command | Reads | Writes |
| --- | --- | --- |
| `data` | GitHub through `gh`, or `--input FILE` holding `gh api --paginate --slurp` output | `--out DIR/graph.json` |
| `render` | `--data FILE` (`graph.json`) | `--out DIR/graph.svg` |
| `build` | GitHub, like `data` | both files |

| Flag | Meaning | Default |
| --- | --- | --- |
| `--repo OWNER/NAME` | Repository to read | `GITHUB_REPOSITORY` |
| `--input FILE` | Read issues from a saved `gh api` response instead of calling `gh` | none |
| `--group-labels a,b,c` | Group each issue by the first of these labels it carries; others go to `other` | group by priority |
| `--group-prefix P` | Group by the suffix of the first label that starts with `P` (`lane/`) | none |
| `--priority-labels a,b` | Priority ladder, highest first, read from labels | none |
| `--template FILE`, `--css FILE` | Theme | `themes/graph.svg.j2` and `themes/default.css` |
| `--published-at ISO` | Publication instant recorded in the data | now, UTC |
| `--width PIXELS` | Canvas width; groups wrap into rows and the legend wraps to fit. At least 480 | 1280 |

A wrong flag, a missing value, a `gh` failure, unreadable JSON or a template fault prints one plain sentence naming the problem and exits non-zero. The tool never writes a partial file: it writes to a temporary file and renames it.

## Fetching [ISSUE-GRAPH-FETCH]

`fetch` runs `gh` through `runArgv`, never a shell, so a repository name can never become a shell command. It reads `repos/{repo}/issues?state=open&per_page=100` with `--paginate --slurp` and drops pull requests. For each issue whose summary reports sub-issues, blockers or blocked work it reads `sub_issues`, `dependencies/blocked_by` and `dependencies/blocking`; issues that report none cost no extra call.

## Data [ISSUE-GRAPH-DATA]

[`models.td`](../../../src/osprey/packages/issue_graph/models.td) declares every record. `graph.json` is the JSON encoding of one `IssueGraph`, and the package's `src/models.py` is generated from the same file by `make -C src/osprey/packages issue-graph-models`.

- **[ISSUE-GRAPH-DATA-EDGES]** An edge joins two open issues. `sub_issue` runs from parent to child, `blocks` from the blocker to the blocked issue, and `reference` from an issue whose body mentions `#N` to issue `N`. Self-references and references to closed issues are dropped, and each `(source, target, kind)` appears once, sorted.
- **[ISSUE-GRAPH-DATA-PRIORITY]** An issue's priority is its GitHub `Priority` issue-field option when one is set, else the first `--priority-labels` label it carries, else `normal`. The ladder lists the configured priorities in order, then `normal`.
- **[ISSUE-GRAPH-DATA-GROUP]** `--group-prefix` wins over `--group-labels`; with neither, the group is the priority. Groups keep the order of the flag that defined them, with `other` last; a group no issue belongs to is left out. Labels match whatever their case, but a group or priority is named as GitHub spells its label: `area/CI` names the group `CI`.
- **[ISSUE-GRAPH-DATA-EXCERPT]** The excerpt is the body's `TL;DR` section when it has one, else its first readable lines, with headings, markdown decoration, emphasis, link targets, images (markdown or HTML), other HTML lines, table rows and fenced code removed, cut to 280 characters with an ellipsis.
- **[ISSUE-GRAPH-DATA-INBOUND]** `inbound` counts the edges that end at an issue.

No AI reads or rewrites anything. Every value comes from GitHub's own fields.

## Layout [ISSUE-GRAPH-LAYOUT]

The layout is deterministic integer geometry, so the same data always draws the same picture.

- **[ISSUE-GRAPH-LAYOUT-HONEYCOMB]** Each group is a honeycomb: issues fill hexagonal rings outward from the centre, most important first (priority rank, then inbound links, then lowest number). Neighbouring centres are `PITCH` apart. Ring `k` holds `6k` cells.
- **[ISSUE-GRAPH-LAYOUT-FLOW]** Groups flow left to right in rows no wider than the canvas, each row centred, and the canvas grows to fit the rows.
- **[ISSUE-GRAPH-LAYOUT-NODE]** Severity sets a node's size: the highest priority is drawn at radius 17 and the lowest (`normal`) at 9, with the levels between spaced evenly (showstopper 17, critical 13, normal 9 for this repository). Each inbound link adds 1, up to 2, never past 17.
- **[ISSUE-GRAPH-LAYOUT-LINK]** A link is a quadratic curve bowed to one side of the straight line, ending at the edge of its target so an arrowhead stays visible.

Deslop placed issues on a golden-angle spiral, which needs `sin` and `cos`. Osprey has no trigonometric builtins, and the honeycomb needs only `√3/2`, written as the integer ratio `866/1000`.

## Themes [ISSUE-GRAPH-THEME]

A theme is a [Jinja](https://jinja.palletsprojects.com/) template plus a stylesheet, rendered by [`@osprey/jinja2`](../../../src/osprey/packages/jinja2/README.md). The template receives `scene` and `css` and must emit a complete SVG document.

- **[ISSUE-GRAPH-THEME-SCOPE]** Every selector in a theme's CSS sits under the SVG's root class, so an SVG inlined into a web page cannot restyle the page.
- **[ISSUE-GRAPH-THEME-LINKS]** Each node links to its issue and carries a `<title>` with its number, title and excerpt, so the picture works without JavaScript and reads aloud. Each link path carries `data-source` and `data-target`, so a page script can find an issue's relationships.
- **[ISSUE-GRAPH-THEME-CLASSES]** Colour comes from classes the scene names: `group-<index>`, `priority-<rank>`, `edge-<kind>`. The data holds no colour.

The package ships `themes/graph.svg.j2` and `themes/default.css`. The Osprey website keeps its own theme in `src/toolchain/website/issue-graph/`, drawn from [the design system](../../../src/toolchain/website/design_system.md). The `/docs/issue-graph/` page embeds `graph.json` beside the SVG, and its script reads that data, not the drawing. Hovering over or focusing an issue dims everything outside its relationships and shows a card with its title. Tapping or selecting it opens a details panel (a bottom sheet on phones) with its labels, dates, summary, every issue it blocks, is blocked by, contains, belongs to or mentions, and a link to GitHub. The site groups Osprey's issues by their `area/` label.

## Where it runs [ISSUE-GRAPH-CI]

The tool is an internal site-generation utility, not a published core library: `src/osprey/packages/unpublished.txt` keeps it out of registry publishing (`release-packages.sh`, `publish-packages.yml`) and pull-request CI gates (package coverage, program-check and package-suite lists), and the website builds without a graph (the page then says how to make one). `make -C src/osprey/packages issue-graph` draws this repository at 960 pixels into `target/issue-graph/`, and the website's `/docs/issue-graph/` page inlines it. Every site deploy, which each stable release runs, runs that target first with a read-only issues token, so the published page shows the issues open at release time.
