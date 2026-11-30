# Real application captures

| Website asset | Source |
| --- | --- |
| windows-flock.png | [Osprey Native](https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples/gpui/flock) `goldens/windows/100/1-flying.png` |
| macos-agent.png | src/osprey/examples/agent/goldens/macos-26/01-ready.png |
| macos-synth.png | Fresh window-only capture of Prism Synth.app, 3 November 2026 |
| prism-mix-bus.webp | Step 13 of the daw video journey (target/daw-video/steps/13-glow-send.png), 21 November 2026; 1400 wide |
| web-bank.png | Chromium capture, 1440 × 960, of Talon Bank's Osprey Native app in the web host against a fresh local server, 21 November 2026 |
| web-bank-phone.png | The same session at 390 × 844 |
| talon-mac.webp | The same app in the SwiftUI host on macOS (dark appearance), 21 November 2026; 1400 wide |

PNGs preserve their source captures. Windows images come from WinUI self-tests with fixture data. The page reuses mobile simulator/emulator captures documented in ../mobile/README.md, the macOS Casting tutorial capture and the VS Code package guide capture. Captions identify the actual platform; these images do not establish support for other applications or hosts.

The web-bank-move, web-bank-security and web-bank-activity captures come from the same Chromium session as web-bank, each after choosing its tab. No mutation form was submitted.

`android-casting.png` is the native emulator capture from `src/osprey/examples/casting/build/android-test/imported.png`, after the verified MP3 import journey. `ios-casting.png` is the non-failure `casting-ios-ready` XCTest attachment from `Test-Casting-2026.11.03_19-30-33-+1100.xcresult`. The UI journeys do not establish full mobile playback integration; the showcase links the delivery checklist beside these captures.
