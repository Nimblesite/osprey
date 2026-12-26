# Papers

Research papers written in this repository, as LaTeX source with their references. A PDF is build output: `make paper` writes it to `target/papers/<name>/paper.pdf`, and it is never committed ([REPO-NO-ARTIFACTS]). The build needs `pdflatex` and `bibtex` (TeX Live with `texlive-latex-extra`, `texlive-science`, `texlive-bibtex-extra` and `lmodern`).

| Paper | Source | What it is about |
| --- | --- | --- |
| Tests Cannot Tell: Detecting Code That Overfits Its Tests by Semantic Retrieval, Mechanical Proof and Judgment | [`overfitting/`](overfitting/paper.tex) | What can and cannot be proved about overfitting from a function and its tests, and the algorithm that [Overwatch](../specs/tooling/Overwatch.md) is built to test. The Overwatch spec is based on this paper. |

A paper states which of its claims are proved and which wait for an experiment. A claim that rests on a measurement names how it was measured and where it stops.
