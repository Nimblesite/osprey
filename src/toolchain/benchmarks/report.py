#!/usr/bin/env python3
"""Aggregate harness output into the website's benchmark report — generated
MECHANICALLY, never hand-edited.

Reads <out>/raw.jsonl (per case/lang: status + peak RSS), the hyperfine
exports in <out>/hf/<case>.json (per case/lang: timing) and, for a case with no
export on this machine, the timing already published in <out>/results.json,
then writes:

  <out>/results.json — every published cell, the run that measured it, and each
      run's machine and toolchain versions.
  src/toolchain/website/src/_includes/benchmarks-tables.html — the /benchmarks page's
      tables, from `one-machine` alone: one run of every language on one machine. Every
      table names its CPU, OS, Osprey commit and language versions, and a run that cannot
      name them all is refused. `results` keeps the newest figure for every cell, whichever
      machine measured it, so it never reaches the page.
  src/toolchain/benchmarks/README.md — measured binarytrees figures between generated
      markers, from `results` only.
"""
import html
import json
import math
import os
import platform
import re
import subprocess
import sys
from datetime import date
from pathlib import Path
from typing import Callable, Optional

from merge_results import TIMING, atomic_write, valid_timing

ORDER: list[str] = ["osprey-arc", "osprey-gc", "osprey-ownership", "rust", "rust-checked", "c", "csharp",
                    "dart", "typescript", "codon", "ocaml", "haskell", "osprey-wasm", "rust-wasm", "c-wasm"]
LABEL: dict[str, str] = {"osprey-arc": "Osprey (ARC)",
                         "osprey-gc": "Osprey (GC)",
                         "osprey-ownership": "Osprey (ownership)",
                         "rust": "Rust", "rust-checked": "Rust (checked)", "c": "C",
                         "csharp": "C# (AOT)", "dart": "Dart (AOT)", "typescript": "TypeScript",
                         "codon": "Codon",
                         "ocaml": "OCaml", "haskell": "Haskell",
                         "osprey-wasm": "Osprey (wasm)", "rust-wasm": "Rust (wasm)",
                         "c-wasm": "C (wasm)"}
OSPREY_COLUMNS = ("osprey-arc", "osprey-gc", "osprey-ownership", "osprey-wasm")
PAGE_RESULTS = "one-machine"
REPO = Path(__file__).resolve().parent.parent.parent.parent

Cell = dict[str, object]
Data = dict[str, dict[str, Cell]]


def recorded_results(path: Path) -> Data:
    return json.loads(path.read_text()).get("cases", {}) if path.exists() else {}


def load(out: Path, run: Optional[str] = None) -> Data:
    """Merge raw status/RSS records with timings, keyed by case/lang.

    Start from complete published cells, then overwrite only measured values.
    Missing rows, failed runs and zero RSS samples retain their previous values.
    Hyperfine exports replace timings only when all four fields are valid; a
    replaced cell takes this export's median (or none) and is stamped with `run`.
    """
    data = recorded_results(out / "results.json")
    for line in (out / "raw.jsonl").read_text().splitlines():
        r = json.loads(line)
        cell = data.setdefault(r["case"], {}).setdefault(r["lang"], {})
        if r["status"] == "ok" or cell.get("status") != "ok":
            cell.update(status=r["status"], rss=r["rss"] or cell.get("rss", 0))
            if "peak_live_bytes" in r:
                cell["peak_live_bytes"] = r["peak_live_bytes"]
    for hf in (out / "hf").glob("*.json"):
        for res in json.loads(hf.read_text())["results"]:
            cell = data.get(hf.stem, {}).get(res.get("command"))
            if cell is not None and cell.get("status") == "ok" and valid_timing(res):
                retime(cell, res, run)
    return {name: {l: c for l, c in case.items() if l in ORDER} for name, case in data.items()}


def retime(cell: Cell, res: dict, run: Optional[str]) -> None:
    cell.update({k: res[k] for k in TIMING})
    cell.pop("median", None)
    if valid_timing({**res, "mean": res.get("median")}):
        cell["median"] = res["median"]
    if run:
        cell["run"] = run


