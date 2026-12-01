#!/usr/bin/env bash
# [FLAVOR-DART-FLUTTER-IMPELLER] Compare an Osprey frame on Metal with stock Flutter.
set -euo pipefail
cd "$(dirname "$0")/../.."
root=$PWD
shared=src/toolchain/targets/tests/impeller
fixture=src/toolchain/targets/ios/tests/impeller
out="$root/target/impeller-ios"
host="$out/impeller_frame"
flutter=${FLUTTER_BIN:-flutter}
device=$(bash scripts/mobile/ios-simulator.sh)
mkdir -p "$out"
if [[ ! -f "$host/ios/Runner.xcodeproj/project.pbxproj" ]]; then
    "$flutter" create --platforms=ios --no-pub --empty --org org.ospreylang --project-name impeller_frame "$host"
fi
mkdir -p "$host/test"
cp "$shared/divider.dart" "$host/lib/divider.dart"
cp "$shared/reference_test.dart" "$host/test/reference_test.dart"
cp "$fixture/presenter.dart" "$host/lib/main.dart"
(
    cd "$host"
    "$flutter" pub get
    rm -f divider.rgba
    "$flutter" test --no-pub test/reference_test.dart
    "$flutter" build ios --debug --simulator --no-pub
)
"${OSPREY_BIN:-target/release/osprey}" build "$shared" --target=ios-sim --memory=arc -o "$out/frame.a"
app="$host/build/ios/iphonesimulator/Runner.app"
lib="$app/Frameworks/libOspreyFrame.dylib"
xcrun --sdk iphonesimulator clang -target arm64-apple-ios18.0-simulator -dynamiclib -Wall -Wextra -Werror \
    -I"$out" "$fixture/forward.c" "$out/frame.a" -install_name @rpath/libOspreyFrame.dylib -o "$lib"
codesign --force --sign - "$lib"
codesign --force --sign - "$app"
bundle_id=$(/usr/libexec/PlistBuddy -c 'Print :CFBundleIdentifier' "$app/Info.plist")
xcrun simctl terminate "$device" "$bundle_id" 2>/dev/null || true
xcrun simctl install "$device" "$app"
xcrun simctl launch "$device" "$bundle_id"
for ((i=0; i<30; i++)); do
    xcrun simctl io "$device" screenshot "$out/device.png" >/dev/null 2>&1
    side=$(magick identify -format '%[fx:floor(min(w,h)/2)]' "$out/device.png")
    magick "$out/device.png" -gravity center -crop "${side}x${side}+0+0" +repage \
        -filter point -resize '32x32!' -depth 8 "RGBA:$out/device.rgba"
    if cmp -s "$out/device.rgba" "$host/divider.rgba"; then
        echo "Impeller Metal: all 1024 sampled iOS pixels match stock Flutter"
        exit 0
    fi
    sleep 1
done
echo "iOS screenshot differs from stock Flutter; see $out/device.png" >&2
exit 1
