#!/usr/bin/env bash
# The package manager's canary [REPO-SPLIT-CANARY-PACKAGES], run inside a checkout of Nimblesite/osprey-packages: its
# client (GC) and folder-registry server (ARC) build with warnings as errors, then its own `make canary` (fixtures and
# schema, the whole package frontend and the consumer flow against the sample registry) and its registry API suite
# under ARC, all against <compiler>. Its last line is "<n> checks, 0 failed": one check per test the suites report,
# so a suite that reports no tests, or any failure, fails here.
# Usage: scripts/ci/packages-canary.sh <compiler>
set -euo pipefail
compiler=$1
log=$(mktemp)
trap 'rm -f "$log"' EXIT
{
    make target/osprey-pkg target/osprey-registry BIN="$compiler"
    make canary BIN="$compiler"
    scripts/packages/sigstore-fixture.sh target/sigstore-fixture >/dev/null
    "$compiler" test src/manager/api/tests --memory=arc
} 2>&1 | tee "$log"
awk -F'[= ]' '
    /^# tests=/ { suites += 1; checks += $3; failed += $7 }
    END {
        if (suites < 4 || failed > 0) { printf "packages-canary: %d suites, %d checks, %d failed\n", suites, checks, failed; exit 1 }
        printf "%d checks, 0 failed\n", checks
    }' "$log"
