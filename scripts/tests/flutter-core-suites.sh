#!/usr/bin/env bash
# Run unmodified upstream Flutter Material & Widgets tests against @osprey/flutter
# and @osprey/flutter_test under both GC and ARC ([FLAVOR-DART-FLUTTER-TEST]).
set -euo pipefail
cd "$(dirname "$0")/../.."
compiler=${1:?Pass the Osprey executable}
shift || true
if [[ "$compiler" != /* ]]; then compiler="$PWD/$compiler"; fi
timeout_command=$(command -v timeout || command -v gtimeout)
suite_timeout=${FLUTTER_SUITE_TIMEOUT:-90}
packages=src/osprey/packages
tests=$packages/flutter_test/tests

if [[ $# -gt 0 ]]; then
    suites=("$@")
else
    suites=(
        "widgets/center_test.dart"
        "material/divider_test.dart"
    )
fi

mkdir -p target
status=0
for suite in "${suites[@]}"; do
    project=$(mktemp -d "$PWD/target/flutter-core-suite.XXXXXXXX")
    mkdir -p "$project/flutter" "$project/flutter_test" "$project/lib/$(dirname "$suite")"
    cp "$packages"/flutter/src/*.dart "$project/flutter/"
    cp "$packages"/flutter_test/src/*.dart "$project/flutter_test/"
    cp "$tests/$suite" "$project/lib/$suite"
    sources=$(cd "$project" && find flutter flutter_test lib -type f -name '*.dart' | LC_ALL=C sort | awk '{printf "\"%s\", ", $0}')
    cat > "$project/osprey.toml" <<EOF
[project]
name = "flutter-core-suite"
entry = "lib/$suite"
source_roots = ["."]
dart_sources = [${sources%, }]
[modules]
allow_wildcard_imports = true
EOF
    for memory in gc arc; do
        code=0
        "$timeout_command" -k 5 "$suite_timeout" "$compiler" "$project" --memory="$memory" --run > "$project/suite.log" 2>&1 || code=$?
        if [[ "$code" -eq 0 ]] && grep -q '^PASS: ' "$project/suite.log" && ! grep -q '^FAIL: ' "$project/suite.log"; then
            printf 'PASS %s %s (%s cases)\n' "$memory" "$suite" "$(grep -c '^PASS: ' "$project/suite.log")"
        else
            printf 'FAIL %s %s\n' "$memory" "$suite" >&2
            head -n 20 "$project/suite.log" >&2
            status=1
        fi
    done
    rm -rf "$project"
done
exit "$status"
