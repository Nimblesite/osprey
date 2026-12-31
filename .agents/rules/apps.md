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

- 🪟 ❌ New Native apps, app targets or Windows hosts here: they live in [their own repositories](../../docs/specs/ecosystem/RepoSplit.md) ([REPO-SPLIT-NATIVE-APPS])
- 🗂 One folder per platform in `src/toolchain/targets/`, smoke journeys in `tests`. ❌ App targets in the root or its Makefile
- ♻ Two folders need a recipe → one private `_target` in `scripts/make/*.mk`
- 🎨 FerroUI, ❌ new GPUI: move each GPUI app as you touch it ([NATIVE-FERROUI-RETARGET])
- 🪵 Every app logs structured diagnostics as an effect, with the standard package. ❌ Logs in the root
- 📸 App tests compare screenshots with committed goldens, headless and windowed, in required CI
