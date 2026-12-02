#!/usr/bin/env bash
# [FLAVOR-DART-FLUTTER-TEST] Execute each original suite as its own Dart entry point.
set -euo pipefail
cd "$(dirname "$0")/../.."
compiler=${1:?Pass the Osprey executable}
suite=${2:-}
upstream=${3:?Pass the Flutter clone}
revision=${4:?Pass the pinned Flutter revision}
if [[ "$compiler" != /* ]]; then compiler="$PWD/$compiler"; fi
upstream=$(cd "$upstream" && pwd -P)
resolve_packages=$PWD/scripts/tests/flutter-upstream-deps.rb
pub_archives=$PWD/target/flutter-pub-archives
timeout_command=$(command -v timeout || command -v gtimeout)
suite_timeout=${FLUTTER_SUITE_TIMEOUT:-90}
packages=src/osprey/packages
mkdir -p target
project=$(mktemp -d "$PWD/target/flutter-upstream-suites.XXXXXXXX")
trap 'rm -rf "$project"' EXIT
tests=$project/lib
mkdir -p "$project/.dart_tool" "$project/flutter" "$project/flutter_test" "$tests"
cp -R "$packages/flutter/lib" "$project/flutter/"
cp -R "$packages/flutter_test/lib" "$project/flutter_test/"
git -C "$upstream" archive "$revision:packages/flutter/test" | tar -x -C "$tests"

if [[ -n "$suite" ]]; then
    case "$suite" in foundation/*_test.dart|physics/*_test.dart|painting/*_test.dart|rendering/*_test.dart|material/*_test.dart|widgets/*_test.dart) ;; *) exit 2 ;; esac
    [[ -f "$tests/$suite" && "/$suite/" != *"/../"* && "/$suite/" != *"/./"* ]] || exit 2
    suites=("$tests/$suite")
else
    inventory=$(find "$tests/material" "$tests/widgets" -type f -name '*_test.dart' | LC_ALL=C sort)
    [[ -n "$inventory" ]] || exit 2
    suites=()
    while IFS= read -r path; do suites+=("$path"); done <<< "$inventory"
fi

cd "$project"

collect_relative_sources() {
    local path=$1 uri folder
    case "$visited" in *"|$path|"*) return ;; esac
    if [[ ! -f "$path" ]]; then
        printf 'Missing relative Dart source: %s\n' "$path" >&2
        return 1
    fi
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
# The pinned flutter_test/lib/src/test_compat.dart direct-run reporter.
summary='^[0-9]+:[0-9]{2} \+[0-9]+( ~[0-9]+)?( -[0-9]+)?: (All tests passed!|Some tests failed\.|All tests skipped\.)$'
complete='^[0-9]+:[0-9]{2} \+([1-9][0-9]*): All tests passed!$'
for path in "${suites[@]}"; do
    entry=${path#"$tests/"}
    visited=
    if ! relative_sources=$(collect_relative_sources "lib/$entry"); then
        printf 'FAIL %s (relative source resolution)\n' "$entry" >&2
        status=1
        continue
    fi
    if ! package_sources=$(printf '%s\n' "$relative_sources" |
        ruby "$resolve_packages" "$upstream" "$revision" "$pub_archives"); then
        printf 'FAIL %s (pinned package resolution)\n' "$entry" >&2
        status=1
        continue
    fi
    sources=$(printf '%s\n%s\n' "$package_sources" "$relative_sources" |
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
        report=$(grep -E "$summary" suite.log || :)
        if [[ "$code" -eq 0 && "$report" =~ $complete ]]; then
            printf 'PASS %s %s (%s cases)\n' "$memory" "$entry" "${BASH_REMATCH[1]}"
        else
            printf 'FAIL %s %s\n' "$memory" "$entry" >&2
            if [[ "$code" -eq 124 || "$code" -eq 137 ]]; then
                printf 'Suite exceeded %s seconds.\n' "$suite_timeout" >&2
            elif [[ -n "$report" ]]; then
                printf '%s\n' "$report" >&2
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
