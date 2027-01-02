// End-to-end Playwright suite for /playground/ [WASM-BROWSER-COMPILER].
// Verifies in-browser compilation & execution inside a Web Worker for both
// Osprey ML (.ospml) and Dart (.dart), diagnostics, sandbox refusal, tab
// keyboard accessibility, FerroUI host routing, and mobile layout.
const { readFileSync } = require("node:fs");
const path = require("node:path");
const { test, expect, SITE, scaledTimeout, collectProblems, expectSource, typeSource, editorValue } = require("./helpers");
const { appOpened, expectTab, runOnFerroUi, accessibleApp, clickControl, expectNoProblems } = require("./ferroui");

async function tapFab(page, canvas) {
  await canvas.scrollIntoViewIfNeeded();
  const box = await canvas.boundingBox();
  const logicalW = Number(await canvas.getAttribute("data-logical-width"));
  const logicalH = Number(await canvas.getAttribute("data-logical-height"));
  expect(box).toBeTruthy();
  await page.mouse.click(
    box.x + ((logicalW - 44) / logicalW) * box.width,
    box.y + ((logicalH - 44) / logicalH) * box.height,
  );
}

const CLASSES = [
  "class Counter {",
  "  final String label;",
  "  final int value;",
  "  Counter(this.label, this.value);",
  "",
  "  Counter increment(int by) => Counter(label, value + by);",
  "  String summary() => '$label: $value';",
  "}",
  "",
  "void main() {",
  "  final Counter? initial = Counter('Clicks', 40);",
  "  final Counter current = initial ?? Counter('Fallback', 0);",
  "  print(current.increment(2).summary());",
  "}",
  "",
].join("\n");

async function openBrowserCompiler(page) {
  const problems = collectProblems(page, "playground");
  await page.goto("/playground/");
  await appOpened(page);
  return problems;
}

/** Opens Flosprey's Counter, a Flutter app of 30 files, in the place of the Dart counter, which arrives after `wait` ms. */
async function openFlosprey(page, wait = 0) {
  await page.route(/counter-dart\.json/, async (route) => {
    await new Promise((resolve) => setTimeout(resolve, wait));
    await route.fulfill({ path: path.join(SITE, "wasm/build/flutter-counter.json") });
  });
  await page.locator("#flavor-dart").click();
  await expectSource(page, /import 'package:orrery\/planets\.dart'/);
  await choosePreset(page, "Counter app");
}

const choosePreset = (page, name) => page.locator("#presets").getByRole("button", { name }).click();

const expectOutput = (page, text) =>
  expect(page.locator("#output-text")).toContainText(text, { timeout: scaledTimeout(30_000) });

const expectScene = (canvas, text, limit) =>
  expect(canvas).toHaveAttribute("data-scene-text", text, { timeout: scaledTimeout(limit) });

async function runSource(page, source, output) {
  await typeSource(page, source);
  await page.locator("#btn-run").click();
  await expectOutput(page, output);
}

async function counterCanvas(page) {
  const canvas = page.locator("#scene-canvas");
  await expect(canvas).toBeVisible({ timeout: scaledTimeout(90_000) });
  await expectScene(canvas, /Counter \(Osprey Dart\).*\| 0 \|/, 30_000);
  return canvas;
}

// The fingerprint @osprey/ferroui is bound to: the library on the page must be that one.
const [, FERROUI_FINGERPRINT] = /fn apiFingerprint\(\) = (-?\d+)/.exec(
  readFileSync(path.resolve(__dirname, "../../../osprey/packages/ferroui/src/abi_01.osp"), "utf8"));

async function runByKeyboard(page, output) {
  await page.locator("#editor .view-lines").click();
  await page.keyboard.press("ControlOrMeta+Enter");
  await expectOutput(page, output);
}

// The app fits its pane with the code still in sight beside it.
async function expectAppFits(page, canvas) {
  const [app, pane] = [await canvas.boundingBox(), await page.locator("#panel-ferroui").boundingBox()];
  expect(app.y + app.height, "the whole app fits its pane").toBeLessThanOrEqual(pane.y + pane.height);
}

async function expectResetShowsTheCode(page) {
  await page.locator("#btn-reset").click();
  expect((await page.locator("#editor").boundingBox()).height, "Reset shows the code").toBeGreaterThan(300);
}

