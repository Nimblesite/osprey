---
trigger: glob
description: "Apps"
globs: "src/toolchain/targets/**, src/osprey/packages/ferroui/**, src/osprey/examples/**"
paths:
  - "src/toolchain/targets/**"
  - "src/osprey/packages/ferroui/**"
  - "src/osprey/examples/**"
---

# Apps

- **Osprey Native apps live in [Nimblesite/osprey-native](https://github.com/Nimblesite/osprey-native) ([REPO-SPLIT-NATIVE-APPS]):** with their tests and required CI. ❌ a new Native app here; here, only their smoke journeys in `src/toolchain/targets/tests` (`make canaries`)
- **One folder per platform, under `src/toolchain/targets/`:** [`macos`](../../src/toolchain/targets/macos/Makefile), [`windows`](../../src/toolchain/targets/windows/Makefile), [`ios`](../../src/toolchain/targets/ios/Makefile), and `android` (tests only) each have one target per app, with that app's tests in `src/toolchain/targets/<platform>/tests`; host-free suites are in [`tests`](../../src/toolchain/targets/tests/Makefile). The models moved to [osprey-ai](https://github.com/Nimblesite/osprey-ai/blob/main/Makefile) with the AI packages ([REPO-SPLIT]). `make -C src/toolchain/targets/<platform> <app>` builds whatever it needs and opens the app. A recipe two folders need is one private `_target` in `scripts/make/*.mk`, never a copy. ❌ app targets in the root Makefile or the repository root
- **A new app adds its Makefile entries in the same PR, for every platform it runs on:** a target that opens it in `src/toolchain/targets/<platform>/Makefile`, its tests in `src/toolchain/targets/<platform>/tests/Makefile` (`<app>` and `<app>-headless`), and its host-free headless suite in `src/toolchain/targets/tests/Makefile`. A test target runs that one app. ❌ targets that run every app's tests
- **Every app has a working Windows version.** It uses WinUI from the latest Windows App SDK (❌ WPF, WinForms, raw Win32 windows). The GPU-canvas examples run on the WinUI host there
- 🎨 **FerroUI is the preferred GPU-canvas renderer** ([`@osprey/ferroui`](../../src/osprey/packages/ferroui/NOTICE.md), FerroUI's own Osprey bindings, owned here: [FERROUI-RAW]). GPUI is retired: ❌ new GPUI work; move each GPUI app to FerroUI as you touch it ([NATIVE-FERROUI-RETARGET])
- **Sandboxed by default:** on Windows each app is its own MSIX package in an AppContainer (`uap10:TrustLevel="appContainer"`) that declares only the capabilities it uses. An app that cannot be sandboxed says why in its README
- **All apps output structured diagnostic logging as an effect (cross-cutting)** using the standard Osprey package. ❌ Logging to the repo root
- **Automated app tests run headless or with a window.** Both modes take screenshots and compare them with committed goldens. They are part of the required `CI` check
