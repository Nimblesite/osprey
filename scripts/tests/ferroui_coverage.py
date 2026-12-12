#!/usr/bin/env python3
"""[FERROUI-RAW] Gates @osprey/ferroui's own sources (src/*.osp) at projects.ferroui.ferroui.threshold.

A line counts once, hit by any of the suite's runs (headless and windowed, GC and ARC, on every OS: CI downloads
each OS's reports into its own subdirectory).

    python3 scripts/tests/ferroui_coverage.py <coverage dir> <coverage-thresholds.json>
"""

import json
import pathlib
import sys

SOURCES = "/src/osprey/packages/ferroui/src/"


def merged(reports: list[pathlib.Path]) -> dict[tuple[str, str], bool]:
    lines: dict[tuple[str, str], bool] = {}
    for report in reports:
        for path, body in json.loads(report.read_text(encoding="utf-8"))["files"].items():
            if SOURCES not in path.replace("\\", "/"):
                continue
            name = path.replace("\\", "/").rsplit("/", 1)[1]
            for line, hits in body["lines"].items():
                lines[(name, line)] = lines.get((name, line), False) or hits > 0
    return lines


def main() -> int:
    reports = sorted(pathlib.Path(sys.argv[1]).rglob("*.json"))
    threshold = json.loads(pathlib.Path(sys.argv[2]).read_text())["projects"]["ferroui"]["ferroui"]["threshold"]
    lines = merged(reports)
    if not lines:
        print(f"@osprey/ferroui: no coverage reports in {sys.argv[1]}", file=sys.stderr)
        return 1
    covered = sum(lines.values())
    percent = 100.0 * covered / len(lines)
    print(f"@osprey/ferroui: {percent:.2f}% ({covered}/{len(lines)} lines, {len(reports)} runs), threshold {threshold}%")
    return 0 if percent >= threshold else 1


if __name__ == "__main__":
    sys.exit(main())
