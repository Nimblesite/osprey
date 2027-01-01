#!/usr/bin/env bash
# The package manager's canary [REPO-SPLIT-CANARY-PACKAGES], run inside a checkout of Nimblesite/osprey-packages: its
# client (GC) and folder-registry server (ARC) build with warnings as errors, then its own `make canary` (fixtures and
# schema, the whole package frontend and the consumer flow against the sample registry), five library packages checked
# with warnings as errors, its core suite (GC and ARC, zero live objects), its registry API suite (ARC), and its
# web/editor suites (ARC and GC), all against <compiler>. Its last line is "<n> checks, 0 failed".
# Usage: scripts/ci/packages-canary.sh <compiler>
set -euo pipefail
compiler=$1
log=$(mktemp)
trap 'rm -f "$log"' EXIT
{
    make target/osprey-pkg target/osprey-registry _registry-editor-inputs BIN="$compiler"
    make canary BIN="$compiler"
    for pkg in src/manager/api/collect src/manager/api/hosted src/manager/api/scan src/manager/core/blockers src/manager/web/site; do
        "$compiler" "$pkg" --check --warnings-as-errors
        echo "PASS packages-check $pkg"
    done
    "$compiler" test src/manager/core/tests --memory=gc
    OSPREY_ARC_DEBUG=1 "$compiler" test src/manager/core/tests --memory=arc
    scripts/packages/sigstore-fixture.sh target/sigstore-fixture >/dev/null
    "$compiler" test src/manager/api/tests --memory=arc
    "$compiler" test src/manager/web --memory=arc
    "$compiler" test src/manager/web --memory=gc
    "$compiler" test src/manager/web/editor/tests --memory=arc
    "$compiler" test src/manager/web/editor/tests --memory=gc
} 2>&1 | tee "$log"
if ! grep -q '^\[osp-arc\] exit: ' "$log" || grep '^\[osp-arc\] exit: ' "$log" | grep -qv ' exit: 0 live objects,'; then
    echo "packages-canary: core ARC suite exited with live objects or no report" >&2
    exit 1
fi
awk -F'[= ]' '
    /^PASS packages-check / { checks += 1; verified += 1 }
    /^# tests=/ { suites += 1; checks += $3; failed += $7 }
    END {
        if (suites < 10 || verified < 5 || failed > 0) { printf "packages-canary: %d suites, %d verified, %d checks, %d failed\n", suites, verified, checks, failed; exit 1 }
        printf "%d checks, 0 failed\n", checks
    }' "$log"