def present_langs(data: Data) -> list[str]:
    seen = {lang for case in data.values() for lang, c in case.items() if c.get("status") == "ok"}
    return [l for l in ORDER if l in seen]


def fmt_time(sec: float) -> str:
    ms = sec * 1000.0
    return f"{ms:.1f}&nbsp;ms" if ms < 1000 else f"{sec:.3f}&nbsp;s"


def fmt_mem(b: float) -> str:
    mib = b / (1024 * 1024)
    return f"{b / 1024:.0f}&nbsp;KiB" if mib < 1 else f"{mib:.1f}&nbsp;MiB"


def plain(text: str) -> str:
    return text.replace("&nbsp;", " ")


def geomean(xs: list[float]) -> float:
    ys = [x for x in xs if x and x > 0]
    return math.exp(sum(math.log(x) for x in ys) / len(ys)) if ys else float("nan")


def vals(case: dict[str, Cell], key: str) -> dict[str, float]:
    """The numeric `key` (mean / rss) of every language that ran OK in this case.

    A falsy value (rss == 0) means "not measured" — wasm runs under wasmtime, whose
    host RSS isn't comparable — so it is excluded here and rendered as "—"."""
    return {l: float(c[key]) for l, c in case.items()
            if c.get("status") == "ok" and c.get(key)}


def ratios(data: Data, cases: list[str], osprey: str, lang: str, key: str) -> list[float]:
    """`osprey`'s value divided by `lang`'s, for every case both measured."""
    rs: list[float] = []
    for n in cases:
        o, x = data[n].get(osprey, {}), data[n].get(lang, {})
        if o.get("status") == "ok" and x.get("status") == "ok" and o.get(key) and x.get(key):
            rs.append(float(o[key]) / float(x[key]))
    return rs


def wins(data: Data, cases: list[str], key: str) -> list[str]:
    """Cases where one Osprey column is STRICTLY the fastest / lightest of all."""
    return [n for n in cases if osprey_wins(vals(data[n], key))]


def osprey_wins(v: dict[str, float]) -> bool:
    return any(l.startswith("osprey") and all(x < o for k, o in v.items() if k != l) for l, x in v.items())


def cell_missing(c: Cell) -> str:
    return {"build_failed": "build✗", "wrong_output": "wrong✗", "ownership_refused": "refused"}.get(str(c.get("status")), "—")


def table(title: str, head: str, rows: str, compact: bool = False) -> str:
    """`title`, then a `.comparison-table` that scrolls on its own under it, so the title
    never scrolls away. A compact table sizes to its content."""
    return (f'{title}\n<div class="comparison-table bench{" is-compact" if compact else ""}" tabindex="0" role="region" '
            f'aria-label="Benchmark results, scrollable"><table><thead><tr>{head}</tr></thead>'
            f"<tbody>{rows}</tbody></table></div>")


def value_table(data: Data, langs: list[str], cases: list[str], key: str, fmt: Callable[[float], str],
                title: str, run: dict) -> str:
    """A `.comparison-table` of `key` per case/lang: the fastest of `langs` badged, Osprey wins starred."""
    return table(title, heads("Program", langs, run), "".join(_row(data[n], n, langs, key, fmt) for n in cases))


def _row(case: dict[str, Cell], name: str, langs: list[str], key: str, fmt: Callable[[float], str]) -> str:
    v = {l: x for l, x in vals(case, key).items() if l in langs}
    best = min(v.values()) if v else None
    return (f"<tr><td>{html.escape(name)}</td>"
            + "".join(_td(case.get(l, {}), l, key, fmt, v, best) for l in langs) + "</tr>")


def _td(c: Cell, lang: str, key: str, fmt: Callable[[float], str],
        v: dict[str, float], best: Optional[float]) -> str:
    ok = lang in v
    txt = fmt(float(c[key])) if ok else cell_missing(c)
    classes = ["num"] + (["col-osprey"] if lang.startswith("osprey") else [])
    if ok and best is not None and float(c[key]) == best:
        strict = all(float(c[key]) < o for l, o in v.items() if l != lang)
        classes.append("win" if lang.startswith("osprey") and strict else "best")
        txt += " ★" if classes[-1] == "win" else ""
    if ok and key == "mean" and c.get("stddev") is not None:
        txt += f'<span class="sd">±{milliseconds(float(c["stddev"]))}</span>'
    tip = f' title="{html.escape(tooltip(c, key))}"' if ok else ""
    return f'<td class="{" ".join(classes)}"{tip}>{txt}</td>'