async function mlHelloRuns(page) {
  // Osprey ML compiles & executes off-thread in the Web Worker.
  await choosePreset(page, "Hello");
  await expect(page.locator("#flavor-ml")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#source-filename")).toHaveText("main.ospml");
  await page.locator("#btn-run").click();
  await expectOutput(page, "Hello, WebAssembly! 40 + 2 = 42");
  await expect(page.locator("#compile-metrics")).toContainText("compiled");
}

async function tabsFollowTheKeyboard(page) {
  // Keyboard tab navigation (ArrowRight -> FerroUI -> WebAssembly -> ArrowLeft).
  await page.locator("#tab-output").focus();
  await page.keyboard.press("ArrowRight");
  await expect(page.locator("#tab-ferroui")).toHaveAttribute("aria-selected", "true");
  await expect(page.locator("#panel-ferroui")).toBeVisible();
  await expect(page.locator("#ferroui-host")).toBeVisible();
  await page.keyboard.press("ArrowRight");
  await expect(page.locator("#tab-wasm")).toHaveAttribute("aria-selected", "true");
  await expect(page.locator("#wasm-meta")).toContainText("Validated WebAssembly module:");
  await expect(page.locator("#wasm-meta")).toContainText("_start (function)");
  await expect(page.locator("#wasm-meta")).toContainText("memory (memory)");
}

async function mlEffectsAndCompileOnly(page) {
  // ML Effects & match preset compiles & runs cleanly.
  await choosePreset(page, "Effects & match");
  await page.locator("#btn-run").click();
  await expectOutput(page, "[INFO] compiled in your browser");
  await expect(page.locator("#output-text")).toContainText("[ALERT] zero server round-trips");

  // ML Compile-only mode inspects validated Wasm without running.
  await typeSource(page, 'triple n = n * 3\nprint "ml=${try (triple 14) ?: 0}"\n');
  await page.locator("#btn-compile").click();
  await expectTab(page, "wasm", 30_000);
  await expect(page.locator("#wasm-meta")).toContainText("Validated WebAssembly module:");
  await page.locator("#btn-run").click();
  await expectOutput(page, "ml=42");
}

async function mlMistakesAreNamed(page) {
  // ML type error and sandbox capability refusal produce crisp diagnostics without crashing.
  await runSource(page, 'print (3 + "x")\n', "main.ospml:");
  await expect(page.locator("#output-text")).toHaveClass(/is-err/);

  await runSource(page, 'print (readFile "private")\n', /readFile.*disabled/);
}

async function dartRunsBesideMl(page) {
  // Restore custom ML edit before switching to Dart to test buffer preservation.
  await typeSource(page, 'print "kept-ml-edit"\n');

  // Switch to Dart (.dart), run Hello + a program of classes & null safety.
  await page.locator("#flavor-dart").click();
  await expect(page.locator("#flavor-dart")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#flavor-ml")).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator("#source-filename")).toHaveText("main.dart");
  await expectSource(page, /Orrery: the real solar system/);
  await choosePreset(page, "Hello");
  await page.locator("#btn-run").click();
  await expectOutput(page, "Hello from Dart on WebAssembly! 40 + 2 = 42");

  await typeSource(page, CLASSES);
  await page.locator("#btn-run").click();
  await expectOutput(page, "Clicks: 42");
}

async function dartKeepsEditsAndRecovers(page) {
  // Dart custom edit + flavor round-trip preserves both buffers + keyboard shortcut runs.
  await typeSource(page, 'void main() { print("dart=${6 * 7}"); }\n');
  await page.locator("#flavor-ml").click();
  await expectSource(page, 'print "kept-ml-edit"\n');
  await page.locator("#flavor-dart").click();
  await expectSource(page, 'void main() { print("dart=${6 * 7}"); }\n');
  await runByKeyboard(page, "dart=42");

  // Dart type diagnostic + Reset recovery.
  await runSource(page, 'void main() { int count = "x"; print(count); }\n', "main.dart:");
  await expect(page.locator("#output-text")).toHaveClass(/is-err/);
  await page.locator("#btn-reset").click();
  await expectSource(page, /Orrery: the real solar system/);
  await choosePreset(page, "Hello");
  await page.locator("#btn-run").click();
  await expectOutput(page, "Hello from Dart on WebAssembly! 40 + 2 = 42");
}

test("Osprey ML and Dart compile, run, preserve edits, and report diagnostics in-browser", async ({ page }) => {
  const problems = await openBrowserCompiler(page);
  await mlHelloRuns(page);
  await tabsFollowTheKeyboard(page);
  await mlEffectsAndCompileOnly(page);
  await mlMistakesAreNamed(page);
  await dartRunsBesideMl(page);
  await dartKeepsEditsAndRecovers(page);
  expectNoProblems(problems);
});

test("browser compiler compiles and runs interactive ML Web host and real Flosprey Counter (Flutter API) in-browser", async ({ page }) => {
  test.setTimeout(scaledTimeout(120_000));
  const problems = await openBrowserCompiler(page);

  // 1. Osprey ML osprey_web live render in bounded guest worker.
  await choosePreset(page, "Call the page");
  await page.locator("#btn-run").click();
  await expectTab(page, "ferroui", 30_000);
  await expect(page.locator("#ferroui-host")).toContainText("[render] ready", {
    timeout: scaledTimeout(30_000),
  });

  // 2. Real 30-file Dart Flosprey Counter (Flutter API) compiled in-browser & painted on canvas.
  await openFlosprey(page);
  await expect(page.locator("#source-filename")).toHaveText("examples/flosprey_counter/src/counter_app.dart");
  await expectSource(page, /class CounterApp extends StatefulWidget/);
  await page.locator("#btn-run").click();

  const canvas = await counterCanvas(page);

  // Prove the canvas actually painted multiple distinct non-blank Material UI colors.
  const distinctColors = await canvas.evaluate((el) => {
    const ctx = el.getContext("2d");
    const { data } = ctx.getImageData(0, 0, el.width, el.height);
    const seen = new Set();
    for (let i = 0; i < data.length; i += 4 * 23) {
      if (data[i + 3] > 0) seen.add(`${data[i]},${data[i + 1]},${data[i + 2]}`);
      if (seen.size >= 8) break;
    }
    return seen.size;
  });
  expect(distinctColors, "painted canvas colors").toBeGreaterThan(3);

  // 3. Tap the FloatingActionButton (+) twice at bottom-right (logicalW - 44, logicalH - 44) -> 0 -> 1 -> 2.
  await tapFab(page, canvas);
  await expectScene(canvas, /\| 1 \|/, 15_000);
  await tapFab(page, canvas);
  await expectScene(canvas, /\| 2 \|/, 15_000);

  // 4. Edit Dart Counter source live in browser and recompile -> updated title paints on canvas.
  const edited = (await editorValue(page)).replace(
    "Counter (Osprey Dart)",
    "Live Browser Counter",
  );
  await typeSource(page, edited);
  await page.locator("#btn-run").click();
  await expectScene(canvas, /Live Browser Counter.*\| 0 \|/, 90_000);

  expectNoProblems(problems);
});

test("Flosprey Counter compiles and runs interactively in WebKit despite 512 KB Worker stack @safari", async ({ page }) => {
  test.setTimeout(scaledTimeout(120_000));
  const problems = await openBrowserCompiler(page);

  // A real network takes a while to bring the project, and people press Run at once.
  await openFlosprey(page, 1_500);
  await page.locator("#btn-run").click();

  const canvas = await counterCanvas(page);
  await expectAppFits(page, canvas);
  await tapFab(page, canvas);
  await expectScene(canvas, /\| 1 \|/, 15_000);
  await expectResetShowsTheCode(page);
  expectNoProblems(problems);
});

/** The counter's module takes what FerroUI gives, and gives the page a way to send its messages. */
async function expectFerroUiImports(page) {
  await page.locator("#btn-compile").click();
  await expectTab(page, "wasm", 30_000);
  await expect(page.locator("#wasm-meta")).toContainText("ferroui.ferro_frame_begin (function)");
  await expect(page.locator("#wasm-meta")).toContainText("ferroui.ferro_frame_commit (function)");
  await expect(page.locator("#wasm-meta")).toContainText("osprey_web_dispatch (function)");
  await expect(page.locator("#wasm-meta")).toContainText("__indirect_function_table (table)");
}

/** Runs the counter, which starts at nothing, adds and resets. */
async function countOnFerroUi(page) {
  await runOnFerroUi(page);
  const host = await accessibleApp(page);
  const clicked = (count) => expect(host).toContainText(`Clicked ${count} times`, { timeout: scaledTimeout(15_000) });
  await clicked(0);
  await clickControl(page, host, "Add one");
  await clicked(1);
  await clickControl(page, host, "Add one");
  await clicked(2);
  await clickControl(page, host, "Reset");
  await clicked(0);
}

async function counterCompilesAndRuns(page) {
  const problems = await openBrowserCompiler(page);
  await choosePreset(page, "Counter app");
  await expect(page.locator("#source-filename")).toHaveText("main.ospml");
  await expectSource(page, /Osprey on FerroUI/);
  await expectFerroUiImports(page);
  // Run starts the app afresh each time.
  await countOnFerroUi(page);
  await countOnFerroUi(page);
  expectNoProblems(problems);
}

test("Osprey ML FerroUI Counter compiles in-browser and runs interactively on FerroUI WebAssembly in Chromium", async ({ page }) => {
  test.setTimeout(scaledTimeout(90_000));
  await counterCompilesAndRuns(page);
});

test("Osprey ML FerroUI Counter compiles in-browser and runs interactively on FerroUI WebAssembly in WebKit @safari", async ({ page }) => {
  test.setTimeout(scaledTimeout(90_000));
  await counterCompilesAndRuns(page);
});

test("Osprey ML compiles against FerroUI C ABI and calls live FerroUI WebAssembly in Chromium", async ({ page }) => {
  test.setTimeout(scaledTimeout(90_000));
  const problems = await openBrowserCompiler(page);

  await choosePreset(page, "Call a library");
  await page.locator("#btn-compile").click();
  await expectTab(page, "wasm", 30_000);
  await expect(page.locator("#wasm-meta")).toContainText("ferroui.ferro_abi_version (function)");
  await expect(page.locator("#wasm-meta")).toContainText("ferroui.ferro_api_fingerprint (function)");

  // It draws nothing, so the reader lands on what it printed.
  await page.locator("#btn-run").click();
  await expectTab(page, "output", 60_000);
  await expect(page.locator("#output-text")).toBeVisible();
  await expect(page.locator("#output-text")).toHaveText(`FerroUI answered from C: version 1\nFingerprint of its functions: ${FERROUI_FINGERPRINT}\n`);

  expectNoProblems(problems);
});

// The page has no Open project button any more: a project of [manifest, files] JSON is how an example arrives.
test("Open project loads custom [manifest, files] JSON and missing optional preset degrades cleanly", async ({ page }) => {
  const problems = await openBrowserCompiler(page);

  // 1. Missing optional Counter bundle on default site reports a clean notice without throwing.
  await page.route("**/wasm/build/counter-dart.json*", (route) => route.fulfill({ status: 404, body: "Not Found" }));
  await page.locator("#flavor-dart").click();
  await choosePreset(page, "Counter app");
  await expect(page.locator("#banner")).toHaveText("Could not load Counter app.");
  await expect(page.getByText("Open project")).toHaveCount(0);
  await expect(page.locator("#output-text")).toContainText("not available on this site");

  // 2. The same example, once it arrives, compiles & runs as a project.
  const manifest = '[project]\nname = "bundle_demo"\nentry = "src/main.dart"\ndefault_namespace = "app"\ndart_sources = ["src/main.dart"]\n';
  const bundle = JSON.stringify([manifest, [["src/main.dart", "void main() { print('bundle-ok=42'); }\n"]]]);
  await page.route("**/wasm/build/counter-dart.json*", (route) => route.fulfill({ contentType: "application/json", body: bundle }));
  await choosePreset(page, "Counter app");
  await expect(page.locator("#source-filename")).toHaveText("src/main.dart");
  await page.locator("#btn-run").click();
  await expectOutput(page, "bundle-ok=42");

  expect(problems.pageErrors, "uncaught page errors").toEqual([]);
  const unexpectedConsole = problems.consoleErrors.filter((m) => !/status of 404/.test(m));
  expect(unexpectedConsole, "console errors").toEqual([]);
});

test("browser compiler controls fit mobile viewport without horizontal overflow @safari", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/playground/", { waitUntil: "domcontentloaded" });
  await page.waitForLoadState("load");
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  for (const id of ["#flavor-ml", "#flavor-dart", "#flavor-osp", "#flavor-py", "#btn-run", "#btn-compile", "#tab-output", "#tab-ferroui", "#tab-wasm"]) {
    const box = await page.locator(id).boundingBox();
    expect(box, `${id} bounding box`).toBeTruthy();
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(390);
  }
});
