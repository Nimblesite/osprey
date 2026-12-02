I have everything I need. Here is the review.

# Read-only review: ospreylang website docs for the split-out products

**Scope reviewed:** `src/toolchain/website/src/docs/**`, `src/blog/**`, `src/_data/*`, `_includes/*`, `src/index.html`, `src/status.md`, `src/about.html`, `src/credits.md`, `lib/videos.mjs`, and the Playwright tests that pin current behaviour.

**Baseline used for "exists in ospreylang":** branch `native-split` at `d2d8cf700` (14 commits ahead of `origin/main`). On this branch `src/osprey/packages/native`, `ferroui`, `manager`, `synth`, `src/toolchain/hosts/{gpui,winui,swift,android,web}` and `src/toolchain/osprey-native-website` are gone. The example apps (`src/osprey/examples/{agent,mobile,macos,ios,talon,gpui,casting,storage}`) and their `make` targets are **still in ospreylang** on this branch, so links to them resolve. External links were checked with live HTTP requests.

**State of the three product sites (live check):**
- Native: `/docs/`, `/docs/first-app/`, `/docs/bridge/`, `/docs/testing-and-accessibility/`, plus a blog. Its home page already plays the `agent-native`, `prism-daw` and `ui-testing-by-label` films.
- Perception: brands itself **"Perception Studio"**; has `/learn/proofs/` and `/blog/proven-dsp/`. It never uses the name "Prism" (0 mentions), nor "Orchestra".
- Packages: `/guide/` (with an "In VS Code" section), `/publishers/`, `/publishing/`, `/release/`.

---

## A. Osprey Native

### Already pointer pages — keep

| File:line | What it says | Verdict |
|---|---|---|
| `src/docs/osprey-native.md:1-17` | 3 short paragraphs, links to the site and repo | **keep** |
| `src/docs/perception.md:1-15` | same shape | **keep** |
| `src/docs/package-manager.md:1-15` | same shape | **keep** (line 9 is two sentences of product behaviour that could be trimmed to one) |

One inconsistency: `src/docs/index.md:41` describes Native as "drawn by SwiftUI, VS Code or GPU hosts", while `osprey-native.md:4,9` says "SwiftUI, WinUI, Android widgets, GPUI or the browser". Align the docs-home blurb with the pointer.

### Osprey Native guides still on ospreylang — delete (move to the Native site)

The pointer page (`osprey-native.md:11`) already claims "Its guides, the first-app tutorial, the bridge walkthrough and the videos are on the Osprey Native website". These pages contradict that claim and are product documentation.

