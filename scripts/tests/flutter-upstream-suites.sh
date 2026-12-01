#!/usr/bin/env bash
# [FLAVOR-DART-FLUTTER-TEST] Execute each original suite as its own Dart entry point.
set -euo pipefail
cd "$(dirname "$0")/../.."
compiler=${1:?Pass the Osprey executable}
suite=${2:-}
packages=src/osprey/packages
tests=$packages/flutter_test/tests
mkdir -p target
project=$(mktemp -d "$PWD/target/flutter-upstream-suites.XXXXXXXX")
trap 'rm -rf "$project"' EXIT
cp -R "$packages/flutter/src" "$project/flutter"
cp -R "$packages/flutter_test/src" "$project/flutter_test"
cp -R "$tests/material" "$tests/widgets" "$project/"

if [[ -n "$suite" ]]; then
    case "$suite" in material/*_test.dart|widgets/*_test.dart) ;; *) exit 2 ;; esac
    [[ -f "$tests/$suite" && $(dirname "$suite") =~ ^(material|widgets)$ ]] || exit 2
    suites=("$tests/$suite")
else
    suites=("$tests"/material/*_test.dart "$tests"/widgets/*_test.dart)
fi

cd "$project"
if [[ "$compiler" != /* ]]; then compiler="$OLDPWD/$compiler"; fi
sources=$(find flutter flutter_test -name '*.dart' -type f | LC_ALL=C sort | awk '{printf "\"%s\", ", $0}')
status=0
for path in "${suites[@]}"; do
    entry=${path#"$tests/"}
    cat > osprey.toml <<EOF
[project]
name = "flutter-upstream-suite"
entry = "$entry"
source_roots = ["."]
dart_sources = [${sources%\, }]
[modules]
allow_wildcard_imports = true
EOF
    for memory in gc arc; do
        if "$compiler" . --memory="$memory" --run > suite.log 2>&1 &&
            grep -q '^PASS: ' suite.log && ! grep -q '^FAIL: ' suite.log; then
            printf 'PASS %s %s (%s cases)\n' "$memory" "$entry" "$(grep -c '^PASS: ' suite.log)"
        else
            printf 'FAIL %s %s\n' "$memory" "$entry" >&2
            if grep -q '^FAIL: ' suite.log; then
                grep '^FAIL: ' suite.log >&2
            elif [[ ! -s suite.log ]]; then
                printf 'No widget test results were emitted.\n' >&2
            else
                sed -n '1,5p' suite.log >&2
            fi
            status=1
        fi
    done
done
exit "$status"
