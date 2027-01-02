"""The /benchmarks page's tables: one set per machine, which a reader switches between.

Languages are compared on one machine only. Every table names its CPU, OS, Osprey commit and
dates, and every column its language version and the day it was measured. [BENCH-BY-MACHINE]"""
import html
import math
from typing import Callable, Iterable, Optional

from runs import LABEL, ORDER, Cell, Data, by_machine, family, tools_of, waiting_langs

SOURCE = "https://github.com/Nimblesite/osprey/tree/main/src/toolchain/benchmarks"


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
                title: str, machine: dict) -> str:
    """A `.comparison-table` of `key` per case/lang: the fastest of `langs` badged, Osprey wins starred."""
    return table(title, heads("Program", langs, machine), "".join(_row(data[n], n, langs, key, fmt) for n in cases))


def _row(case: dict[str, Cell], name: str, langs: list[str], key: str, fmt: Callable[[float], str]) -> str:
    v = {l: x for l, x in vals(case, key).items() if l in langs}
    best = min(v.values()) if len({family(l) for l in langs}) > 1 and v else None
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


def summary(data: Data, langs: list[str], cases: list[str], machine: dict) -> str:
    """Osprey time ÷ each language's time: the geometric mean over the programs that
    the language and every Osprey column of `langs` ran, so a row compares like with like."""
    columns = [l for l in langs if family(l) == "osprey"]
    others = [l for l in langs if l not in columns]
    rows = "".join(_summary_row(data, cases, columns, lang, machine) for lang in others)
    return table(caption("Osprey's time ÷ the other language's. Below 1×, Osprey is faster.", machine),
                 heads("Compared with", columns, machine) + '<th class="num">Programs</th>', rows, compact=True)


def _summary_row(data: Data, cases: list[str], columns: list[str], lang: str, machine: dict) -> str:
    shared = [n for n in cases if all(l in vals(data[n], "mean") for l in [*columns, lang])]
    means = [geomean(ratios(data, shared, o, lang, "mean")) for o in columns]
    return (f'<tr><td>{LABEL[lang]}{version_line(lang, machine)}</td>'
            + "".join(f'<td class="num col-osprey">{f"{m:.2f}×" if shared else "—"}</td>' for m in means)
            + f'<td class="num">{len(shared)}</td></tr>')


def version_line(lang: str, machine: dict) -> str:
    version = version_of(lang, machine)
    return f'<span class="sd{" none" if "," in version or lang not in machine["columns"] else ""}">{html.escape(version)}</span>'


def version_of(lang: str, machine: dict) -> str:
    """The version behind a column, e.g. `GCC 13.3.0`, or `d1e52afa` for Osprey."""
    if lang not in machine["columns"]:
        return "not measured yet"
    return ", ".join(dict.fromkeys(version_in(run, lang) for run in machine["sources"][lang]))


def version_in(run: dict, lang: str) -> str:
    name = tools_of(lang)[0]
    version = run["tools"][name] + (", busy machine" if run.get("busy") else "")
    return version if name in (LABEL[lang].split(" ")[0], "C compiler") or version.startswith("version") else f"{name} {version}"


def heads(first: str, langs: list[str], machine: dict) -> str:
    return f"<th>{first}</th>" + "".join(
        f'<th class="num{" col-osprey" if family(l) == "osprey" else ""}"{measured_on(l, machine)}>{LABEL[l]}{version_line(l, machine)}</th>'
        for l in langs)


def measured_on(lang: str, machine: dict) -> str:
    run = machine["columns"].get(lang)
    return f' title="Measured {run["date"][:10]} on {html.escape(run["os"])}"' if run else ""


def commit_fact(machine: dict) -> str:
    """The Osprey commits behind a machine's figures, each linked unless nobody else can open it."""
    commits = dict.fromkeys(osprey_commit(run) for l, run in machine["columns"].items() if family(l) == "osprey")
    return f"<b>Osprey commit</b> {'; '.join(commits)}" if commits else "<b>Osprey</b> not measured here"


def osprey_commit(run: dict) -> str:
    commit = run["tools"]["Osprey"]
    link = f'<a href="https://github.com/Nimblesite/osprey/commit/{commit}">{commit}</a>'
    shown = f"{commit} (not in the public repository)" if run.get("unpublished") else link
    return f"{shown}, built with Clang {run['tools']['Clang']}"


