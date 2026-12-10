#!/usr/bin/env bash
# Run unmodified Bookstore tests from src/osprey/examples/bookstore/test/ under GC and ARC.
set -euo pipefail
cd "$(dirname "$0")/../.."
compiler=${1:?Pass the Osprey executable}
if [[ "$compiler" != /* ]]; then compiler="$PWD/$compiler"; fi
timeout_command=$(command -v timeout || command -v gtimeout)
suite_timeout=${BOOKSTORE_TEST_TIMEOUT:-90}
bookstore=src/osprey/examples/bookstore
test_pkg=src/osprey/packages/test

mkdir -p target
project=$(mktemp -d "$PWD/target/bookstore-tests.XXXXXXXX")
trap 'rm -rf "$project"' EXIT
mkdir -p "$project/.dart_tool" "$project/lib/src/data" "$project/test" "$project/packages/test/lib/src"
cp "$bookstore"/lib/src/data/*.dart "$project/lib/src/data/"
cp "$bookstore/test/library_test.dart" "$project/test/"
cp "$test_pkg/lib/test.dart" "$project/packages/test/lib/"
cp "$test_pkg/lib/src/predicates.dart" "$project/packages/test/lib/src/"

cat > "$project/.dart_tool/package_config.json" <<'EOF'
{
  "configVersion": 2,
  "packages": [
    {"name": "bookstore", "rootUri": "../", "packageUri": "lib/"},
    {"name": "test", "rootUri": "../packages/test", "packageUri": "lib/"}
  ]
}
EOF

cat > "$project/osprey.toml" <<'EOF'
[project]
name = "bookstore-library-test"
entry = "test/library_test.dart"
source_roots = ["."]
dart_sources = ["lib/src/data/author.dart", "lib/src/data/book.dart", "lib/src/data/library.dart", "packages/test/lib/src/predicates.dart", "packages/test/lib/test.dart", "test/library_test.dart"]
[modules]
allow_wildcard_imports = true
EOF

status=0
for memory in gc arc; do
  code=0
  "$timeout_command" -k 5 "$suite_timeout" "$compiler" "$project" --memory="$memory" --run > "$project/suite.log" 2>&1 || code=$?
  if [[ "$code" -eq 0 ]] && grep -q '^PASS: addBook$' "$project/suite.log" && ! grep -q '^Unhandled exception:' "$project/suite.log"; then
    printf 'PASS %s bookstore/test/library_test.dart (%s cases)\n' "$memory" "$(grep -c '^PASS: ' "$project/suite.log")"
  else
    printf 'FAIL %s bookstore/test/library_test.dart\n' "$memory" >&2
    cat "$project/suite.log" >&2
    status=1
  fi
done
exit "$status"
