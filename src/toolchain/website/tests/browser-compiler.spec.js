// End-to-end Playwright suite for /playground/ [WASM-BROWSER-COMPILER].
// Verifies in-browser compilation & execution inside a Web Worker for both
// Osprey ML (.ospml) and Dart (.dart), diagnostics, sandbox refusal, tab
// keyboard accessibility, FerroUI host routing, and mobile layout.
const { existsSync } = require("node:fs");
const path = require("node:path");
const { test, expect, SITE, scaledTimeout, collectProblems } = require("./helpers");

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

async function openBrowserCompiler(page) {
  const problems = collectProblems(page, "playground");
  await page.goto("/playground/");
  await expect(page.locator("#banner")).toContainText("Compiler ready in your browser", {
    timeout: scaledTimeout(45_000),
  });
  return problems;
}

test("Osprey ML and Dart compile, run, preserve edits, and report diagnostics in-browser", async ({ page }) => {
  const problems = await openBrowserCompiler(page);

  // 1. Osprey ML starter compiles & executes off-thread in the Web Worker.
  await expect(page.locator("#flavor-ml")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#source-filename")).toHaveText("main.ospml");
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("Hello, WebAssembly! 40 + 2 = 42", {
    timeout: scaledTimeout(30_000),
  });
  await expect(page.locator("#compile-metrics")).toContainText("compiled");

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

  // 2. ML Effects & match preset compiles & runs cleanly.
  await page.locator("#presets").getByRole("button", { name: "Effects & match" }).click();
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("[INFO] compiled in your browser", {
    timeout: scaledTimeout(30_000),
  });
  await expect(page.locator("#output-text")).toContainText("[ALERT] zero server round-trips");

  // 3. ML Compile-only mode inspects validated Wasm without running.
  await page.locator("#source-code").fill('triple n = n * 3\nprint "ml=${try (triple 14) ?: 0}"\n');
  await page.locator("#btn-compile").click();
  await expect(page.locator("#tab-wasm")).toHaveAttribute("aria-selected", "true", {
    timeout: scaledTimeout(30_000),
  });
  await expect(page.locator("#wasm-meta")).toContainText("Validated WebAssembly module:");
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("ml=42", {
    timeout: scaledTimeout(30_000),
  });

  // 4. ML type error and sandbox capability refusal produce crisp diagnostics without crashing.
  await page.locator("#source-code").fill('print (3 + "x")\n');
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("main.ospml:", {
    timeout: scaledTimeout(30_000),
  });
  await expect(page.locator("#output-text")).toHaveClass(/is-err/);

  await page.locator("#source-code").fill('print (readFile "private")\n');
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText(/readFile.*disabled/, {
    timeout: scaledTimeout(30_000),
  });

  // Restore custom ML edit before switching to Dart to test buffer preservation.
  await page.locator("#source-code").fill('print "kept-ml-edit"\n');

  // 5. Switch to Dart (.dart), run starter + Classes & null safety preset.
  await page.locator("#flavor-dart").click();
  await expect(page.locator("#flavor-dart")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#flavor-ml")).toHaveAttribute("aria-pressed", "false");
  await expect(page.locator("#source-filename")).toHaveText("main.dart");
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("Hello from Dart on WebAssembly! 40 + 2 = 42", {
    timeout: scaledTimeout(30_000),
  });

  await page.locator("#presets").getByRole("button", { name: "Classes & null safety" }).click();
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("Clicks: 42", {
    timeout: scaledTimeout(30_000),
  });

  // 6. Dart custom edit + flavor round-trip preserves both buffers + keyboard shortcut runs.
  await page.locator("#source-code").fill('void main() { print("dart=${6 * 7}"); }\n');
  await page.locator("#flavor-ml").click();
  await expect(page.locator("#source-code")).toHaveValue('print "kept-ml-edit"\n');
  await page.locator("#flavor-dart").click();
  await expect(page.locator("#source-code")).toHaveValue('void main() { print("dart=${6 * 7}"); }\n');
  await page.locator("#source-code").press("ControlOrMeta+Enter");
  await expect(page.locator("#output-text")).toContainText("dart=42", {
    timeout: scaledTimeout(30_000),
  });

  // 7. Dart type diagnostic + Reset recovery.
  await page.locator("#source-code").fill('void main() { int count = "x"; print(count); }\n');
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("main.dart:", {
    timeout: scaledTimeout(30_000),
  });
  await expect(page.locator("#output-text")).toHaveClass(/is-err/);
  await page.locator("#btn-reset").click();
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("Hello from Dart on WebAssembly! 40 + 2 = 42", {
    timeout: scaledTimeout(30_000),
  });

  expect(problems.pageErrors, "uncaught page errors").toEqual([]);
  expect(problems.consoleErrors, "console errors").toEqual([]);
  expect(problems.failedRequests, "failed requests").toEqual([]);
});

test("browser compiler compiles and runs interactive ML Web host and real Flosprey Counter (Flutter API) in-browser", async ({ page }) => {
  test.setTimeout(scaledTimeout(120_000));
  const problems = await openBrowserCompiler(page);

  // 1. Osprey ML osprey_web live render in bounded guest worker.
  await page.locator("#presets").getByRole("button", { name: "Call the page" }).click();
  await page.locator("#btn-run").click();
  await expect(page.locator("#tab-ferroui")).toHaveAttribute("aria-selected", "true", {
    timeout: scaledTimeout(30_000),
  });
  await expect(page.locator("#ferroui-host")).toContainText("[render] ready", {
    timeout: scaledTimeout(30_000),
  });

  // 2. Real 30-file Dart Flosprey Counter (Flutter API) compiled in-browser & painted on canvas.
  await page.locator("#flavor-dart").click();
  await page.locator("#presets").getByRole("button", { name: "Flosprey Counter" }).click();
  await expect(page.locator("#source-filename")).toHaveText("examples/flosprey_counter/src/counter_app.dart");
  await expect(page.locator("#source-code")).toHaveValue(/class CounterApp extends StatefulWidget/);
  await page.locator("#btn-run").click();

  const canvas = page.locator("#scene-canvas");
  await expect(canvas).toBeVisible({ timeout: scaledTimeout(90_000) });
  await expect(canvas).toHaveAttribute("data-scene-text", /Counter \(Osprey Dart\).*\| 0 \|/, {
    timeout: scaledTimeout(30_000),
  });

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
  await expect(canvas).toHaveAttribute("data-scene-text", /\| 1 \|/, {
    timeout: scaledTimeout(15_000),
  });
  await tapFab(page, canvas);
  await expect(canvas).toHaveAttribute("data-scene-text", /\| 2 \|/, {
    timeout: scaledTimeout(15_000),
  });

  // 4. Edit Dart Counter source live in browser and recompile -> updated title paints on canvas.
  const edited = (await page.locator("#source-code").inputValue()).replace(
    "Counter (Osprey Dart)",
    "Live Browser Counter",
  );
  await page.locator("#source-code").fill(edited);
  await page.locator("#btn-run").click();
  await expect(canvas).toHaveAttribute("data-scene-text", /Live Browser Counter.*\| 0 \|/, {
    timeout: scaledTimeout(90_000),
  });

  expect(problems.pageErrors, "uncaught page errors").toEqual([]);
  expect(problems.consoleErrors, "console errors").toEqual([]);
  expect(problems.failedRequests, "failed requests").toEqual([]);
});

test("Flosprey Counter compiles and runs interactively in WebKit despite 512 KB Worker stack @safari", async ({ page }) => {
  test.setTimeout(scaledTimeout(120_000));
  const problems = await openBrowserCompiler(page);

  // A real network takes a while to bring the project, and people press Run at once.
  await page.route(/flutter-counter\.json/, async (route) => {
    await new Promise((resolve) => setTimeout(resolve, 1_500));
    await route.continue();
  });
  await page.locator("#flavor-dart").click();
  await page.locator("#presets").getByRole("button", { name: "Flosprey Counter" }).click();
  await page.locator("#btn-run").click();

  const canvas = page.locator("#scene-canvas");
  await expect(canvas).toBeVisible({ timeout: scaledTimeout(90_000) });
  await expect(canvas).toHaveAttribute("data-scene-text", /Counter \(Osprey Dart\).*\| 0 \|/, {
    timeout: scaledTimeout(30_000),
  });
  await tapFab(page, canvas);
  await expect(canvas).toHaveAttribute("data-scene-text", /\| 1 \|/, {
    timeout: scaledTimeout(15_000),
  });
  expect(problems.pageErrors, "uncaught page errors").toEqual([]);
  expect(problems.consoleErrors, "console errors").toEqual([]);
  expect(problems.failedRequests, "failed requests").toEqual([]);
});

test("Osprey ML FerroUI Counter compiles in-browser and runs interactively on FerroUI WebAssembly in Chromium", async ({ page }) => {
  test.setTimeout(scaledTimeout(90_000));
  const problems = await openBrowserCompiler(page);

  await page.locator("#presets").getByRole("button", { name: "Counter app" }).click();
  await expect(page.locator("#source-filename")).toHaveText("main.ospml");
  await expect(page.locator("#source-code")).toHaveValue(/Osprey on FerroUI/);

  await page.locator("#btn-compile").click();
  await expect(page.locator("#tab-wasm")).toHaveAttribute("aria-selected", "true", {
    timeout: scaledTimeout(30_000),
  });
  await expect(page.locator("#wasm-meta")).toContainText("ferroui.ferro_frame_begin (function)");
  await expect(page.locator("#wasm-meta")).toContainText("ferroui.ferro_frame_commit (function)");
  await expect(page.locator("#wasm-meta")).toContainText("osprey_web_dispatch (function)");
  await expect(page.locator("#wasm-meta")).toContainText("__indirect_function_table (table)");

  const hasFerroUiRuntime = existsSync(path.join(SITE, "wasm/build/ferroui/ferroui_osprey_browser.wasm"));
  if (hasFerroUiRuntime) {
    await page.locator("#btn-run").click();
    await expect(page.locator("#tab-ferroui")).toHaveAttribute("aria-selected", "true", {
      timeout: scaledTimeout(60_000),
    });
    await expect(page.locator("#ferroui-status")).toContainText("FerroUI running", {
      timeout: scaledTimeout(60_000),
    });
    const host = page.locator("#ferroui-host");
    await expect(host.locator("canvas").first()).toBeVisible({ timeout: scaledTimeout(30_000) });

    // Enable FerroUI's browser accessibility tree (off-screen a11y trigger), then click Add one x2 -> 2 and Reset -> 0.
    const enableA11y = host.getByRole("button", { name: "Enable accessibility" });
    await expect(enableA11y).toBeAttached({ timeout: scaledTimeout(15_000) });
    await enableA11y.evaluate((el) => el.click());

    const addBtn = host.getByRole("button", { name: "Add one" });
    const resetBtn = host.getByRole("button", { name: "Reset" });
    await expect(addBtn).toBeAttached({ timeout: scaledTimeout(15_000) });
    await expect(host).toContainText("Clicked 0 times", { timeout: scaledTimeout(15_000) });
    const clickCenter = async (locator) => {
      const box = await locator.boundingBox();
      expect(box, "FerroUI control bounding box").toBeTruthy();
      await page.mouse.click(box.x + box.width / 2, box.y + box.height / 2);
    };
    await clickCenter(addBtn);
    await expect(host).toContainText("Clicked 1 times", { timeout: scaledTimeout(15_000) });
    await clickCenter(addBtn);
    await expect(host).toContainText("Clicked 2 times", { timeout: scaledTimeout(15_000) });
    await clickCenter(resetBtn);
    await expect(host).toContainText("Clicked 0 times", { timeout: scaledTimeout(15_000) });
  }

  expect(problems.pageErrors, "uncaught page errors").toEqual([]);
  expect(problems.consoleErrors, "console errors").toEqual([]);
  expect(problems.failedRequests, "failed requests").toEqual([]);
});

test("Osprey ML compiles against FerroUI C ABI and calls live FerroUI WebAssembly in Chromium", async ({ page }) => {
  test.setTimeout(scaledTimeout(90_000));
  const problems = await openBrowserCompiler(page);

  await page.locator("#presets").getByRole("button", { name: "Call a library" }).click();
  await page.locator("#btn-compile").click();
  await expect(page.locator("#tab-wasm")).toHaveAttribute("aria-selected", "true", {
    timeout: scaledTimeout(30_000),
  });
  await expect(page.locator("#wasm-meta")).toContainText("ferroui.ferro_abi_version (function)");
  await expect(page.locator("#wasm-meta")).toContainText("ferroui.ferro_api_fingerprint (function)");

  const hasFerroUiRuntime = existsSync(path.join(SITE, "wasm/build/ferroui/ferroui_osprey_browser.wasm"));
  if (hasFerroUiRuntime) {
    await page.locator("#btn-run").click();
    await expect(page.locator("#tab-ferroui")).toHaveAttribute("aria-selected", "true", {
      timeout: scaledTimeout(60_000),
    });
    await expect(page.locator("#ferroui-status")).toContainText("FerroUI running", {
      timeout: scaledTimeout(60_000),
    });
    await page.locator("#tab-output").click();
    await expect(page.locator("#output-text")).toContainText("abi=1 fingerprint=-899287299476857910");
  }

  expect(problems.pageErrors, "uncaught page errors").toEqual([]);
  expect(problems.consoleErrors, "console errors").toEqual([]);
  expect(problems.failedRequests, "failed requests").toEqual([]);
});

test("Open project loads custom [manifest, files] JSON and missing optional preset degrades cleanly", async ({ page }) => {
  const problems = await openBrowserCompiler(page);

  // 1. Missing optional Counter bundle on default site reports a clean notice without throwing.
  await page.route("**/wasm/build/flutter-counter.json*", (route) => route.fulfill({ status: 404, body: "Not Found" }));
  await page.locator("#flavor-dart").click();
  await page.locator("#presets").getByRole("button", { name: "Flosprey Counter" }).click();
  await expect(page.locator("#banner")).toContainText("Use Open project…");
  await expect(page.locator("#output-text")).toContainText("not available on this site");

  // 2. Opening a custom [manifest, files] JSON project bundle compiles & runs it in-browser.
  const manifest = '[project]\nname = "bundle_demo"\nentry = "src/main.dart"\ndefault_namespace = "app"\ndart_sources = ["src/main.dart"]\n';
  const bundle = JSON.stringify([manifest, [["src/main.dart", "void main() { print('bundle-ok=42'); }\n"]]]);
  await page.locator("#bundle-input").setInputFiles({
    name: "custom-bundle.json",
    mimeType: "application/json",
    buffer: Buffer.from(bundle, "utf8"),
  });
  await expect(page.locator("#source-filename")).toHaveText("src/main.dart");
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("bundle-ok=42", {
    timeout: scaledTimeout(30_000),
  });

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
