#!/usr/bin/env python3
"""Aggregate harness output into the website's benchmark report — generated
MECHANICALLY, never hand-edited.

Reads <out>/raw.jsonl (per case/lang: status + peak RSS), the hyperfine
exports in <out>/hf/<case>.json (per case/lang: timing) and, for a case with no
export on this machine, the timing already published in <out>/results.json,
then writes:

  <out>/results.json — every published cell, the run that measured it, and each
      run's machine and toolchain versions.
  <out>/runs/<date>-<cpu>.json — this run alone, with its CPU, OS, versions, Osprey commit
      and settings. Each run adds a file; none replaces another.
  src/toolchain/website/src/_includes/benchmarks-tables.html — the /benchmarks page's
      tables, one set per machine, from every run that can name all of those.
  src/toolchain/benchmarks/README.md — measured binarytrees figures between generated
      markers, from `results` only.
"""
import json
import os
import platform
import re
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path
from typing import Optional

from merge_results import TIMING, atomic_write, valid_timing
from page import page_fragment
from runs import ORDER, Cell, Data, by_machine, present_langs, read_runs, save_run, tools_of, unlabelled

REPO = Path(__file__).resolve().parent.parent.parent.parent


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


TOOL_COMMANDS: dict[str, list[str]] = {
    "Osprey": ["git", "-C", str(REPO), "rev-parse", "--short", "HEAD"],
    "Clang": [os.environ.get("OSPREY_CC", "clang"), "--version"],
    "Rust": ["rustc", "--version"],
    "C compiler": ["cc", "--version"],
    ".NET": ["dotnet", "--version"],
    "Dart": ["dart", "--version"],
    "Node.js": ["node", "--version"],
    "Codon": ["codon", "--version"],
    "Blood": ["blood", "-V"],
    "Rattle": [str(Path(os.environ.get("RATTLE_HOME", "/opt/rattle")) / "cargo-rattle"), "--version"],
    "OCaml": ["ocamlopt", "-version"],
    "GHC": ["ghc", "--numeric-version"],
    "Wasmtime": ["wasmtime", "--version"],
}


def output(command: list[str]) -> str:
    try:
        done = subprocess.run(command, capture_output=True, text=True, timeout=20)
    except (OSError, subprocess.TimeoutExpired):
        return "unknown"
    lines = (done.stdout or done.stderr).strip().splitlines()
    return lines[0].strip() if done.returncode == 0 and lines else "unknown"


def first_line(command: list[str]) -> str:
    """The version number in a command's first line, with its pre-release name, or that whole line."""
    line = output(command)
    version = re.search(r"\d+(?:\.\d+)+(?:-(?:alpha|beta|preview|rc)[.\d]*)?", line)
    return version.group(0) if version else line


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
        return (f"{output(['sysctl', '-n', 'machdep.cpu.brand_string'])}, {os.cpu_count()} cores",
                f"macOS {first_line(['sw_vers', '-productVersion'])}")
    info = Path("/proc/cpuinfo")
    lines = info.read_text().splitlines() if info.exists() else []
    cpu = next((l.split(":", 1)[1].strip() for l in lines if l.startswith("model name")), "unknown")
    virtual = ", virtual machine" if any(l.startswith("flags") and "hypervisor" in l.split() for l in lines) else ""
    distro = platform.freedesktop_os_release().get("PRETTY_NAME", platform.system())
    return f"{cpu.replace('(R)', '')}, {os.cpu_count()} cores{virtual}", distro


def tool_versions(langs: set[str]) -> dict[str, str]:
    tools = {name: c_compiler() if name == "C compiler" else first_line(TOOL_COMMANDS[name])
             for name in sorted({name for lang in langs for name in tools_of(lang)})}
    return {**tools, "hyperfine": first_line(["hyperfine", "--version"])}


def this_run(started: str, langs: set[str]) -> dict:
    """The machine, tools and settings behind the figures being published now."""
    cpu, os_name = host()
    settings = {"runs": "BENCH_TIMED", "warmup": "BENCH_WARMED", "load": "BENCH_LOAD", "note": "BENCH_NOTE"}
    return {"date": started, "cpu": cpu, "os": os_name, "tools": tool_versions(langs), **({"busy": True} if was_busy() else {}),
            **{field: os.environ[name] for field, name in settings.items() if os.environ.get(name)}}


def was_busy() -> bool:
    """Whether other work ran beside this run. BENCH_QUIET=1 waits until none does, else the load average
    before it began must be under 2. [BENCH-QUIET]"""
    load = re.match(r"\d+(?:[.,]\d+)?", os.environ.get("BENCH_LOAD", ""))
    return os.environ.get("BENCH_QUIET") != "1" and load is not None and float(load[0].replace(",", ".")) >= 2


def recorded_runs(path: Path, data: Data) -> dict[str, dict]:
    """The earlier runs that a figure in `data` still comes from."""
    runs = json.loads(path.read_text()).get("runs", {}) if path.exists() else {}
    used = {c.get("run") for case in data.values() for c in case.values()}
    return {name: run for name, run in runs.items() if name in used}


def measured_by(data: Data, name: str) -> Data:
    """The figures that the run `name` measured itself, without those kept from earlier runs."""
    own = {case: {l: c for l, c in cells.items() if c.get("run") == name} for case, cells in data.items()}
    return {case: cells for case, cells in own.items() if cells}


def bake(folder: Path) -> Optional[Path]:
    """Write every recorded run into the website's includes, so /benchmarks needs no exports."""
    path = REPO / "src/toolchain/website/src/_includes/benchmarks-tables.html"
    runs = read_runs(folder)
    if not by_machine(runs) or not path.parent.exists():
        return None
    atomic_write(path, page_fragment(runs))
    return path


def render(out: Path) -> None:
    started = datetime.now(timezone.utc).strftime("%Y-%m-%d %H:%M:%S UTC")
    name = f"{started} · {host()[0]}"
    data = load(out, name)
    own = measured_by(data, name)
    path = out / "results.json"
    runs = recorded_runs(path, data)
    if own:
        runs[name] = this_run(started, set(present_langs(own)))
    atomic_write(path, json.dumps({"languages": present_langs(data), "runs": runs, "cases": data},
                                  indent=2, allow_nan=False, ensure_ascii=False))
    print(f"wrote {path}")
    if own:
        print(f"recorded this run in {save_run(out / 'runs', name, {**runs[name], 'cases': own})}")
    if out.name == "results":
        print(f"refreshed the page {bake(out / 'runs')} and the README {update_readme(data)}")
    if own and (missing := unlabelled({**runs[name], "cases": own})):
        raise SystemExit(f"This run is not on the benchmarks page, because it does not record: {missing}.")


if __name__ == "__main__":
    if sys.argv[1] == "--page":
        print(bake(REPO / "src/toolchain/benchmarks/results/runs"))
    else:
        render(Path(sys.argv[1]))
