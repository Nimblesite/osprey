"""[PROOF-COVERAGE-PROJECTS] Writes every project's measured formal verification
figures into coverage-thresholds.json, under that project's own node.

The figures come from `proof-coverage-sum --projects`, the same measure the
proof job's `--ratchet` holds, so nothing is computed twice. Each row sets
`formal_verification.<figure>` (`code` or `ir`) to its measured percentage and,
for `ir`, `ir_proved` to the proved symbols; a new emitted-IR program gets a
node. Exempt projects (`formal_verification_exempt`) are never measured.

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


def record(thresholds, rows):
    """`thresholds` with every row's figure written into its project's node."""
    projects = thresholds["projects"]
    for row in rows:
        node = projects.setdefault(row["kind"], {}).setdefault(row["name"], {})
        figures = node.setdefault(FIGURES, {})
        figures[row["figure"]] = percent(row["basis_points"])
        if row["figure"] == "ir":
            figures["ir_proved"] = sorted(row["ir_proved"])
    return thresholds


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