def tooltip(c: Cell, key: str) -> str:
    """Every recorded statistic for one cell, and where it was measured."""
    if key == "mean":
        stats = [f"mean {plain(fmt_time(float(c['mean'])))}"] + [
            f"{label} {plain(fmt_time(float(c[k])))}" for k, label in
            (("median", "median"), ("stddev", "standard deviation"), ("min", "min"), ("max", "max"))
            if c.get(k) is not None]
    else:
        stats = [f"peak RSS {plain(fmt_mem(float(c['rss'])))}, highest of three runs"]
        if "peak_live_bytes" in c:
            stats.append(f"peak live allocation size {c['peak_live_bytes']} bytes")
    return ", ".join(stats) + f" — measured {c.get('run', 'in an unrecorded run')}"


def summary(data: Data, langs: list[str], cases: list[str], run: dict) -> str:
    """Osprey time ÷ each language's time: the geometric mean over the programs that
    the language and every Osprey column of `langs` ran, so a row compares like with like."""
    columns = [l for l in langs if l in OSPREY_COLUMNS]
    others = [l for l in langs if l not in columns]
    rows = "".join(_summary_row(data, cases, columns, lang, run) for lang in others)
    return table(caption("Osprey's time ÷ the other language's. Below 1×, Osprey is faster.", run),
                 heads("Compared with", columns, run) + '<th class="num">Programs</th>', rows, compact=True)


def _summary_row(data: Data, cases: list[str], columns: list[str], lang: str, run: dict) -> str:
    shared = [n for n in cases if all(l in vals(data[n], "mean") for l in [*columns, lang])]
    means = [geomean(ratios(data, shared, o, lang, "mean")) for o in columns]
    return (f'<tr><td>{LABEL[lang]}{version_line(lang, run)}</td>'
            + "".join(f'<td class="num col-osprey">{m:.2f}×</td>' for m in means)
            + f'<td class="num">{len(shared)}</td></tr>')


def version_line(lang: str, run: dict) -> str:
    return f'<span class="sd">{html.escape(version_of(lang, run["tools"]))}</span>'


def version_of(lang: str, tools: dict[str, str]) -> str:
    """The version behind a column, e.g. `GCC 13.3.0`, or `d1e52afa` for Osprey."""
    family = lang.split("-")[0]
    if family == "c":
        return f"Clang {tools['Clang']}" if lang == "c-wasm" else tools["C compiler"]
    name = TOOL_COMMANDS[family][0][0]
    return tools[name] if name == LABEL[lang].split(" ")[0] else f"{name} {tools[name]}"


def heads(first: str, langs: list[str], run: dict) -> str:
    return f"<th>{first}</th>" + "".join(
        f'<th class="num{" col-osprey" if l in OSPREY_COLUMNS else ""}">{LABEL[l]}{version_line(l, run)}</th>' for l in langs)


def caption(title: str, run: dict, *extra: str) -> str:
    """What a table shows, then the machine, the exact Osprey commit and the date."""
    commit = run["tools"]["Osprey"]
    link = f'<a href="https://github.com/Nimblesite/osprey/commit/{commit}">{commit}</a>'
    facts = [f"<b>CPU</b> {html.escape(run['cpu'])}", f"<b>OS</b> {html.escape(run['os'])}",
             f"<b>Osprey commit</b> {link}, built with Clang {run['tools']['Clang']}", *extra, f"<b>Run</b> {run['date']}"]
    return f'<p class="bench-caption"><strong>{title}</strong><span>{"</span><span>".join(facts)}</span></p>'


