#!/usr/bin/env bash
# [FLAVOR-DART-FLUTTER-IOS] Build the unchanged Bookstore app and its exact
# vendored dependencies with Osprey, link it into Osprey Native's iOS host and
# launch it on an iPhone simulator. CHECK_ONLY=1 stops after the compiler check.
set -euo pipefail
cd "$(dirname "$0")/../.."
repo=$PWD
project=$repo/target/bookstore-ios
rm -rf "$project"
mkdir -p "$project/.dart_tool"
cp -R src/osprey/examples/bookstore/lib "$project/lib"
cat > "$project/host.dart" <<'DART'
// osprey: namespace=flutter_host
// osprey: module=App
import 'package:flutter/material.dart';
import 'package:bookstore/src/app.dart';

Widget hostedApp() => const Bookstore();
DART
python3 - "$project" <<'PY'
import glob, json, os, sys
project = sys.argv[1]
os.chdir(project)
pk = '../../src/osprey/packages'
pkgs = ['adaptive_navigation', 'adaptive_breakpoints', 'go_router', 'logging', 'collection', 'meta',
        'url_launcher', 'url_launcher_platform_interface', 'plugin_platform_interface', 'window_size']
config = {"configVersion": 2, "packages": [{"name": "bookstore", "rootUri": "../", "packageUri": "lib/"}]
          + [{"name": p, "rootUri": f"../{pk}/{p}", "packageUri": "lib/"} for p in pkgs]}
json.dump(config, open('.dart_tool/package_config.json', 'w'), indent=1)
flutter = [f"{pk}/flutter/src/{f}.dart" for f in
           ['foundation', 'painting', 'widgets', 'rendering', 'material', 'services', 'gestures']]
sources = flutter + sorted(glob.glob('lib/**/*.dart', recursive=True)) + ['host.dart']
# Scope: go_router reaches collection only through its equality classes and
# four Iterable extension members, so the barrel's other libraries stay on
# disk, verbatim, but out of the build.
collection_used = {'collection.dart', 'src/equality.dart', 'src/comparators.dart', 'src/utils.dart',
                   'src/iterable_extensions.dart', 'src/algorithms.dart', 'src/functions.dart'}
for p in pkgs:
    found = sorted(glob.glob(f'{pk}/{p}/lib/**/*.dart', recursive=True))
    if p == 'collection':
        found = [f for f in found if f.split('/lib/', 1)[1] in collection_used]
    sources += found
host = '../../scripts/mobile/flutter_host/main.ospml'
roots = [host, '.', 'lib', f'{pk}/flutter/src', '../../../osprey-native/src/osprey/packages/native/src',
         f'{pk}/graphics/src', f'{pk}/json/src'] + [f'{pk}/{p}/lib' for p in pkgs]
open('osprey.toml', 'w').write(
    '[project]\nname = "bookstore"\nsource_roots = ' + json.dumps(roots)
    + '\ndart_sources = ' + json.dumps(sources)
    + f'\ndefault_namespace = "app"\nentry = "{host}"\n[modules]\nallow_wildcard_imports = true\n')
PY
compiler=${OSPREY_BIN:-$repo/target/debug/osprey}
if [[ "${CHECK_ONLY:-0}" == "1" ]]; then
    exec "$compiler" "$project" --check --no-warnings
fi
OSPREY_FLUTTER_APP=$project OSPREY_IOS_NAME=Bookstore OSPREY_IOS_ID=org.ospreylang.bookstore \
    exec bash scripts/mobile/flutter-ios.sh