def joined(values: Iterable[str]) -> str:
    return html.escape(", ".join(dict.fromkeys(values)))


def dates(machine: dict) -> str:
    """The day, or the first and last day, that the figures of this machine were measured."""
    return " to ".join(sorted({min(days), max(days)})) if (days := [run["date"][:10] for run in machine["runs"]]) else ""


def caption(title: str, machine: dict, *extra: str) -> str:
    """What a table shows, then the machine, the exact Osprey commit and the dates."""
    facts = [f"<b>CPU</b> {html.escape(machine['cpu'])}", f"<b>OS</b> {joined(run['os'] for run in machine['runs'])}",
             commit_fact(machine), *extra, f"<b>Measured</b> {dates(machine)}"]
    return f'<p class="bench-caption"><strong>{title}</strong><span>{"</span><span>".join(facts)}</span></p>'


def compare(data: Data, langs: list[str], machine: dict) -> str:
    """The ratio table, or why this machine has none."""
    osprey = [l for l in langs if family(l) == "osprey"]
    if osprey and len(osprey) < len(langs):
        return summary(data, langs, sorted(data), machine)
    measured = "only Osprey" if osprey else "no Osprey"
    return caption(f"This machine measured {measured}, so there is nothing to compare.", machine)


def figures(title: str, key: str, fmt: Callable[[float], str], data: Data, langs: list[str], machine: dict, *extra: str) -> str:
    """One value table. The other languages come right after Osprey (ARC), so a phone shows them side by side."""
    beside_arc = sorted(langs, key=lambda l: l in ("osprey-gc", "osprey-ownership"))
    cases = [n for n in sorted(data) if any(l in data[n] for l in langs)]
    return value_table(data, beside_arc, cases, key, fmt, caption(title, machine, *extra), machine)


def with_waiting(langs: list[str], waiting: list[str]) -> list[str]:
    """`langs` in page order, with the unmeasured languages too where the machine compares languages."""
    return [l for l in ORDER if l in langs or l in waiting] if len({family(l) for l in langs}) > 1 else langs


def panels(machine: dict, waiting: list[str]) -> dict[str, str]:
    """One machine's share of each tab."""
    data, langs = machine["cases"], list(machine["columns"])
    native, wasm = [l for l in langs if not l.endswith("wasm")], [l for l in langs if l.endswith("wasm")]
    native = with_waiting(native, waiting)
    return {"compare": compare(data, native, machine),
            "time": figures("Average time in milliseconds. Lower is better.", "mean", milliseconds, data, native, machine),
            "memory": figures("Peak memory in MiB. Lower is better.", "rss", mebibytes, data, native, machine),
            "wasm": wasm_panel(machine, wasm)}


def wasm_panel(machine: dict, wasm: list[str]) -> str:
    if not wasm:
        return caption("This machine has no WebAssembly figures.", machine)
    data = machine["cases"]
    ratio = compare(data, wasm, machine) + "\n" if len(wasm) > 1 else ""
    wasmtime = joined(machine["columns"][l]["tools"]["Wasmtime"] for l in wasm)
    return ratio + figures("Average time on WebAssembly in milliseconds. Lower is better.", "mean", milliseconds,
                           data, wasm, machine, f"<b>Wasmtime</b> {wasmtime}")


TABS = {"compare": "Compare", "time": "Time", "memory": "Memory", "wasm": "WebAssembly"}


def page_fragment(runs: dict[str, dict]) -> str:
    """The machine menu, the tabs, and in each tab every machine's tables with all but one machine hidden."""
    machines = by_machine(runs)
    shown = first_shown(machines)
    waiting = waiting_langs(machines)
    parts = {name: panels(machine, waiting) for name, machine in machines.items()}
    body = "".join(
        f'<div id="panel-{tab}" role="tabpanel" aria-labelledby="tab-{tab}"{" hidden" if i else ""}>\n'
        + "\n".join(for_machine(name, shown, parts[name][tab]) for name in machines) + "\n</div>\n"
        for i, tab in enumerate(TABS))
    return ("<!-- Generated by src/toolchain/benchmarks/report.py — do not edit. Run `make -C src/toolchain/benchmarks bench-page`. -->\n"
            + machine_menu(machines, shown) + tab_list(list(TABS.items())) + body + method(machines, shown) + "\n")


