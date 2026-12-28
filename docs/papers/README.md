# Papers

Research papers written in this repository, as LaTeX source with their references. A PDF is build output: `make paper` writes it to `target/papers/<name>/paper.pdf`, and it is never committed ([REPO-NO-ARTIFACTS]). The build needs `pdflatex` and `bibtex` (TeX Live with `texlive-latex-extra`, `texlive-science`, `texlive-publishers` for the IEEE class, and `texlive-bibtex-extra`).

| Paper | Source | What it is about |
| --- | --- | --- |
| Tests Cannot Tell: A Candidate Method for Detecting Code That Overfits Its Tests, and the Experiment That Would Refute It | [`overfitting/`](overfitting/paper.tex) | What can and cannot be proved about overfitting from a function and its tests, the candidate method that [Overwatch](../specs/tooling/Overwatch.md) is built to test, and the hypotheses that would refute it. It does not claim the method works. The Overwatch spec is based on this paper. |

A paper states which of its claims are proved and which wait for an experiment. A claim that rests on a measurement names how it was measured and where it stops.
