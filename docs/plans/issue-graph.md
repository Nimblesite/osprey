# Issue graph [ISSUE-GRAPH]

Contract: [Issue Graph](../specs/ecosystem/IssueGraph.md). Package: [`src/osprey/packages/issue_graph`](../../src/osprey/packages/issue_graph/README.md).

Goal: one Osprey command draws any GitHub repository's open-issue graph, and the Osprey docs show this repository's graph in the site's own style.

## Why

Deslop's issue atlas showed which issues block which, but only for Deslop, and its graph code mixed data, layout and styling in one browser script. Osprey has 126 open issues and no picture of how they connect.

## Delivery

- [x] Spec: pipeline, CLI, data, layout and themes ([ISSUE-GRAPH]).
- [x] `models.td` declares `IssueGraph` and `Scene`; `make -C src/osprey/packages issue-graph-models` generates `src/models.py` ([ISSUE-GRAPH-DATA]).
- [x] `fetch` through `runArgv` and `gh api --paginate --slurp`, relationship calls only where GitHub reports some ([ISSUE-GRAPH-FETCH]).
- [x] `data`: edges, priority, groups, excerpt, inbound counts ([ISSUE-GRAPH-DATA-EDGES], [ISSUE-GRAPH-DATA-PRIORITY], [ISSUE-GRAPH-DATA-GROUP], [ISSUE-GRAPH-DATA-EXCERPT], [ISSUE-GRAPH-DATA-INBOUND]).
- [x] `layout`: honeycomb groups, flowing rows, curved links ([ISSUE-GRAPH-LAYOUT]).
- [x] `render` through `@osprey/jinja2` with the default theme ([ISSUE-GRAPH-THEME]).
- [x] `main` entry with `data`, `render` and `build` ([ISSUE-GRAPH-CLI]).
- [x] Osprey theme from the design system, `make -C src/osprey/packages issue-graph`, and the `/docs/issue-graph/` page ([ISSUE-GRAPH-CI]).
- [x] Out of PR CI: listed beside the Flutter port in the coverage, program-check and package-suite exclusions.
- [x] End-to-end suite over a saved `gh` response: every command, flag and failure path, asserted against the written files.

## Next

- [ ] Bring the suite into CI once the error-model branch has merged, with a coverage floor.
- [ ] Publish `@osprey/issue-graph` to the registry through `publish-packages.yml`.
- [x] Regenerate the website graph in the website deploy workflow (each stable release), so the published page stays current without a commit.
- [ ] Emit `graph.tdbin` beside `graph.json` once Osprey has a tdbin codec.
- [ ] Prove the layout's integer geometry (no overlapping nodes within a group) with the proof kernel.