| File:line | What it says | Verdict |
|---|---|---|
| `src/docs/web-apps.md:1-187` | "Build a web app with WebAssembly and Osprey Native": Talon Bank run instructions (`make -C src/toolchain/targets/web bank`, lines 22-36), host table (38-50), store/update/screens walkthrough, test commands (160-163), source tour | **delete** — or shrink to a 3-sentence page pointing at the Native site |
| `src/docs/mobile-apps.md:1-154` | "Building native iOS and Android apps": Issue Inbox, "How the native boundary works" (55-68), "Run on iOS" (70-92), "Run on Android" (94-110), "Compile the library directly" (112-123) | **delete** / shrink to pointer. Lines 125-152 (target checks and limits) are compiler contract and duplicate `/status.md` — drop |
| `src/docs/mac-and-iphone-apps.md:1-185` | Ten-step Osprey Storage tutorial with SwiftUI host code, `Native::node/field/event` (137-162), "The shared SwiftUI renderer" (151) | **delete** / shrink to pointer. This is a Native bridge walkthrough; the Native site has `/docs/bridge/` |
| `src/docs/tutorials/rust-ui-framework-without-rust.md:1-36` | GPUI tutorial watch page; `make -C src/toolchain/targets/macos painting` | **delete** (GPUI host is Native's) |
| `src/docs/tutorials/ui-testing-by-label.md:1-34` | `@osprey/native` accessibility tree + `@osprey/uitest` watch page | **delete** — the Native site has `/docs/testing-and-accessibility/` and plays this film on its home page |
| `src/docs/tutorials/swift-interop.md:1-61` | Swift interop watch page for Osprey Storage | **delete** / shrink. Its only language content is "exports become a C header" which is already in `/spec/0038-iostarget/` |

Decided: the Osprey Native apps (`examples/casting`, `agent`, `tally`, `storage`, `mobile` and Talon's `app`) moved to Osprey Native, which lays them back here for the canaries. Talon's server stays as the compiler's test fixture, and `examples/ios` and the `examples/graphics` Mac hosts stay because they demonstrate the compiler's own `--target=ios` and `--target=macos`. The Mac storage browser (`examples/macos`) was deleted: it rendered through Issue Inbox's Swift renderer, which Osprey Native no longer has.

### The Osprey Agent watch page — delete

| File:line | What it says | Verdict |
|---|---|---|
| `src/docs/osprey-native.md:15` | "watch Osprey Agent fix failing tests (/docs/osprey-native/agent/)" | remove the sentence once the page goes |
| `src/docs/osprey-native-agent.md:1-29` | Watch page for the `agent-native` film; `make -C src/toolchain/targets/macos agent PROJECT=…`; link to `examples/agent` | **delete**. It is a Native (SwiftUI) film under the Native path, with a Native build command. The Native site's home page already plays `osprey-agent-native.mp4`. This is the "other page or watch page left behind" that `tests/navigation.spec.js:58-59` says must not exist for Perception and Packages — the same rule was not applied to Native |
| `src/_data/videos.json:423-443` | `agent-native` film entry (tags "Osprey Native", "SwiftUI") | **delete** with its mp4/poster/vtt/thumbnail (≈12.7 MB) |
| `src/_data/videos.json:489-511` | `prism-daw` film entry, "Prism: a daw whose every voice is Osprey synthesis", tags FerroUI | **delete** — Perception's product film; the Native home page also hosts a copy |
| `src/_data/videos.json:444-465` | `light-orchestra` entry, "Light Orchestra: play your Mac from your phone", tag "Pocket Orchestra" | **delete**. It is **referenced by no page** (orphan entry), it is still emitted in the video sitemap and JSON-LD, and Light Orchestra is now Perception's (commit `d2d8cf700`). Neither product site hosts it yet, so tell Perception |
| `src/_data/videos.json:401-422` | `rust-ui-framework-without-rust` entry, "GPUI apps in Osprey" | **delete** with its tutorial page (≈53 MB) |
| `src/_data/videos.json:380-400` | `ui-testing-by-label` entry, "how @osprey/native builds the accessibility tree" | **delete** with its tutorial page (≈69 MB) |

`tests/videos.spec.js:16,126,133,338` pin the current behaviour (`intros` must contain `agent-native`; the pointer must link to `/docs/osprey-native/agent/`). They will need updating.

### Blog posts that are Native product documentation

Blog posts are dated records, so the default is to leave them, but three are product docs with instructions that no longer run in ospreylang.

| File:line | What it says | Verdict |
|---|---|---|
| `src/blog/2026-10-27-gpui-desktop-apps-with-osprey-native.md:89-98` | "Try it": `make -C src/toolchain/targets/macos flock/painting`, `make _gpui-test` | **keep** as a dated post, but add one line at the top: "Osprey Native's GPUI host now lives in its own repository; see the Osprey Native website." Targets still exist on this branch, so not broken |
| same file `:100` | links to `docs/plans/0037-osprey-native.md` | **keep** (exists at HEAD) — but note this plan is Native's and should probably move with it |
| `src/blog/2026-11-01-rust-ui-framework-without-rust.md:77-89` | "Try it" with `make build && make _runtime_macos`, then "The format is defined in the UI machines spec" | **keep**; same one-line note |
| `src/blog/2026-11-01-accessibility-tree-ai-agents-ui-testing.md:1-104` | Full write-up of `@osprey/native`'s accessibility tree, GPUI host AccessKit mapping, "What is not done yet" | **shrink to a pointer**: this is the long-form version of the Native site's "Accessibilitymaxxing" post and `/docs/testing-and-accessibility/`. Replace body with a 3-sentence summary and those two links |
| `src/blog/2026-11-01-chromecast-from-mac-to-tv.md:7` | tags `osprey-native`, `gpui` | **keep** (effects/Chromecast content that only mentions the host) |
| `src/blog/2026-11-03-osprey-agent-and-pydantic-ai-port.md:41` | "Its interface is drawn by Osprey Native (/docs/osprey-native/)" | **keep** (Python-flavor port content that mentions the product) |
| `src/docs/tutorials/chromecast-from-mac.md:26-27` | `make -C src/toolchain/targets/macos casting` | **removed**: casting moved to Osprey Native; the tutorial runs its tests from a Native checkout |

### Pages that only mention Native — keep

- `src/docs/algebraic-effects.md:453-454` — "Talon Bank uses handlers…", "Issue Inbox turns application requests into commands". **keep**, but the deep links `/docs/web-apps/#requests-are-capabilities` and `/docs/mobile-apps/#application-effects` will 404 if those pages go; re-point to the Native site or drop the anchors.
- `src/docs/python/for-ai.md:67` — screenshot of Osprey Agent's SwiftUI window as an illustration. **keep**.
- `src/docs/reactive-signals.md:54` — screenshot captioned "Prism Synth patch editor". **keep**, but rename the caption to "Perception" (the product no longer uses "Prism").
- `src/docs/proofs/formal-verification.md:104-106,144` — Perception's audio proofs as evidence for Osprey's proof kernel, with links into `Nimblesite/perception`. **keep** (all four links return 200).
- `src/status.md:69-75` — compiler target table and the Issue Inbox validation record. **keep** (compiler contract).
- `src/docs/installation.md:27` — "bundles … the package manager, the local package registry". **keep**: `vscode-extension/package.json:177,822` still ships "Manage Packages" with a bundled `osprey-pkg`.
- `src/index.html:42-55` — homepage "Osprey Native. Truly native apps on every platform" showcase with the `@osprey/native` comparison paragraph. **keep**, but it is marketing for the product: one sentence plus "Explore Osprey Native" is enough; drop the "Issue Inbox source" link (line 53) if the mobile guide goes.

### Broken — Native

| File:line | What it says | Verdict |
|---|---|---|
| `src/docs/web-apps.md:138` | `node src/toolchain/hosts/web/scripts/build.mjs --app …` | **broken** — `src/toolchain/hosts/web` is not in ospreylang on this branch (line 185 of the same page already points the host at the Native repo) |
| `src/_data/credits.mjs:268,270` | "GPUI host" row → `${REPO}/tree/main/src/toolchain/hosts/gpui`; `basis: src/toolchain/hosts/gpui/README.md` | **broken** — emitted as a link on `/credits/`; neither path exists at HEAD |
| `src/_data/credits.mjs:72-76` + `:196` | `PACKAGES.native` → `packageLink("native")` = `…/osprey/tree/main/src/osprey/packages/native` | **broken** — `license-audit.json` still lists `native` (0 tracked files at HEAD), so `/credits/` will link to a 404. Remove `native` from the audit and from `PACKAGES` |
| `src/_data/credits.mjs:121-125` | `PACKAGES.synth` ("Osprey (synthesis)") | **delete** — dead entry; `synth` is not in `license-audit.json` |

---

## B. Perception

| File:line | What it says | Verdict |
|---|---|---|
| `src/blog/2026-11-24-synth-prism-proven-dsp.md:18-38` | "`@osprey/synth` is a modular synthesis library… The library includes: …" and "Prism is the working title for the DAW" | **shrink to a pointer**. Sections "## @osprey/synth" and "## Prism" are product docs. The proof sections (40-87) are Osprey proof-kernel content worth keeping |
| same file `:93` | "browse the synth package source (…/osprey/tree/main/src/osprey/packages/synth)" | **broken** — 404 on both this branch and `main` |
| same file `:76` | "synthesis specification (…/perception/blob/main/docs/specs/synth/Synth.md)" | **broken** — 404. The file that lists the theorems (contains `panEqualPower`) is `docs/specs/synth/dsp.md` |
| `src/docs/index.md:49` | capture caption "Prism, the DAW written in Osprey, on its Mix page" under "Build applications" | **keep** the image, but caption it "Perception". `tests/navigation.spec.js:226-236` pins this image under "Build applications" |
| `src/docs/proofs/formal-verification.md:106` | caption already says "Perception Mix page" | **keep** |
| `src/_data/videos.json:444-465` | `light-orchestra` ("Pocket Orchestra") | **delete** — see A |

---

## C. Packages

| File:line | What it says | Verdict |
|---|---|---|
| `src/docs/index.md:58` | "Package specification" → `osprey-packages/blob/main/docs/specs/ecosystem/0029-PackageManagement.md` | **broken** — 404. Correct path: `docs/specs/ecosystem/PackageManagement.md`. **keep** the row, fix the link, or drop the row (the pointer page already says specs live there) |
| `src/blog/2026-07-25-semver-is-all-lies-please-stop.md:88` | "Osprey package-manager plan (…/docs/plans/0020-package-manager.md) and package specification (…/0029-PackageManagement.md)" | **broken** — both 404. Correct: `docs/plans/package-manager.md`, `docs/specs/ecosystem/PackageManagement.md` |
| `src/blog/2026-10-25-python-packages-osprey-uv.md:75-100` | "Try the folder registry today": `./target/release/osprey build src/osprey/packages/manager/cli`, `make -C src/osprey/packages registry-serve`, `…/manager/e2e/consumer` (lines 83, 90-93) | **shrink to a pointer** — every path is gone from ospreylang. Replace with "The registry and client are documented on the Osprey Packages website" |
| same file `:116-120` | "The dedicated package website is planned…" | **delete** — it exists |
| same file `:122` | "folder-registry quick start (/docs/package-manager/)" | **keep** the link, reword to "package guide" (the page no longer has a quick start) |
| `src/docs/algebraic-effects.md:22` | link text `packages/manager/core/host/host.osp` → `https://nimblesite.github.io/osprey-packages/` | **keep** (language content) but the link promises a file and lands on the home page. Point at `…/osprey-packages/blob/main/src/manager/core/host/host.osp` (200) |
| `src/docs/algebraic-effects.md:26,116,230` | comments cite `src/osprey/packages/manager/...` and `osprey test src/osprey/packages/manager/cli/tests` | **keep**, but these ospreylang paths no longer exist; reword to "the package manager's `host.osp`" / "in an osprey-packages checkout" |
| `src/status.md:93` | "The package manager runs a folder registry, dependency resolution, verified fetching, locked builds… crash-safe activation remains blocked…" | **shrink to a pointer**: "Package management is documented and statused on the Osprey Packages website." |
| `src/_data/videos.json:52-72` | `package-manager` film "Add and remove Osprey packages in VS Code" | **keep** — it demos the VS Code extension, which is ospreylang's (`src/osprey/packages/vscode`) |
| `src/playground/index.md:575-680` | "the package manager's install" as the three-flavor effects example | **keep** (language content) |
| `src/docs/python/for-ai.md:79` | "configured through the package client (/docs/package-manager/)" | **keep** |
| `src/docs/packages/json/**`, `navigation.json:171` | `@osprey/json` API generated by the compiler | **keep** — `src/osprey/packages/json` is still in ospreylang |

---

## D. Navigation, data and tests

| File:line | What it says | Verdict |
|---|---|---|
| `src/_data/navigation.json:121` | "Osprey Native" → `/docs/osprey-native/` | **keep** |
| `:125,129,133` | "Web apps", "iOS and Android apps", "Mac and iPhone apps" | **delete** with the pages (or keep one "Example apps" link if the examples stay in ospreylang) |
| `:91` | "Osprey and Swift (video)" → `/docs/tutorials/swift-interop/` | **delete** with the page |
| `:155-160` | "Perception" section, one item | **keep** |
| `:164-173` | "Packages" section: "Osprey Packages", "@osprey/json API" | **keep** |
| `:277` | footer "Osprey Packages" | **keep** |
| `:281,285` | footer "Web Apps Guide", "Mobile Apps Guide" | **delete** with the pages |
| `src/docs/index.md:42-44` | links to the three Native guides | **delete** with the pages; fold into line 41 |
| `src/docs/index.md:26` | "Osprey and Swift interop on the Mac and iPhone" → `/docs/tutorials/swift-interop/` | **delete**; `tests/videos.spec.js:350` pins it |
| `src/docs/tutorials/index.md:4,30` | description names "GPUI apps, Swift interop, UI testing by label"; line 30 links the three guides | **keep**, edit the list |
| `src/index.html:24` | platform links "WebAssembly / iOS / Android" → `/docs/mobile-apps/#run-on-ios`, `#run-on-android`, `/docs/web-apps/` | re-point to `/docs/osprey-native/` or `https://nimblesite.github.io/osprey-native/` |
| `src/_data/mobile.json:38-55` | `casting` array | **delete** — unused (no page reads `mobile.casting`) |
| `src/assets/images/native/README.md:7-8` | provenance of `macos-synth.png` ("Prism Synth.app") and `prism-mix-bus.webp` ("the daw video journey") | **keep**, but the provenance paths (`target/daw-video/steps/…`) are Perception's; the images stay because `docs/index.md`, `reactive-signals.md` and `formal-verification.md` use them |
| `src/docs/osprey-native-agent.md` + `tests/videos.spec.js:16,126,133,338`, `tests/helpers.js:35-37,39`, `tests/navigation.spec.js:10,107`, `tests/interactions.spec.js:317` | tests that open the pages slated for deletion | update alongside the removals |

Not in scope but noticed: the **Native site itself** links to `Nimblesite/osprey/tree/main/src/osprey/packages/native` and `…/uitest` from its home and docs pages; the first is dead once this branch lands. The generated `src/spec/**` had no broken ospreylang links.

---

## Proposed final shape

### `/docs/osprey-native/` — "Osprey Native" (exists; drop line 15)
> Osprey Native is Osprey's application framework. One Osprey app keeps its state in one store, describes its screens with typed components, and each host draws them with the platform's own controls: SwiftUI on macOS and iOS, WinUI on Windows, Android widgets, GPUI on the desktop, and the browser.
>
> Osprey Native lives in its own repository. Its guides, the first-app tutorial, the bridge walkthrough and the videos are on the Osprey Native website.
>
> **[Go to the Osprey Native website →](https://nimblesite.github.io/osprey-native/)** · [First app](https://nimblesite.github.io/osprey-native/docs/first-app/) · [The shared-memory bridge](https://nimblesite.github.io/osprey-native/docs/bridge/) · [Testing and accessibility](https://nimblesite.github.io/osprey-native/docs/testing-and-accessibility/)
>
> The source is at [Nimblesite/osprey-native](https://github.com/Nimblesite/osprey-native).

### `/docs/perception/` — "Perception" (exists; one link to add)
> Perception is a music studio (DAW) written in Osprey. It patches synth voices, builds effects from mathematical formulas, mixes through side-chained buses and renders songs to WAV, all on the `@osprey/synth` library.
>
> Perception and `@osprey/synth` live in their own repository. Their guides, downloads and videos are on the Perception website.
>
> **[Go to the Perception website →](https://nimblesite.github.io/perception/)** · [Proven DSP](https://nimblesite.github.io/perception/learn/proofs/)
>
> The source is at [Nimblesite/perception](https://github.com/Nimblesite/perception).

### `/docs/package-manager/` — "Osprey Packages" (exists; trim line 9 to one sentence)
> An Osprey package is source code, locked by digest in `osprey.lock` and built with no network access.
>
> The registry, the package manager and their specifications live in their own repository. Their guides, the package catalog and the VS Code walkthrough are on the Osprey Packages website.
>
> **[Go to the Osprey Packages website →](https://nimblesite.github.io/osprey-packages/)** · [Package guide](https://nimblesite.github.io/osprey-packages/guide/)
>
> For package API references generated by the compiler, see the [`@osprey/json` API](/docs/packages/json/).

### Nav entries to keep
- **Build applications:** "Osprey Native" → `/docs/osprey-native/`; "WebAssembly studio" → `/wasm/`; Playground; Document your modules; Hunt for bugs.
- **Perception:** unchanged.
- **Packages:** unchanged.
- **Tutorials:** "All tutorials", "CPU profiler" (drop "Osprey and Swift (video)").
- Footer: drop "Web Apps Guide" and "Mobile Apps Guide".

---

## Redirects and removals

The site has no redirect mechanism, and `tests/navigation.spec.js:73` asserts old split-out paths return **404** ("no other page or watch page left behind"). Follow that convention rather than adding redirects:

1. Delete pages → 404: `/docs/mobile-apps/`, `/docs/mac-and-iphone-apps/`, `/docs/web-apps/`, `/docs/osprey-native/agent/`, `/docs/tutorials/swift-interop/`, `/docs/tutorials/rust-ui-framework-without-rust/`, `/docs/tutorials/ui-testing-by-label/`.
2. Delete `videos.json` entries and assets: `agent-native`, `prism-daw` (and the unreferenced `osprey-prism-daw-editing.*` files, which have no entry), `light-orchestra`, `rust-ui-framework-without-rust`, `ui-testing-by-label`.
3. Delete `mobile.json` `casting`; the `mobile.screenshots` gallery stays on the homepage.
4. Nav removals: the three app guides in "Build applications", "Osprey and Swift (video)", footer "Web Apps Guide" and "Mobile Apps Guide"; `docs/index.md:26,42-44`.
5. Fix before anything else (these are live 404s today): `blog/2026-11-24-synth-prism-proven-dsp.md:76,93`; `blog/2026-07-25-semver…:88`; `docs/index.md:58`; `credits.mjs:268,270` and the `native` row; `web-apps.md:138` (or delete the page).
6. Inbound links from outside to keep working: the Packages site links to `https://www.ospreylang.dev/docs/package-manager/` and `/docs/`, and the Native and Perception sites link to `https://www.ospreylang.dev/docs/` — keep those three URLs stable.
7. Update tests with the removals: `tests/helpers.js:35-37,39`, `tests/videos.spec.js:16,126,133,338,350`, `tests/navigation.spec.js:10,107`, `tests/interactions.spec.js:317`.

Open decisions for you: (a) whether the example apps stay in ospreylang — if yes, one "Example apps" line on the Native pointer can link to `src/osprey/examples/`; (b) whether the Native-focused blog posts get a top note or a shrink — I recommended a note for the GPUI/UI-machine posts and a shrink for the accessibility one; (c) who tells Perception that the Light Orchestra film and the `prism-daw-editing` cut are currently hosted nowhere.
pi exit 0