def for_machine(name: str, shown: str, body: str, tag: str = "div") -> str:
    return f'<{tag} data-machine="{name}"{"" if name == shown else " hidden"}>{body}</{tag}>'


def first_shown(machines: dict[str, dict]) -> str:
    """The latest measured machine that compares Osprey with other languages over a full set of programs."""
    def size(machine: dict) -> int:
        families = set(map(family, machine["columns"]))
        return sum(map(len, machine["cases"].values())) if "osprey" in families and len(families) > 1 else 0
    largest = max(map(size, machines.values()))
    return next(name for name, machine in machines.items() if size(machine) * 2 >= largest)


def machine_menu(machines: dict[str, dict], shown: str) -> str:
    options = "".join(f'<option value="{name}"{" selected" if name == shown else ""}>{html.escape(menu_label(machine))}</option>'
                      for name, machine in machines.items())
    return f'<p class="bench-machine"><label for="bench-machine">Machine</label><select id="bench-machine">{options}</select></p>\n'


def menu_label(machine: dict) -> str:
    """The CPU and what was measured on it, e.g. `Apple M4 Max: 9 languages, 24 programs`."""
    names = list(dict.fromkeys(LABEL[l].split(" ")[0] for l in machine["columns"]))
    measured = " and ".join(names) if len(names) < 3 else f"{len(names)} languages"
    count = len(machine["cases"])
    return f"{machine['cpu'].replace(' Processor', '')}: {measured}, {count} program{'' if count == 1 else 's'}"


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


def run_details(run: dict) -> str:
    """How one run was timed, and what else it recorded."""
    warmup = f"ran {run['warmup']} times to warm up and " if run.get("warmup") else "ran "
    timed = f"{run['runs']} times" if run.get("runs") else "at least 10 times"
    facts = [f"On {run['date'][:10]}, each program {warmup}{timed} on the clock."]
    if run.get("load"):
        facts.append(f"The machine's load average before it began was {run['load']}.")
    versions = ", ".join(dict.fromkeys(f"{name} {version}".replace("C compiler ", "") for name, version in run["tools"].items()))
    return html.escape(" ".join([*facts, run.get("note", ""), f"Tools: {versions}."]))


def method(machines: dict[str, dict], shown: str) -> str:
    """Everything else a reader may ask, closed until they open it."""
    items = [
        "Every table is one machine. Do not compare times from two machines.",
        "Each language shows its latest full run on that machine, so columns can be from different days. Point at a column's name for its day. "
        "A run made while the machine was busy says so, and shows only where there is no quieter one.",
        "Each program must print the right answer. Times include starting the program, not compiling it. ± is the standard deviation.",
        "Averages across programs are geometric means, over the programs that every column in the row ran.",
        "Memory is the highest of three runs.",
        "★ marks a program where Osprey is fastest or lightest. Bold marks another language. — means this machine has no "
        "figure: the language has no such program, it was not measured, or Osprey's ownership check refused it.",
        "Osprey checks integer overflow, and so do Blood, Rattle and Rust (checked). Rust, C and Codon do not here.",
        "Blood is an early pre-alpha. Rattle is a research preview: it compiles the Rust programs here, without checking any proofs.",
        "C is compiled by GCC or Clang as its column says. Osprey uses Clang, and Rust its own LLVM.",
        "TypeScript times include starting Node.js. WebAssembly times include starting Wasmtime.",
        "Osprey's lists and maps are persistent. C and Rust use arrays and mutable hash tables for the same programs.",
        f'<a href="{SOURCE}#methodology">Full method</a>, <a href="{SOURCE}/cases">source of every program</a> and '
        f'<a href="{SOURCE}/results/runs">every run as JSON</a>.',
    ]
    return ('<details class="prose-more"><summary>How this was measured</summary>'
            + "".join(for_machine(name, shown, run_details(run), "p") for name, machine in machines.items() for run in machine["runs"])
            + "<ul>" + "".join(f"<li>{i}</li>" for i in items) + "</ul></details>")
