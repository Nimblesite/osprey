"""One file per benchmark run, `results/runs/<date>-<cpu>.json`, never overwritten: the
machine, every tool's version, how it was timed and each figure it measured. The
website's /benchmarks page joins the runs of one machine and lets a reader switch machines."""
import json
import re
from itertools import chain, count
from pathlib import Path

from merge_results import atomic_write

Cell = dict[str, object]
Data = dict[str, dict[str, Cell]]

ORDER: list[str] = ["osprey-arc", "osprey-gc", "osprey-ownership", "rust", "rust-checked", "c", "csharp",
                    "dart", "typescript", "codon", "blood", "rattle", "ocaml", "haskell", "osprey-wasm", "rust-wasm", "c-wasm"]
LABEL: dict[str, str] = {"osprey-arc": "Osprey (ARC)",
                         "osprey-gc": "Osprey (GC)",
                         "osprey-ownership": "Osprey (ownership)",
                         "rust": "Rust", "rust-checked": "Rust (checked)", "c": "C",
                         "csharp": "C# (AOT)", "dart": "Dart (AOT)", "typescript": "TypeScript",
                         "codon": "Codon", "blood": "Blood", "rattle": "Rattle",
                         "ocaml": "OCaml", "haskell": "Haskell",
                         "osprey-wasm": "Osprey (wasm)", "rust-wasm": "Rust (wasm)",
                         "c-wasm": "C (wasm)"}
# The tool whose version heads a language's column, then any other tool that built it.
TOOLS: dict[str, tuple[str, ...]] = {
    "osprey": ("Osprey", "Clang"), "rust": ("Rust",), "c": ("C compiler",), "c-wasm": ("Clang",), "csharp": (".NET",),
    "dart": ("Dart",), "typescript": ("Node.js",), "codon": ("Codon",),
    "blood": ("Blood",), "rattle": ("Rattle",), "ocaml": ("OCaml",), "haskell": ("GHC",)}


def family(lang: str) -> str:
    return lang.split("-")[0]


def tools_of(lang: str) -> tuple[str, ...]:
    return TOOLS.get(lang, TOOLS[family(lang)]) + (("Wasmtime",) if lang.endswith("wasm") else ())


def present_langs(data: Data) -> list[str]:
    seen = {lang for case in data.values() for lang, c in case.items() if c.get("status") == "ok"}
    return [l for l in ORDER if l in seen]


def waiting_langs(machines: dict[str, dict]) -> list[str]:
    """Languages with programs here that no machine has measured yet. Each gets an empty column until one does."""
    measured = {lang for machine in machines.values() for lang in machine["columns"]}
    return [l for l in ("blood", "rattle") if l not in measured]


def unlabelled(run: dict) -> str:
    """What this run fails to record: its CPU, OS, date or the version of a tool it used."""
    tools = run.get("tools", {})
    needed = {name for lang in present_langs(run["cases"]) for name in tools_of(lang)}
    missing = [k for k in ("cpu", "os", "date") if re.search("unknown|not recorded", run.get(k, "unknown"))]
    return ", ".join(missing + sorted(n for n in needed if "unknown" in tools.get(n, "unknown")))


def slug(text: str) -> str:
    return re.sub(r"[^a-z0-9]+", "-", text.lower()).strip("-")


def save_run(folder: Path, name: str, record: dict) -> Path:
    """Add a run's file, under a numbered name if that second already has one."""
    suffixes = chain([""], (f"-{n}" for n in count(2)))
    path = next(p for p in (folder / f"{slug(name)}{suffix}.json" for suffix in suffixes) if not p.exists())
    folder.mkdir(parents=True, exist_ok=True)
    atomic_write(path, json.dumps(record, indent=2, allow_nan=False, ensure_ascii=False) + "\n")
    return path


def column_runs(runs: list[dict]) -> dict[str, dict]:
    """For each language, the newest of `runs` (newest first) that measured it. A run of a few programs
    does not replace one of twice as many, so a column always has one run and one version."""
    sizes = [{l: sum(l in case for case in run["cases"].values()) for l in present_langs(run["cases"])} for run in runs]
    return {l: next(run for run, size in zip(runs, sizes) if size.get(l, 0) * 2 >= max(s.get(l, 0) for s in sizes))
            for l in ORDER if any(l in size for size in sizes)}


def column_sources(runs: list[dict]) -> dict[str, list[dict]]:
    """For each language its column's run, then the runs that alone measured one of its programs, which an
    Osprey column never has: it is one commit. A run made
    while the machine was busy counts only for a language that no quiet run measured."""
    quiet = [run for run in runs if not run.get("busy")]
    columns = {**column_runs(runs), **column_runs(quiet)}
    return {l: [columns[l], *([] if family(l) == "osprey" else _gap_runs(l, columns[l], runs if columns[l].get("busy") else quiet))]
            for l in ORDER if l in columns}


def _gap_runs(lang: str, main: dict, runs: list[dict]) -> list[dict]:
    """The newest run for each program that `main` lacks."""
    measured = lambda run: {n for n, case in run["cases"].items() if case.get(lang, {}).get("status") == "ok"}
    have, used = measured(main), []
    for run in runs:
        if measured(run) - have:
            used.append(run)
            have |= measured(run)
    return used


def machine_of(runs: list[dict]) -> dict:
    """One machine's figures: every language from its own run, and the runs they came from, newest first."""
    sources = column_sources(runs)
    cases: Data = {}
    for lang, used in sources.items():
        for run in used:
            for name, cells in run["cases"].items():
                if lang in cells:
                    cases.setdefault(name, {}).setdefault(lang, cells[lang])
    return {"cpu": runs[0]["cpu"], "cases": cases, "columns": {l: used[0] for l, used in sources.items()}, "sources": sources,
            "runs": [run for run in runs if any(run is one for used in sources.values() for one in used)]}


def by_machine(runs: dict[str, dict]) -> dict[str, dict]:
    """`runs` (newest first) joined by CPU. Languages compare when their machine and conditions match, whatever
    the day; a figure from a busy machine says so. [BENCH-BY-MACHINE]"""
    return {slug(cpu): machine_of([run for run in runs.values() if run["cpu"] == cpu])
            for cpu in dict.fromkeys(run["cpu"] for run in runs.values())}


def read_runs(folder: Path) -> dict[str, dict]:
    """Every run that can be fully labelled, newest first, keyed by its file's name."""
    runs = {p.stem: json.loads(p.read_text()) for p in sorted(folder.glob("*.json"), key=lambda p: p.stem, reverse=True)}
    return {name: run for name, run in runs.items() if not unlabelled(run)}
