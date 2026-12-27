"""[COVERAGE-PER-PROJECT] Writes every project's measured formal verification
figures into coverage-thresholds.json, under that project's own node.

The figures come from `proof-coverage-sum --projects`, the same measure the
proof job's `--ratchet` holds, so nothing is computed twice. Each row becomes
`formal_verification.<score>` of its project (`correct_by_construction` or
`ir_to_lean`): how much is proven, the total, the percentage, what they count,
and the proven names. A figure that is no longer measured goes, and so does a
node that held nothing else.

CPython, not the Osprey Python flavor: it rewrites JSON in place keeping every
key's order, which the flavor's JSON support cannot do yet.

Run: make -C src/osprey/examples/proof proof-coverage-record
  or python3 scripts/proof/record-proof-floors.py <figures.json> [coverage-thresholds.json]
"""

import json
import sys

DEFAULT_THRESHOLDS = "coverage-thresholds.json"
FIGURES = "formal_verification"


def percent(basis_points):
    """Hundredths of a percent as the shortest number with two decimals at most."""
    whole, cents = divmod(basis_points, 100)
    return whole if cents == 0 else basis_points / 100


def figure(row):
    """One row as the thresholds file states it."""
    stated = {"proven": row["proven"], "total": row["total"], "percent": percent(row["basis_points"]), "of": row["of"]}
    return {**stated, "names": row["names"]} if row["names"] else stated


def record(thresholds, rows):
    """`thresholds` with exactly the figures of `rows`."""
    projects = thresholds["projects"]
    for group in projects.values():
        for node in group.values():
            node.pop(FIGURES, None)
    for row in rows:
        node = projects.setdefault(row["kind"], {}).setdefault(row["name"], {})
        node.setdefault(FIGURES, {})[row["score"]] = figure(row)
    kept = {kind: {name: node for name, node in group.items() if node} for kind, group in projects.items()}
    return {**thresholds, "projects": {kind: group for kind, group in kept.items() if group}}


def main(argv):
    if len(argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    path = argv[2] if len(argv) == 3 else DEFAULT_THRESHOLDS
    with open(argv[1], encoding="utf-8") as figures:
        rows = json.load(figures)
    with open(path, encoding="utf-8") as current:
        thresholds = json.load(current)
    text = json.dumps(record(thresholds, rows), indent=2, ensure_ascii=False) + "\n"
    with open(path, "w", encoding="utf-8") as out:
        out.write(text)
    print(f"recorded {len(rows)} formal verification figures in {path}")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
