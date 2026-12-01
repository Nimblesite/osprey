#!/usr/bin/env bash
# [FLAVOR-DART-FLUTTER-TEST] Run Bookstore's adaptive widget suites against Flutter Gold.
set -euo pipefail
cd "$(dirname "$0")/../.."
upstream=${1:?Pass the Flutter clone}
revision=${2:?Pass the pinned Flutter revision}
tests=src/osprey/packages/flutter_test/tests
packages=src/osprey/packages
mkdir -p target
project=$(mktemp -d "$PWD/target/flutter-adaptive-reference.XXXXXXXX")
trap 'rm -rf "$project"' EXIT
mkdir -p "$project/test/material" "$project/test/widgets"
cp "$tests/material/"{bottom_navigation_bar,drawer,navigation_rail}_test.dart "$project/test/material/"
cp "$tests/widgets/"{feedback_tester,semantics_tester}.dart "$project/test/widgets/"
cp -R "$packages/adaptive_navigation" "$packages/adaptive_breakpoints" "$project/"
cat > "$project/adaptive_navigation/pubspec_overrides.yaml" <<'EOF'
dependency_overrides:
  adaptive_breakpoints:
    path: ../adaptive_breakpoints
EOF
for file in flutter_test_config _goldens_io _goldens_web; do
    git -C "$upstream" show "$revision:packages/flutter/test/$file.dart" > "$project/test/$file.dart"
done
git -C "$upstream" archive "$revision" packages/flutter_goldens | tar -x -C "$project"
sed '/^resolution: workspace$/d' "$project/packages/flutter_goldens/pubspec.yaml" > "$project/goldens-pubspec.yaml"
mv "$project/goldens-pubspec.yaml" "$project/packages/flutter_goldens/pubspec.yaml"
cat > "$project/pubspec.yaml" <<'EOF'
name: flutter_adaptive_reference
environment:
  sdk: ^3.13.0-0
dev_dependencies:
  flutter:
    sdk: flutter
  flutter_test:
    sdk: flutter
  flutter_goldens:
    path: packages/flutter_goldens
  leak_tracker_flutter_testing: any
  vector_math: any
EOF
cd "$project"
flutter test --reporter expanded test/material
for dependency in adaptive_breakpoints adaptive_navigation; do
    (cd "$dependency" && flutter test --reporter expanded)
done
