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
from report import (PAGE_RESULTS, bake_website_fragment, fmt_time, load, present_langs, publish, ratios, render, summary,
                    tables_fragment, unlabelled, update_readme, value_table, wins)


# One recorded hyperfine timing: mean, spread and range, in seconds.
TIMING = {"mean": 1.0, "stddev": 0.1, "min": 0.9, "max": 1.2}


RUN = {"date": "2026-12-26", "cpu": "Test CPU <1>, 4 cores", "os": "Ubuntu 24.04", "runs": "30",
       "tools": {"Osprey": "0123abc", "Clang": "18.1.3", "Rust": "1.100.1", "Wasmtime": "41.0.0"}}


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
        langs, cases = present_langs(data), sorted(data)
        table = value_table(data, langs, cases, "mean", fmt_time, "", RUN)
        self.assertEqual(table.count("★"), 3)
        self.assertEqual(table.count('class="num best"'), 2)
        native = [l for l in langs if l != "osprey-wasm"]
        text = summary(data, native, cases, RUN)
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

    def one_run(self) -> dict:
        data = self.data()
        for case in data.values():
            for cell in case.values():
                cell["run"] = "r1"
        return data

    def test_every_table_names_its_cpu_os_commit_date_and_language_versions(self) -> None:
        data = self.one_run()
        page = tables_fragment(data, present_langs(data), sorted(data), RUN)
        tables = page.split("<table>")
        self.assertEqual(len(tables) - 1, 5, "compare, time, memory, then two for WebAssembly")
        for before, table in zip(tables, tables[1:]):
            label = before[before.rindex('<p class="bench-caption">'):]
            for fact in ("<b>CPU</b> Test CPU &lt;1&gt;, 4 cores", "<b>OS</b> Ubuntu 24.04", "<b>Run</b> 2026-12-26",
                         '<b>Osprey commit</b> <a href="https://github.com/Nimblesite/osprey/commit/0123abc">0123abc</a>, built with Clang 18.1.3'):
                self.assertIn(fact, label)
            self.assertIn('<span class="sd">0123abc</span></th>', table)
        for table in tables[1:4]:
            self.assertIn('Rust<span class="sd">1.100.1</span>', table)
        self.assertIn("<b>Wasmtime</b> 41.0.0", page)

    def test_other_languages_sit_beside_osprey_arc_and_wasm_has_its_own_tab(self) -> None:
        data = self.one_run()
        page = tables_fragment(data, present_langs(data), sorted(data), RUN)
        native, wasm = page.split('<div id="panel-wasm"')
        time = native.split('<div id="panel-time"')[1]
        heads = re.findall(r"<th[^>]*>([^<]+)", time.split("</thead>")[0])
        self.assertEqual(heads, ["Program", "Osprey (ARC)", "Rust", "Osprey (GC)"])
        self.assertNotIn("Osprey (wasm)<", native)
        self.assertIn("★", wasm.split("<td>wasm_only</td>")[1].split("</tr>")[0], "ranked against WebAssembly alone")
        self.assertIn('class="num best"', native.split("<td>wasm_only</td>")[1].split("</tr>")[0])
        self.assertIn('<details class="prose-more"><summary>How this was measured</summary>', page, "closed until opened")

    def test_the_page_refuses_figures_it_cannot_label(self) -> None:
        data = self.one_run()
        self.assertEqual(unlabelled(data, {"r1": RUN}), "")
        self.assertIn("2 runs", unlabelled({**data, "x": {"rust": {**self.cell(1.0), "run": "r2"}}}, {"r1": RUN, "r2": RUN}))
        self.assertIn("1 runs", unlabelled(self.data(), {}), "an unrecorded run")
        for field in ("cpu", "os", "date"):
            self.assertIn(field, unlabelled(data, {"r1": {**RUN, field: "unknown"}}))
        for tool in ("Osprey", "Clang", "Rust", "Wasmtime"):
            tools = {k: v for k, v in RUN["tools"].items() if k != tool}
            self.assertIn(tool, unlabelled(data, {"r1": {**RUN, "tools": tools}}))
        with patch("report.bake_website_fragment") as bake, self.assertRaisesRegex(SystemExit, "does not record: Rust"):
            publish(data, {"r1": {**RUN, "tools": {**RUN["tools"], "Rust": "unknown"}}})
        bake.assert_not_called()

    def test_the_page_has_one_include_which_names_the_command_that_makes_it(self) -> None:
        self.assertEqual(PAGE_RESULTS, "one-machine")
        with tempfile.TemporaryDirectory() as directory:
            includes = Path(directory) / "src/toolchain/website/src/_includes"
            includes.mkdir(parents=True)
            with patch("report.REPO", Path(directory)):
                path = bake_website_fragment("<p>one</p>")
            self.assertEqual([p.name for p in includes.iterdir()], ["benchmarks-tables.html"])
            self.assertIn("bench-one-machine", path.read_text())
            self.assertIn("<p>one</p>", path.read_text())

    def test_time_cells_show_the_mean_its_deviation_and_a_tooltip_of_every_statistic(self) -> None:
        cell = {"status": "ok", "rss": 10, "mean": 0.1223, "stddev": 0.0012, "min": 0.12,
                "max": 0.13, "median": 0.1219, "run": "2026-11-06 · Apple M4 Max"}
        table = value_table({"fib": {"osprey-arc": cell}}, ["osprey-arc"], ["fib"], "mean", fmt_time, "", RUN)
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
            with patch("report.bake_website_fragment", return_value=None), \
                    patch("report.update_readme", return_value=None), \
                    patch.dict(os.environ, {"BENCH_NOTE": "Idle machine"}):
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
            self.assertEqual(set(published["runs"]), {old["run"], fresh["run"]}, "unreferenced runs are pruned")
            self.assertFalse((out / "results.html").exists())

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
