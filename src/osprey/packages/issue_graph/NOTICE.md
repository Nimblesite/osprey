# @osprey/issue-graph: licensing and upstream acknowledgement

The Osprey implementation is provided under the normal [MIT license](LICENSE), Copyright (c) 2026 NIMBLESITE PTY LTD, Australia. This does not claim ownership of any third-party material identified below.

## Upstream references

The test scenarios in `tests/main.py` port [Deslop](https://github.com/Nimblesite/Deslop)'s `scripts/issues/test_generate_issue_report.py`: its issue numbers, titles, bodies and expected values. Deslop is MIT-licensed by the same copyright holder, NIMBLESITE PTY LTD, so that material is covered by this package's own `LICENSE`. The rest of the package is original Osprey code: it reads open issues through the GitHub CLI (`gh`), writes a typed `graph.json` from `models.td` and draws a themed SVG. It builds on `@osprey/json` and `@osprey/jinja2`, which ship under their own licences and notices.

GitHub is a trademark of GitHub, Inc., named only to say which service the package reads. No GitHub code is bundled or linked.

## Specifically retained third-party material

None identified. The cumulative expression is `MIT`.

## Distribution

The publisher carries `LICENSE` and this acknowledgement in the digest-pinned release. Upstream project names provide acknowledgement and imply no endorsement.
