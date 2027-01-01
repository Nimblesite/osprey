#!/usr/bin/env bash
# The package manager's canary [REPO-SPLIT-CANARY-PACKAGES], run by split-canaries.sh, whose functions it calls, inside a
# checkout of Nimblesite/osprey-packages: its client (GC) and folder-registry server (ARC) build with warnings as errors,
# then its own `make canary` (fixtures and schema, the whole package frontend and the consumer flow against the sample
# registry), six projects checked with warnings as errors, its publication scripts, and every suite under GC and ARC with
# zero live objects, all against <compiler>. Its last line is "<n> checks, 0 failed".
# Usage: scripts/ci/packages-canary.sh <compiler>
set -euo pipefail
compiler=$1
log=$(mktemp)
trap 'rm -f "$log"' EXIT
export OSPREY_COMPILER="$compiler" OSPREY_E2E_COMPILER="$compiler" OSPREY_E2E_MEMORY=arc OSPREY_E2E_PORT=$((20000 + RANDOM % 12000))
{
    make target/osprey-pkg target/osprey-registry _registry-editor-inputs BIN="$compiler"
    make canary BIN="$compiler"
    checked "$compiler" src/manager/{api/collect,api/hosted,api/scan,api/tests/live,core/blockers,web/site}
    for script in sha256 publication interruption; do
        python3 "scripts/packages/test-package-$script.py"
        echo "TALLY 1"
    done
    bash scripts/packages/test-registry-scan-once.sh
    echo "TALLY 1"
    scripts/packages/sigstore-fixture.sh target/sigstore-fixture >/dev/null
    for suite in core/tests api/tests web web/editor/tests; do
        "$compiler" test "src/manager/$suite" --memory=gc
        arc_suite "$compiler" "src/manager/$suite"
    done
    # `make canary` ran these three under GC.
    for suite in core/fixture-check cli/tests cli/e2e; do arc_suite "$compiler" "src/manager/$suite"; done
} 2>&1 | tee "$log"
tap_tally packages-canary 14 "$log"