def unlabelled(data: Data, runs: dict[str, dict]) -> str:
    """Why this data cannot go on the page, or an empty string: every figure must come
    from one run that names its CPU, OS, Osprey commit and every language's version."""
    used = {c.get("run") for case in data.values() for c in case.values() if c.get("status") == "ok"}
    if len(used) != 1 or not used <= runs.keys():
        return f"its figures come from {len(used)} runs, and the page compares languages within one"
    run = runs[next(iter(used))]
    tools = run.get("tools", {})
    needed = {name for lang in present_langs(data) for name in tool_names(lang)}
    missing = [k for k in ("cpu", "os", "date") if run.get(k, "unknown") == "unknown"]
    missing += sorted(n for n in needed if "unknown" in tools.get(n, "unknown"))
    return f"the run does not record: {', '.join(missing)}" if missing else ""


def tool_names(lang: str) -> list[str]:
    families = [lang.split("-")[0]] + (["wasm"] if lang.endswith("wasm") else [])
    return [name for f in families for name, _ in TOOL_COMMANDS[f]]


def tables_fragment(data: Data, langs: list[str], cases: list[str], run: dict) -> str:
    """The /benchmarks page's tabs: Osprey against each language, time, memory, WebAssembly.
    The other languages come right after Osprey (ARC), so a phone shows them side by side."""
    native = [l for l in langs if not l.endswith("wasm")]
    wasm = [l for l in langs if l.endswith("wasm")]
    beside_arc = sorted(native, key=lambda l: l in OSPREY_COLUMNS and l != "osprey-arc")
    panels = [("compare", "Compare", summary(data, native, cases, run)),
              ("time", "Time", value_table(data, beside_arc, cases, "mean", milliseconds, caption("Average time in milliseconds. Lower is better.", run), run)),
              ("memory", "Memory", value_table(data, beside_arc, cases, "rss", mebibytes, caption("Peak memory in MiB. Lower is better.", run), run))]
    if wasm:
        extra = f"<b>Wasmtime</b> {run['tools']['Wasmtime']}"
        panels.append(("wasm", "WebAssembly", summary(data, wasm, cases, run) + "\n" + value_table(
            data, wasm, cases, "mean", milliseconds, caption("Average time on WebAssembly in milliseconds. Lower is better.", run, extra), run)))
    return tab_list([(name, label) for name, label, _ in panels]) + "".join(
        f'<div id="panel-{name}" role="tabpanel" aria-labelledby="tab-{name}"{" hidden" if i else ""}>\n{body}\n</div>\n'
        for i, (name, _, body) in enumerate(panels)) + method(run)


def tab_list(tabs: list[tuple[str, str]]) -> str:
    buttons = "".join(
        f'<button type="button" id="tab-{name}" role="tab" aria-controls="panel-{name}" '
        f'aria-selected="{"false" if i else "true"}" tabindex="{-1 if i else 0}">{label}</button>'
        for i, (name, label) in enumerate(tabs))
    return f'<div class="view-tabs" role="tablist" aria-label="Benchmark results">{buttons}</div>\n'


def milliseconds(seconds: float) -> str:
    return f"{seconds * 1000:,.1f}"


def mebibytes(size: float) -> str:
    return f"{size / 1024 ** 2:,.1f}"


SOURCE = "https://github.com/Nimblesite/osprey/tree/main/src/toolchain/benchmarks"


def method(run: dict) -> str:
    """Everything else a reader may ask, closed until they open it."""
    items = [
        "Every language ran in one session on the machine named above each table. Do not compare these times with another machine's.",
        f"Each program must print the right answer. It then runs 3 times to warm up and {html.escape(str(run.get('runs', 'at least 10')))} "
        "times on the clock. Times include starting the program, not compiling it. ± is the standard deviation.",
        "Averages across programs are geometric means, over the programs that every column in the row ran.",
        "Memory is the highest of three runs.",
        "★ marks a program where Osprey is fastest or lightest. Bold marks another language. — means the language has "
        "no such program, or that Osprey's ownership check refused it.",
        "Osprey checks integer overflow. Rust, C and Codon do not here; Rust (checked) does.",
        "C is compiled by GCC or Clang as its column says. Osprey uses Clang, and Rust its own LLVM.",
        "TypeScript times include starting Node.js. WebAssembly times include starting Wasmtime.",
        "Osprey's lists and maps are persistent. C and Rust use arrays and mutable hash tables for the same programs.",
        *([html.escape(run["note"])] if run.get("note") else []),
        f'<a href="{SOURCE}#methodology">Full method</a>, <a href="{SOURCE}/cases">source of every program</a> and '
        f'<a href="{SOURCE}/results/{PAGE_RESULTS}">raw data</a>.',
    ]
    return ("<details class=\"prose-more\"><summary>How this was measured</summary><ul>"
            + "".join(f"<li>{i}</li>" for i in items) + "</ul></details>")


