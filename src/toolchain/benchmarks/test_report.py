"""report.py's tests: the headline figures, run provenance and the README update."""
import json
import math
import os
import re
import tempfile
import unittest
from unittest.mock import patch
from pathlib import Path
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
from page import fmt_time, page_fragment, ratios, summary, value_table, wins, version_of
from report import bake, load, render, update_readme, was_busy
from runs import by_machine, machine_of, present_langs, read_runs, save_run, unlabelled


# One recorded hyperfine timing: mean, spread and range, in seconds.
TIMING = {"mean": 1.0, "stddev": 0.1, "min": 0.9, "max": 1.2}


RUN = {"date": "2026-12-26", "cpu": "Test CPU <1>, 4 cores", "os": "Ubuntu 24.04", "runs": "30",
       "tools": {"Osprey": "0123abc", "Clang": "18.1.3", "Rust": "1.100.1", "Wasmtime": "41.0.0"}}


class TempDirs:
    """Temporary directories that live until the test ends, so bodies stay flat."""

    def temp_dir(self) -> Path:
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        return Path(directory.name)


class HeadlineTests(unittest.TestCase):
    """Wins count any Osprey backend; ratios read the default backend, GC."""

    @staticmethod
    def cell(mean: float) -> dict:
        return {"status": "ok", "rss": 10, "mean": mean}

    def data(self) -> dict:
        return {
            "arc_wins": {"osprey-arc": self.cell(1.0), "osprey-gc": self.cell(4.0), "rust": self.cell(2.0)},
            "gc_wins": {"osprey-arc": self.cell(9.0), "osprey-gc": self.cell(1.0), "rust": self.cell(2.0)},
            "rust_wins": {"osprey-arc": self.cell(3.0), "osprey-gc": self.cell(4.0), "rust": self.cell(2.0)},
            "tied": {"osprey-gc": self.cell(2.0), "rust": self.cell(2.0)},
            "wasm_only": {"osprey-wasm": self.cell(1.0), "rust": self.cell(2.0)},
        }

    def test_a_win_is_a_strictly_lowest_cell_in_any_osprey_column(self) -> None:
        data = self.data()
        self.assertEqual(wins(data, sorted(data), "mean"), ["arc_wins", "gc_wins", "wasm_only"])

    def test_ratios_divide_each_osprey_column_by_the_language(self) -> None:
        data = self.data()
        self.assertEqual(ratios(data, sorted(data), "osprey-gc", "rust", "mean"), [2.0, 0.5, 2.0, 1.0])
        self.assertEqual(ratios(data, sorted(data), "osprey-arc", "rust", "mean"), [0.5, 4.5, 1.5])

    def test_star_marks_each_osprey_win_and_the_summary_names_them(self) -> None:
        data = self.data()
        langs, cases, machine = present_langs(data), sorted(data), machine_of([{**RUN, "cases": data}])
        table = value_table(data, langs, cases, "mean", fmt_time, "", machine)
        self.assertEqual(table.count("★"), 3)
        self.assertEqual(table.count('class="num best"'), 2)
        native = [l for l in langs if l != "osprey-wasm"]
        text = summary(data, native, cases, machine)
        self.assertNotIn("bench-card", text)
        self.assertIn("is-compact", text, "the relative table sizes to its content")
        for header in ("Compared with", "Osprey (ARC)", "Osprey (GC)", "Programs"):
            self.assertRegex(text, rf"<th[^>]*>{re.escape(header)}<")
        arc, gc = [0.5, 4.5, 1.5], [2.0, 0.5, 2.0]
        cells = "".join(f'<td class="num col-osprey">{math.exp(sum(map(math.log, r)) / 3):.2f}×</td>' for r in (arc, gc))
        self.assertIn(f'<td>Rust<span class="sd">1.100.1</span></td>{cells}<td class="num">3</td>', text,
                      "both columns average the three programs that every column ran, so `tied` is out")
        self.assertNotIn("Osprey (wasm)", text)
        self.assertNotIn("Lowest time", text)

    def one_run(self, **changes: object) -> dict:
        cases = self.data()
        cases["wasm_only"]["rust-wasm"] = self.cell(3.0)
        return {**RUN, "cases": cases, **changes}

    @staticmethod
    def part(page: str, tab: str, machine: str = "test-cpu-1-4-cores") -> str:
        """What one machine shows under one tab."""
        return page.split(f'<div id="panel-{tab}"')[1].split(f'<div data-machine="{machine}"')[1].split("<div data-machine=")[0].split('<div id="panel-')[0]

    def test_every_table_names_its_cpu_os_commit_date_and_language_versions(self) -> None:
        page = page_fragment({"r1": self.one_run()})
        tables = page.split("<table>")
        self.assertEqual(len(tables) - 1, 5, "compare, time, memory, then two for WebAssembly")
        for before, table in zip(tables, tables[1:]):
            label = before[before.rindex('<p class="bench-caption">'):]
            for fact in ("<b>CPU</b> Test CPU &lt;1&gt;, 4 cores", "<b>OS</b> Ubuntu 24.04", "<b>Measured</b> 2026-12-26<",
                         '<b>Osprey commit</b> <a href="https://github.com/Nimblesite/osprey/commit/0123abc">0123abc</a>, built with Clang 18.1.3'):
                self.assertIn(fact, label)
            self.assertIn('<span class="sd">0123abc</span></th>', table)
        for table in tables[1:4]:
            self.assertIn('Rust<span class="sd">1.100.1</span>', table)
        self.assertIn("<b>Wasmtime</b> 41.0.0", page)

    def test_other_languages_sit_beside_osprey_arc_and_wasm_has_its_own_tab(self) -> None:
        page = page_fragment({"r1": self.one_run()})
        time, wasm = self.part(page, "time"), self.part(page, "wasm")
        heads = re.findall(r"<th[^>]*>([^<]+)", time.split("</thead>")[0])
        self.assertEqual(heads, ["Program", "Osprey (ARC)", "Rust", "Blood", "Rattle", "Osprey (GC)"])
        self.assertNotIn("Osprey (wasm)<", time)
        self.assertIn("★", wasm.split("<td>wasm_only</td>")[1].split("</tr>")[0], "ranked against WebAssembly alone")
        self.assertIn('class="num best"', time.split("<td>wasm_only</td>")[1].split("</tr>")[0])
        self.assertIn('<details class="prose-more"><summary>How this was measured</summary>', page, "closed until opened")

    def codon_run(self, **changes: object) -> dict:
        return {"date": "2026-11-05", "cpu": "Apple M4 Max", "os": "macOS 26.7.1", "note": "Built with -release", "runs": "30",
                "tools": {"Codon": "0.20.6"}, "cases": {"fib": {"codon": self.cell(0.777)}}, **changes}

    def test_a_reader_switches_between_machines_and_neither_shows_the_others_figures(self) -> None:
        page = page_fragment({"codon": self.codon_run(date="2026-12-28"), "full": self.one_run()})
        menu = page.split("</select>")[0]
        self.assertEqual(re.findall(r'<option value="([\w-]+)"( selected)?>', menu), [("apple-m4-max", ""), ("test-cpu-1-4-cores", " selected")],
                         "the machine that compares languages shows first")
        self.assertIn("Test CPU &lt;1&gt;, 4 cores: Osprey and Rust, 5 programs</option>", menu)
        self.assertIn("Apple M4 Max: Codon, 1 program</option>", menu)
        for tab in ("compare", "time", "memory", "wasm"):
            for machine, cpu in (("test-cpu-1-4-cores", "Test CPU"), ("apple-m4-max", "Apple M4 Max")):
                part = self.part(page, tab, machine)
                self.assertEqual(part.startswith(" hidden>"), machine == "apple-m4-max", "one machine shows at a time")
                self.assertIn(f"<b>CPU</b> {cpu}", part)
                self.assertEqual("777.0" in part, (tab, machine) == ("time", "apple-m4-max"))
        time = self.part(page, "time", "apple-m4-max")
        self.assertEqual(re.findall(r"<th[^>]*>([^<]+)", time), ["Program", "Codon"])
        self.assertIn("<b>Osprey</b> not measured here", time)
        self.assertNotIn("best", time, "a language alone wins nothing")
        self.assertIn("measured no Osprey, so there is nothing to compare", self.part(page, "compare", "apple-m4-max"))
        self.assertIn("no WebAssembly figures", self.part(page, "wasm", "apple-m4-max"))
        self.assertIn('<p data-machine="apple-m4-max" hidden>On 2026-12-28, each program ran 30 times on the clock. Built with -release', page)
        alone = page_fragment({"r": self.one_run(cases={"fib": {"osprey-arc": self.cell(0.5)}}, unpublished=True)})
        self.assertIn("measured only Osprey, so there is nothing to compare", self.part(alone, "compare"))
        self.assertIn("0123abc (not in the public repository)", self.part(alone, "time"))

    def test_runs_of_one_machine_compare_whatever_their_day_and_each_column_names_its_own(self) -> None:
        osprey = self.codon_run(date="2026-12-11", os="macOS 27.0", tools={"Osprey": "0123abc", "Clang": "23.1.7"},
                                cases={"fib": {"osprey-arc": self.cell(0.5)}})
        page = page_fragment({"osprey": osprey, "codon": self.codon_run()})
        self.assertEqual(page.count("<option"), 1, "one machine, however many days")
        time = self.part(page, "time", "apple-m4-max")
        self.assertIn('title="Measured 2026-12-11 on macOS 27.0">Osprey (ARC)<span class="sd">0123abc</span>', time)
        self.assertIn('title="Measured 2026-11-05 on macOS 26.7.1">Codon<span class="sd">0.20.6</span>', time)
        self.assertIn("<b>OS</b> macOS 27.0, macOS 26.7.1", time)
        self.assertIn("<b>Measured</b> 2026-11-05 to 2026-12-11", time)
        self.assertIn('<td class="num col-osprey">0.64×</td><td class="num">1</td>', self.part(page, "compare", "apple-m4-max"))
        for day in ("2026-12-11", "2026-11-05"):
            self.assertIn(f'<p data-machine="apple-m4-max">On {day}, each program', page)

    def test_a_column_is_its_latest_full_run_and_names_every_version_in_it(self) -> None:
        def codon(date: str, version: str, mean: float, count: int, **extra: object) -> dict:
            return self.codon_run(date=date, tools={"Codon": version}, cases={f"p{n}": {"codon": self.cell(mean)} for n in range(count)}, **extra)
        partial, newer, older = codon("2026-12-03", "3", 0.3, 1), codon("2026-12-02", "2", 0.2, 2), codon("2026-12-01", "1", 0.1, 4)
        busy = codon("2026-12-04", "4", 0.4, 4, busy=True)
        (machine,) = by_machine({"b": busy, "p": partial, "n": newer, "o": older}).values()
        self.assertIs(machine["columns"]["codon"], newer, "half the programs is enough, a quarter is not")
        self.assertEqual({n: c["codon"]["mean"] for n, c in machine["cases"].items()}, {"p0": 0.2, "p1": 0.2, "p2": 0.1, "p3": 0.1},
                         "only a program the column's run lacks comes from another")
        self.assertEqual(machine["runs"], [newer, older], "a run that gives no figure is not listed")
        self.assertEqual(version_of("codon", machine), "2, 1")
        (alone,) = by_machine({"b": busy}).values()
        self.assertEqual(version_of("codon", alone), "4, busy machine", "no quieter run has the language")

    def test_an_osprey_column_is_always_one_commit(self) -> None:
        def osprey(date: str, commit: str, count: int) -> dict:
            return self.codon_run(date=date, tools={"Osprey": commit, "Clang": "23"}, cases={f"p{n}": {"osprey-arc": self.cell(0.5)} for n in range(count)})
        newer, older = osprey("2026-12-02", "bbb", 2), osprey("2026-12-01", "aaa", 4)
        (machine,) = by_machine({"n": newer, "o": older}).values()
        self.assertEqual((machine["runs"], sorted(machine["cases"]), version_of("osprey-arc", machine)), ([newer], ["p0", "p1"], "bbb"))

    def test_a_language_no_run_measured_has_an_empty_column_until_one_does(self) -> None:
        run = self.one_run()
        page = page_fragment({"r1": run})
        for label in ("Blood", "Rattle"):
            self.assertEqual(page.count(f'<th class="num">{label}<span class="sd none">not measured yet</span></th>'), 2, "time, memory")
            self.assertRegex(page, f'<td>{label}<span class="sd none">not measured yet</span></td>(<td class="num col-osprey">—</td>)+<td class="num">0</td>')
        self.assertNotIn("nan", page)
        stars = page.count("★")
        page = page_fragment({"r1": self.measured(self.measured(run, "blood", "Blood"), "rattle", "Rattle")})
        self.assertEqual(page.count("★"), stars, "an empty column takes no star away")
        self.assertNotIn("not measured yet", page)
        self.assertIn('>Blood<span class="sd">9.9.9</span></th>', page)

    @staticmethod
    def measured(run: dict, lang: str, tool: str) -> dict:
        """`run` with a slow figure for `lang` in every program."""
        slow = {"status": "ok", "rss": 10 ** 9, "mean": 999.0, "run": "slow"}
        return {**run, "tools": {**run["tools"], tool: "9.9.9"}, "cases": {n: {**c, lang: slow} for n, c in run["cases"].items()}}

    def test_a_run_that_cannot_be_labelled_stays_off_the_page(self) -> None:
        self.assertEqual(unlabelled(self.one_run()), "")
        for field, value in (("cpu", "unknown, 4 cores"), ("os", "not recorded"), ("date", "unknown")):
            self.assertEqual(unlabelled(self.one_run(**{field: value})), field)
        for tool in ("Osprey", "Clang", "Rust", "Wasmtime"):
            tools = {k: v for k, v in RUN["tools"].items() if k != tool}
            self.assertEqual(unlabelled(self.one_run(tools=tools)), tool)
        with tempfile.TemporaryDirectory() as directory, patch("report.REPO", Path(directory)):
            runs, includes = Path(directory) / "runs", Path(directory) / "src/toolchain/website/src/_includes"
            includes.mkdir(parents=True)
            save_run(runs, "2026-01-01 No CPU", self.one_run(cpu="unknown"))
            self.assertIsNone(bake(runs))
            self.assertEqual(list(includes.iterdir()), [])
            save_run(runs, "2026-01-01 Busy CPU", self.one_run(busy=True))
            self.assertIn(", busy machine</span>", bake(runs).read_text(), "a busy run always says so")
            save_run(runs, "2026-01-02 Good CPU", self.one_run())
            page = bake(runs)
            self.assertEqual([p.name for p in includes.iterdir()], ["benchmarks-tables.html"])
            self.assertIn("bench-page", page.read_text())
            self.assertNotIn("no-cpu", page.read_text())
            self.assertNotIn(", busy machine</span>", page.read_text(), "a quieter run takes its place")

    def test_a_saved_run_is_never_overwritten(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = save_run(Path(directory), "2026-01-02 03:04:05 UTC · CPU @ 2GHz", self.one_run())
            self.assertEqual(path.name, "2026-01-02-03-04-05-utc-cpu-2ghz.json")
            before = path.read_bytes()
            twin = save_run(Path(directory), "2026-01-02 03:04:05 UTC · CPU @ 2GHz", self.one_run(cpu="Other"))
            self.assertEqual((twin.stem, path.read_bytes()), (path.stem + "-2", before))
            save_run(Path(directory), "2026-01-03 CPU", self.one_run())
            self.assertEqual(list(read_runs(Path(directory))), ["2026-01-03-cpu", twin.stem, path.stem], "newest first")

    def test_the_committed_page_shows_every_committed_run(self) -> None:
        bench = Path(__file__).resolve().parent
        runs = read_runs(bench / "results/runs")
        self.assertEqual(len(runs), len(list((bench / "results/runs").glob("*.json"))))
        page = bench.parent / "website/src/_includes/benchmarks-tables.html"
        self.assertEqual(page.read_text(), page_fragment(runs), "run make -C src/toolchain/benchmarks bench-page")

    def test_time_cells_show_the_mean_its_deviation_and_a_tooltip_of_every_statistic(self) -> None:
        cell = {"status": "ok", "rss": 10, "mean": 0.1223, "stddev": 0.0012, "min": 0.12,
                "max": 0.13, "median": 0.1219, "run": "2026-11-06 · Apple M4 Max"}
        data = {"fib": {"osprey-arc": cell, "rust": self.cell(1.0)}}
        table = value_table(data, ["osprey-arc", "rust"], ["fib"], "mean", fmt_time, "", machine_of([{**RUN, "cases": data}]))
        self.assertIn('122.3&nbsp;ms ★<span class="sd">±1.2</span>', table, "the star stays beside its time")
        for fact in ("mean 122.3 ms", "median 121.9 ms", "standard deviation 1.2 ms",
                     "min 120.0 ms", "max 130.0 ms", "2026-11-06 · Apple M4 Max"):
            self.assertIn(fact, table)


class RunProvenanceTests(unittest.TestCase):
    """Every published figure names the machine and toolchains that measured it."""

    def test_a_fresh_export_records_its_run_and_retained_cells_keep_theirs(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory)
            old = {"status": "ok", "rss": 10, **TIMING, "run": "2026-10-05 · Old CPU"}
            (out / "hf").mkdir()
            (out / "raw.jsonl").write_text('{"case":"fib","lang":"osprey-gc","status":"ok","rss":12}\n')
            (out / "results.json").write_text(json.dumps({
                "runs": {"2026-10-05 · Old CPU": {"date": "2026-10-05", "cpu": "Old CPU", "os": "Linux", "tools": {}},
                         "2026-01-01 · Gone": {"date": "2026-01-01", "cpu": "Gone", "os": "Linux", "tools": {}}},
                "cases": {"fib": {"rust": old, "osprey-gc": dict(old)}}}))
            export = {"command": "osprey-gc", "mean": 2.0, "stddev": 0.1, "min": 1.9, "max": 2.2, "median": 1.95}
            (out / "hf/fib.json").write_text(json.dumps({"results": [export]}))
            settings = {"BENCH_NOTE": "Idle machine", "BENCH_TIMED": "30", "BENCH_WARMED": "3", "BENCH_LOAD": "0.1 0.2 0.3"}
            with patch.dict(os.environ, settings), patch("report.first_line", return_value="1.2.3"), \
                    patch("report.host", return_value=("Test CPU", "Test OS")):
                render(out)
            published = json.loads((out / "results.json").read_text())
            fresh = published["cases"]["fib"]["osprey-gc"]
            self.assertEqual(published["cases"]["fib"]["rust"], old)
            self.assertEqual(fresh["median"], 1.95)
            self.assertNotEqual(fresh["run"], old["run"])
            run = published["runs"][fresh["run"]]
            self.assertTrue(run["cpu"] and run["os"] and run["date"])
            self.assertIn("hyperfine", run["tools"])
            self.assertEqual(run["note"], "Idle machine")
            (saved,) = (out / "runs").iterdir()
            record = json.loads(saved.read_text())
            self.assertEqual(record, {**run, "cases": {"fib": {"osprey-gc": fresh}}}, "the run alone, without retained cells")
            self.assertEqual((record["runs"], record["warmup"], record["load"]), ("30", "3", "0.1 0.2 0.3"))
            self.assertEqual(set(published["runs"]), {old["run"], fresh["run"]}, "unreferenced runs are pruned")
            self.assertFalse((out / "results.html").exists())

    def test_a_run_beside_other_work_is_marked_busy(self) -> None:
        for load_average, quiet, busy in (("1.99 9 9", "0", False), ("2.00, 0.1, 0.1", "0", True), ("15,20 1 1", "", True),
                                          ("15.2 1 1", "1", False), ("", "0", False)):
            with patch.dict(os.environ, {"BENCH_LOAD": load_average, "BENCH_QUIET": quiet}):
                self.assertEqual(was_busy(), busy, (load_average, quiet))

    def test_a_retimed_cell_drops_a_median_its_new_export_lacks(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            out = Path(directory)
            (out / "hf").mkdir()
            (out / "raw.jsonl").write_text('{"case":"fib","lang":"rust","status":"ok","rss":10}\n')
            cell = {"status": "ok", "rss": 10, **TIMING, "median": 9.0}
            (out / "results.json").write_text(json.dumps({"cases": {"fib": {"rust": cell}}}))
            (out / "hf/fib.json").write_text(json.dumps({"results": [{"command": "rust", **TIMING}]}))
            self.assertNotIn("median", load(out, "now")["fib"]["rust"])


class UpdateReadmeTests(unittest.TestCase):
    """`update_readme` keeps every quoted binarytrees figure honest; pin it."""

    START = "> <!-- binarytrees-results:start -->"
    END = "> <!-- binarytrees-results:end -->"

    def readme(self, root: Path) -> Path:
        path = root / "README.md"
        path.write_text(f"intro\n{self.START}\n> stale\n{self.END}\noutro\n")
        return path

    def test_measured_peaks_replace_the_marked_line_with_gb_and_mb_units(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = self.readme(Path(directory))
            data = {"binarytrees": {
                "osprey-arc": {"rss": 3_031_040},
                "osprey-gc": {"rss": 999_999_999},
            }}
            self.assertEqual(update_readme(data, path), path)
            self.assertEqual(path.read_text(), (
                f"intro\n{self.START}\n"
                "> Current measured peaks: `--memory=arc` **3.03 MB** and `--memory=gc` **1 GB**.\n"
                f"{self.END}\noutro\n"
            ))

    def test_filtered_run_leaves_the_readme_untouched(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = self.readme(Path(directory))
            before = path.read_text()
            self.assertIsNone(update_readme({"binarytrees": {"osprey-gc": {"rss": 1}}}, path))
            self.assertEqual(path.read_text(), before)

    def test_missing_markers_fail_loudly(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "README.md"
            path.write_text("no markers\n")
            with self.assertRaisesRegex(ValueError, "missing binarytrees result markers"):
                update_readme({}, path)
