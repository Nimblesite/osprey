# osprey: flavor=python
"""[PAPER-PDF] Builds the PDF of a paper from its LaTeX source: pdflatex, bibtex,
then pdflatex twice so citations and cross-references settle.

A paper is a folder with `paper.tex` and `references.bib`. The PDF and every
intermediate file go to target/papers/<folder name>/, which git ignores: a PDF
is build output and is never committed ([REPO-NO-ARTIFACTS]).

Needs `pdflatex` and `bibtex` on PATH (TeX Live: texlive-latex-extra,
texlive-science, texlive-publishers, texlive-bibtex-extra).
Run: osprey scripts/papers/build-pdf.py --run -- docs/papers/overfitting
"""

OUT_ROOT = "target/papers"
LATEX = "pdflatex -interaction=nonstopmode -halt-on-error"


class Step:
    name: str
    command: str


def ignore(_handle, _kind, _text):
    pass


def run(command):
    """The exit code of `command`, or -1 when it could not be started."""
    match spawnProcess(command, ignore):
        case Success(value=handle):
            code = unwrap_or(awaitProcess(handle), -1)
            cleanupProcess(handle)
            return code
        case Error:
            return -1


def folder_name(path):
    segments = filterList(unwrap_or(split(path, "/"), []), lambda s: s != "" and s != ".")
    return unwrap_or(listGet(listReverse(segments), 0), "")


def latex(source, out):
    return f"out=\"$(pwd)/{out}\" && cd '{source}' && {LATEX} -output-directory \"$out\" paper.tex >> \"$out/build.log\" 2>&1"


def steps(source, out):
    return [
        Step(name="find pdflatex and bibtex on PATH", command="command -v pdflatex > /dev/null && command -v bibtex > /dev/null"),
        Step(name="find paper.tex and references.bib", command=f"test -f '{source}/paper.tex' && test -f '{source}/references.bib'"),
        Step(name="prepare the output folder", command=f"mkdir -p '{out}' && : > '{out}/build.log'"),
        Step(name="typeset (first pass)", command=latex(source, out)),
        Step(name="resolve the citations", command=f"src=\"$(pwd)/{source}\" && cd '{out}' && BIBINPUTS=\"$src:\" bibtex paper >> build.log 2>&1"),
        Step(name="typeset (second pass)", command=latex(source, out)),
        Step(name="typeset (third pass)", command=latex(source, out)),
        Step(name="leave no unresolved citation or reference", command=f"! grep -q 'undefined' '{out}/paper.log'"),
    ]


def first_failure(failed, step):
    """Runs `step` unless an earlier one failed; the name of the first failure, or ""."""
    if failed != "":
        return failed
    elif run(step.command) == 0:
        return ""
    else:
        return step.name


def build(source):
    out = f"{OUT_ROOT}/{folder_name(source)}"
    failed = foldList(steps(source, out), "", first_failure)
    if failed == "":
        return f"paper: {out}/paper.pdf written, 0 failed"
    else:
        return f"error: could not {failed}. See {out}/build.log, 1 failed"


def main_report():
    source = unwrap_or(listGet(args(), 0), "")
    if source == "":
        return "error: no paper folder given. Run: osprey scripts/papers/build-pdf.py --run -- docs/papers/overfitting, 1 failed"
    else:
        return build(source)


print(main_report())
