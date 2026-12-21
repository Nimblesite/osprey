// End-to-end Playwright suite for /wasm/compiler/ [WASM-BROWSER-COMPILER].
// Verifies in-browser compilation & execution inside a Web Worker for both
// Osprey ML (.ospml) and Dart (.dart), diagnostics, sandbox refusal, tab
// keyboard accessibility, FerroUI host routing, and mobile layout.
const { test, expect, scaledTimeout, collectProblems } = require("./helpers");

async function openBrowserCompiler(page) {
  const problems = collectProblems(page, "wasm-compiler");
  await page.goto("/wasm/compiler/");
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

test("browser compiler controls fit mobile viewport without horizontal overflow @safari", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/wasm/compiler/", { waitUntil: "domcontentloaded" });
  await page.waitForLoadState("load");
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(390);
  for (const id of ["#flavor-ml", "#flavor-dart", "#btn-run", "#btn-compile", "#tab-output", "#tab-ferroui", "#tab-wasm"]) {
    const box = await page.locator(id).boundingBox();
    expect(box, `${id} bounding box`).toBeTruthy();
    expect(box.x).toBeGreaterThanOrEqual(0);
    expect(box.x + box.width).toBeLessThanOrEqual(390);
  }
});
