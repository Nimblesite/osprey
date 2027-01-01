# osprey: flavor=python
"""[BENCH-RELEASE] Adds the benchmark run that each release measured to this checkout,
so the website's /benchmarks page lists it.

Every release carries its own run as a file named benchmarks-<date>-<cpu>.json.
Run: GITHUB_REPOSITORY=OWNER/REPO target/release/osprey scripts/ci/benchmark-runs.py --run --quiet
"""


def show(_handle, kind, text):
    """Passes on what a command says (1 is its output, 2 its errors), so a red job names its cause."""
    if kind < 3 and trim(text) != "":
        print(text)


def status_of(ended: Result[int, str]):
    """Exit code, or -1 for none (accepts both 0.51.2 bare int and Result[int, str])."""
    return unwrap_or(ended, -1)


def run(command):
    match spawnProcess(command, show):
        case Success(value=handle):
            code = status_of(awaitProcess(handle))
            cleanupProcess(handle)
            return code
        case Error:
            return -1


def fetch_script():
    return """set -euo pipefail
repo="${BENCH_REPO:-${GITHUB_REPOSITORY:-}}"
test -n "$repo"
runs=src/toolchain/benchmarks/results/runs
assets=$(gh api --paginate "repos/$repo/releases" \\
  --jq '.[].assets[] | select(.name | test("^benchmarks-[a-z0-9-]+[.]json$")) | "\\(.name) \\(.url)"')
printf '%s\\n' "$assets" | while read -r name url; do
  [ -n "$name" ] || continue
  gh api -H 'Accept: application/octet-stream' "$url" > "$runs/${name#benchmarks-}"
  echo "added ${name#benchmarks-}"
done
make -C src/toolchain/benchmarks bench-page
"""


def report():
    code = run(fetch_script())
    return "benchmark-runs: ok, 0 failed" if code == 0 else "benchmark-runs: fetch or bench-page failed, 1 failed"


print(report())