def bake_website_fragment(fragment: str) -> Optional[Path]:
    """Write the report into the website includes so /benchmarks renders it at
    site-build time without the (gitignored) hyperfine exports present."""
    inc = REPO / "src" / "toolchain" / "website" / "src" / "_includes"
    if not inc.exists():
        return None
    path = inc / "benchmarks-tables.html"
    atomic_write(path, "<!-- Generated by src/toolchain/benchmarks/report.py — do not edit. Run `make -C src/toolchain/benchmarks bench-one-machine`. -->\n" + fragment + "\n")
    return path


def measured_peak(cell: Cell) -> str:
    """Human-readable decimal peak RSS, e.g. `2.53 GB` or `2.98 MB`.

    `:.3g` alone rendered a gigabyte-scale peak as `2.53e+03 MB` — technically
    right, unreadable in prose, and this string is baked into the README and the
    published website page. The unit is chosen AFTER rounding: 999,999,999
    bytes rounds to 1000 MB, which `:.3g` renders as `1e+03 MB` again.
    """
    mb = float(cell["rss"]) / 1_000_000
    return f"{mb / 1000:.3g} GB" if float(f"{mb:.3g}") >= 1000 else f"{mb:.3g} MB"


README = REPO / "src" / "toolchain" / "benchmarks" / "README.md"


def update_readme(data: Data, path: Path = README) -> Optional[Path]:
    """Refresh measured prose without making the whole hand-written README generated."""
    start = "> <!-- binarytrees-results:start -->"
    end = "> <!-- binarytrees-results:end -->"
    before, marked, after = path.read_text().partition(start)
    _, found, after = after.partition(end)
    if not marked or not found:
        raise ValueError("benchmarks README is missing binarytrees result markers")
    cells = data.get("binarytrees", {})
    if not {"osprey-arc", "osprey-gc"} <= cells.keys():
        return None  # filtered run: nothing measured for the prose figures
    arc, gc = (measured_peak(cells[lang]) for lang in ("osprey-arc", "osprey-gc"))
    generated = (
        f"{start}\n"
        f"> Current measured peaks: `--memory=arc` **{arc}** and `--memory=gc` **{gc}**.\n"
        f"{end}"
    )
    atomic_write(path, before + generated + after)
    return path


TOOL_COMMANDS: dict[str, list[tuple[str, list[str]]]] = {
    "osprey": [("Osprey", ["git", "-C", str(REPO), "rev-parse", "--short", "HEAD"]),
               ("Clang", [os.environ.get("OSPREY_CC", "clang"), "--version"])],
    "rust": [("Rust", ["rustc", "--version"])],
    "c": [("C compiler", ["cc", "--version"]), ("Clang", ["clang", "--version"])],
    "csharp": [(".NET", ["dotnet", "--version"])],
    "dart": [("Dart", ["dart", "--version"])],
    "typescript": [("Node.js", ["node", "--version"])],
    "codon": [("Codon", ["codon", "--version"])],
    "ocaml": [("OCaml", ["ocamlopt", "-version"])],
    "haskell": [("GHC", ["ghc", "--numeric-version"])],
    "wasm": [("Wasmtime", ["wasmtime", "--version"])],
}


