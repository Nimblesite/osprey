#!/usr/bin/env bash
# Builds a Dart-flavor Flutter Osprey app for iOS Simulator, links it into
# Osprey Native's SwiftUI iOS host (OspreyViewHostIOS), installs the bundle
# on an iPhone simulator, and launches it live. [FLAVOR-DART-FLUTTER]
set -euo pipefail

repo=$(cd "$(dirname "$0")/../.." && pwd)
compiler=${OSPREY_BIN:-"$repo/target/debug/osprey"}
if [[ ! -x "$compiler" ]]; then
    compiler="$(cd "$repo/.." && pwd)/osprey/target/debug/osprey"
fi
[[ -x "$compiler" ]] || { echo "Osprey binary not found; set OSPREY_BIN or run make build" >&2; exit 1; }

app=${OSPREY_FLUTTER_APP:-"$repo/src/osprey/examples/flutter_counter"}
case "$app" in /*) ;; *) app="$repo/$app" ;; esac
name=${OSPREY_IOS_NAME:-FlutterCounter}
identifier=${OSPREY_IOS_ID:-org.ospreylang.fluttercounter}
host=${OSPREY_NATIVE_SWIFT_HOST:-"$HOME/.cache/osprey-native/workspace/src/toolchain/hosts/swift"}
[[ -d "$host" ]] || { echo "Osprey Native Swift host not found at $host" >&2; exit 1; }

runtime="$repo/src/toolchain/compiler/runtime"
build="$host/build/ios-sim"
archive="$build/app"
mkdir -p "$archive"

"$compiler" build "$app" --target=ios-sim --memory=arc --quiet --no-warnings \
    -o "$archive/libOspreyApp.a"
cp "$archive/libOspreyApp.h" "$host/Sources/OspreyViewApp/include/libOspreyApp.h"
cp "$runtime/native_bridge.h" "$runtime/native_abi.h" "$host/Sources/OspreyViewApp/include/"

sdk_path="$(xcrun --sdk iphonesimulator --show-sdk-path)"
cd "$host"
export OSPREY_APP_ARCHIVE="$archive"
xcrun swift build --configuration release --triple arm64-apple-ios18.0-simulator \
    --sdk "$sdk_path" --product OspreyViewHostIOS --scratch-path "$build/swift"
binary="$(xcrun swift build --configuration release --triple arm64-apple-ios18.0-simulator \
    --sdk "$sdk_path" --product OspreyViewHostIOS --scratch-path "$build/swift" --show-bin-path)/OspreyViewHostIOS"

bundle="$build/$name.app"
rm -rf "$bundle"
mkdir -p "$bundle"
cp -p "$binary" "$bundle/OspreyViewHostIOS"
cat >"$bundle/Info.plist" <<'PLIST'
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>OspreyViewHostIOS</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleVersion</key><string>1</string>
    <key>CFBundleShortVersionString</key><string>1.0</string>
    <key>MinimumOSVersion</key><string>18.0</string>
    <key>LSRequiresIPhoneOS</key><true/>
    <key>UILaunchScreen</key><dict/>
    <key>UIApplicationSceneManifest</key><dict><key>UIApplicationSupportsMultipleScenes</key><false/></dict>
    <key>UISupportedInterfaceOrientations</key>
    <array>
        <string>UIInterfaceOrientationPortrait</string>
        <string>UIInterfaceOrientationLandscapeLeft</string>
        <string>UIInterfaceOrientationLandscapeRight</string>
    </array>
    <key>UIDeviceFamily</key><array><integer>1</integer><integer>2</integer></array>
</dict>
</plist>
PLIST
plutil -insert CFBundleIdentifier -string "$identifier" "$bundle/Info.plist"
plutil -insert CFBundleName -string "$name" "$bundle/Info.plist"
codesign --force --sign - "$bundle" >/dev/null

device=${OSPREY_IOS_SIMULATOR:-$(xcrun simctl list devices available --json | node -e '
const devices = Object.values(JSON.parse(require("fs").readFileSync(0, "utf8")).devices).flat();
const booted = devices.find((d) => d.state === "Booted" && d.name.toLowerCase().includes("iphone"));
const any = devices.find((d) => d.name.toLowerCase().includes("iphone"));
console.log((booted ?? any)?.udid ?? "");')}
[[ -n "$device" ]] || { echo "No iPhone simulator available" >&2; exit 1; }

xcrun simctl boot "$device" 2>/dev/null || true
xcrun simctl bootstatus "$device" -b >/dev/null
if [[ "${OSPREY_IOS_HEADLESS:-0}" != "1" ]]; then
    if [[ -d /Applications/Xcode.app/Contents/Applications/DeviceHub.app ]]; then
        open /Applications/Xcode.app/Contents/Applications/DeviceHub.app
    elif [[ -d /Applications/Xcode.app/Contents/Developer/Applications/Simulator.app ]]; then
        open /Applications/Xcode.app/Contents/Developer/Applications/Simulator.app
    fi
fi
xcrun simctl terminate "$device" "$identifier" 2>/dev/null || true
xcrun simctl install "$device" "$bundle"
xcrun simctl launch "$device" "$identifier"
echo "Deployed $name ($identifier) to iOS Simulator $device"
