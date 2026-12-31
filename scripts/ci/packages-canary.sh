#!/usr/bin/env bash
# The package manager's canary [REPO-SPLIT-CANARY-PACKAGES], run inside a checkout of Nimblesite/osprey-packages: its
# client (GC) and folder-registry server (ARC) build with warnings as errors, then its own `make canary` (fixtures and
# schema, the whole package frontend and the consumer flow against the sample registry), its core suite (GC), its
# registry API suite (ARC), and its web/editor suites (ARC), all against <compiler>. Its last line is
# "<n> checks, 0 failed": one check per test the suites report, so a suite that reports no tests, or any failure, fails.
# Usage: scripts/ci/packages-canary.sh <compiler>
set -euo pipefail
compiler=$1
log=$(mktemp)
trap 'rm -f "$log"' EXIT
{
    make target/osprey-pkg target/osprey-registry _registry-editor-inputs BIN="$compiler"
    make canary BIN="$compiler"
    "$compiler" test src/manager/core/tests --memory=gc
    scripts/packages/sigstore-fixture.sh target/sigstore-fixture >/dev/null
    "$compiler" test src/manager/api/tests --memory=arc
    "$compiler" test src/manager/web --memory=arc
    "$compiler" test src/manager/web/editor/tests --memory=arc
} 2>&1 | tee "$log"
awk -F'[= ]' '
    /^# tests=/ { suites += 1; checks += $3; failed += $7 }
    END {
        if (suites < 7 || failed > 0) { printf "packages-canary: %d suites, %d checks, %d failed\n", suites, checks, failed; exit 1 }
        printf "%d checks, 0 failed\n", checks
    }' "$log"