def first_line(command: list[str]) -> str:
    try:
        done = subprocess.run(command, capture_output=True, text=True, timeout=20)
    except (OSError, subprocess.TimeoutExpired):
        return "unknown"
    lines = (done.stdout or done.stderr).strip().splitlines()
    if done.returncode != 0 or not lines:
        return "unknown"
    version = re.search(r"\d+(?:\.\d+)+", lines[0])
    return version.group(0) if version else lines[0].strip()


def c_compiler() -> str:
    """`cc` is GCC on most Linux machines and Clang on a Mac: say which."""
    try:
        banner = subprocess.run(["cc", "--version"], capture_output=True, text=True, timeout=20).stdout
    except (OSError, subprocess.TimeoutExpired):
        banner = ""
    name = "Clang" if "clang" in banner else "GCC" if "Free Software Foundation" in banner else "unknown compiler"
    return f"{name} {first_line(['cc', '--version'])}"


def host() -> tuple[str, str]:
    """This machine's CPU model and operating system, as the OS reports them."""
    if sys.platform == "darwin":
        return (first_line(["sysctl", "-n", "machdep.cpu.brand_string"]),
                f"macOS {first_line(['sw_vers', '-productVersion'])}")
    info = Path("/proc/cpuinfo")
    lines = info.read_text().splitlines() if info.exists() else []
    cpu = next((l.split(":", 1)[1].strip() for l in lines if l.startswith("model name")), "unknown")
    virtual = ", virtual machine" if any(l.startswith("flags") and "hypervisor" in l.split() for l in lines) else ""
    distro = platform.freedesktop_os_release().get("PRETTY_NAME", platform.system())
    return f"{cpu.replace('(R)', '')}, {os.cpu_count()} cores{virtual}", distro


def tool_versions(langs: set[str]) -> dict[str, str]:
    families = {l.split("-")[0] for l in langs} | ({"wasm"} if any(l.endswith("wasm") for l in langs) else set())
    tools = {name: first_line(cmd) for f in TOOL_COMMANDS if f in families for name, cmd in TOOL_COMMANDS[f]}
    if "C compiler" in tools:
        tools["C compiler"] = c_compiler()
    return {**tools, "hyperfine": first_line(["hyperfine", "--version"])}


def record_runs(out: Path, data: Data, run: str, cpu: str, os_name: str) -> dict[str, dict]:
    """The published runs still referenced by a cell, plus this one if it measured anything."""
    path = out / "results.json"
    runs = json.loads(path.read_text()).get("runs", {}) if path.exists() else {}
    measured = {l for case in data.values() for l, c in case.items() if c.get("run") == run}
    if measured:
        optional = {"note": os.environ.get("BENCH_NOTE"), "runs": os.environ.get("BENCH_RUNS")}
        runs[run] = {"date": run.split(" · ")[0], "cpu": cpu, "os": os_name, "tools": tool_versions(measured),
                     **{k: v for k, v in optional.items() if v}}
    used = {c.get("run") for case in data.values() for c in case.values()}
    return {rid: r for rid, r in runs.items() if rid in used}


def publish(data: Data, runs: dict[str, dict]) -> Optional[Path]:
    """Render the page, or refuse data whose machine and versions it could not name."""
    if problem := unlabelled(data, runs):
        raise SystemExit(f"The benchmarks page was not updated: {problem}.")
    return bake_website_fragment(tables_fragment(data, present_langs(data), sorted(data), next(iter(runs.values()))))


def render(out: Path) -> None:
    cpu, os_name = host()
    run = f"{date.today().isoformat()} · {cpu}"
    data = load(out, run)
    langs, cases = present_langs(data), sorted(data)
    runs = record_runs(out, data, run, cpu, os_name)
    atomic_write(out / "results.json", json.dumps({"languages": langs, "runs": runs, "cases": data},
                                                  indent=2, allow_nan=False, ensure_ascii=False))
    baked = publish(data, runs) if out.name == PAGE_RESULTS else None
    readme = update_readme(data) if out.name == "results" else None
    print(f"wrote {out / 'results.json'}" + (f" and the website report {baked}" if baked else "")
          + (f" and refreshed {readme}" if readme else " (README figures unchanged)"))


if __name__ == "__main__":
    render(Path(sys.argv[1]))
