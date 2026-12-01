#!/usr/bin/env bash
# [FLAVOR-DART-FLUTTER-TEST] Execute each original suite as its own Dart entry point.
set -euo pipefail
cd "$(dirname "$0")/../.."
compiler=${1:?Pass the Osprey executable}
suite=${2:-}
timeout_command=$(command -v timeout || command -v gtimeout)
suite_timeout=${FLUTTER_SUITE_TIMEOUT:-90}
packages=src/osprey/packages
tests=$packages/flutter_test/tests
mkdir -p target
project=$(mktemp -d "$PWD/target/flutter-upstream-suites.XXXXXXXX")
trap 'rm -rf "$project"' EXIT
mkdir -p "$project/.dart_tool" "$project/flutter" "$project/flutter_test" "$project/lib"
cp -R "$packages/flutter/lib" "$project/flutter/"
cp -R "$packages/flutter_test/lib" "$project/flutter_test/"
cat > "$project/.dart_tool/package_config.json" <<'EOF'
{
  "configVersion": 2,
  "packages": [
    {"name": "flutter_upstream_suite", "rootUri": "../", "packageUri": "lib/"},
    {"name": "flutter", "rootUri": "../flutter/", "packageUri": "lib/"},
    {"name": "flutter_test", "rootUri": "../flutter_test/", "packageUri": "lib/"}
  ]
}
EOF
cp -R "$tests/material" "$tests/widgets" "$project/lib/"

if [[ -n "$suite" ]]; then
    case "$suite" in material/*_test.dart|widgets/*_test.dart) ;; *) exit 2 ;; esac
    [[ -f "$tests/$suite" && $(dirname "$suite") =~ ^(material|widgets)$ ]] || exit 2
    suites=("$tests/$suite")
else
    suites=("$tests"/material/*_test.dart "$tests"/widgets/*_test.dart)
fi

cd "$project"
if [[ "$compiler" != /* ]]; then compiler="$OLDPWD/$compiler"; fi

collect_relative_sources() {
    local path=$1 uri folder
    case "$visited" in *"|$path|"*) return ;; esac
    visited+="|$path|"
    printf '%s\n' "$path"
    while IFS= read -r uri; do
        folder=$(cd "$(dirname "$path")/$(dirname "$uri")" && pwd -P) || return 1
        case "$folder" in
            "$project/lib"|"$project/lib/"*) ;;
            *) printf 'Relative import escapes the test library: %s\n' "$uri" >&2; return 1 ;;
        esac
        collect_relative_sources "${folder#"$project/"}/$(basename "$uri")" || return 1
    done < <(sed -En "s/^[[:space:]]*(import|export|part)[[:space:]]+['\"]([^:'\"]+)['\"].*/\2/p" "$path")
}

status=0
assertion_failure='^(FAIL: |not ok |# (expect|check .+) failed:)'
for path in "${suites[@]}"; do
    entry=${path#"$tests/"}
    visited=
    if ! relative_sources=$(collect_relative_sources "lib/$entry"); then
        printf 'FAIL %s (relative source resolution)\n' "$entry" >&2
        status=1
        continue
    fi
    sources=$({ find flutter flutter_test -type f -name '*.dart'; printf '%s\n' "$relative_sources"; } |
        LC_ALL=C sort | awk '{printf "\"%s\", ", $0}')
    cat > osprey.toml <<EOF
[project]
name = "flutter-upstream-suite"
entry = "lib/$entry"
source_roots = ["."]
dart_sources = [${sources%\, }]
[modules]
allow_wildcard_imports = true
EOF
    for memory in gc arc; do
        code=0
        "$timeout_command" -k 5 "$suite_timeout" "$compiler" . --memory="$memory" --run > suite.log 2>&1 || code=$?
        if [[ "$code" -eq 0 ]] && grep -q '^PASS: ' suite.log && ! grep -Eq "$assertion_failure" suite.log; then
            printf 'PASS %s %s (%s cases)\n' "$memory" "$entry" "$(grep -c '^PASS: ' suite.log)"
        else
            printf 'FAIL %s %s\n' "$memory" "$entry" >&2
            if [[ "$code" -eq 124 || "$code" -eq 137 ]]; then
                printf 'Suite exceeded %s seconds.\n' "$suite_timeout" >&2
            elif grep -Eq "$assertion_failure" suite.log; then
                grep -E "$assertion_failure" suite.log >&2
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
