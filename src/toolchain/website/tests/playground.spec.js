// The playground is the browser compiler [WASM-BROWSER-COMPILER]: the site's Playground link opens it,
// and running Osprey ML and Dart sends nothing to any server, the retired fly.io compiler included.
// browser-compiler.spec.js covers what it compiles; moved-pages.spec.js the /wasm/compiler/ redirect.
const { test, expect, scaledTimeout } = require("./helpers");

/** Every request the page makes that leaves the site, and every compile or run request anywhere. */
function watchServers(page) {
  const seen = [];
  page.on("request", (request) => {
    const url = new URL(request.url());
    const offSite = !["127.0.0.1", "localhost"].includes(url.hostname) && !url.hostname.endsWith("ospreylang.dev");
    const compilerApi = /\/api\/(compile|run)\b/.test(url.pathname) || url.hostname.endsWith("fly.dev");
    if (compilerApi || (offSite && request.resourceType() === "fetch")) seen.push(`${request.method()} ${request.url()}`);
  });
  return seen;
}

async function ready(page) {
  await expect(page.locator("#banner")).toContainText("Compiler ready in your browser", { timeout: scaledTimeout(45_000) });
}

async function runs(page, flavor, filename, source, expected) {
  await page.locator(`#flavor-${flavor}`).click();
  await expect(page.locator(`#flavor-${flavor}`)).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#source-filename")).toHaveText(filename);
  await page.locator("#source-code").fill(source);
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText(expected, { timeout: scaledTimeout(30_000) });
}

test("the site's Playground link opens the browser compiler, which runs ML and Dart with no server @safari", async ({ page }) => {
  const servers = watchServers(page);
  await page.goto("/");
  const toggle = page.locator("#mobile-menu-toggle");
  if (await toggle.isVisible()) await toggle.click();
  await page.getByRole("link", { name: "Playground", exact: true }).first().click();
  await expect(page).toHaveURL(/\/playground\/$/);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Osprey Playground");
  await ready(page);
  await page.context().setOffline(true);
  await runs(page, "ml", "main.ospml", 'double n = n * 2\nprint "ml=${try (double 21) ?: 0}"\n', "ml=42");
  await runs(page, "dart", "main.dart", "void main() {\n  final n = 6 * 7;\n  print('dart=$n');\n}\n", "dart=42");
  await runs(page, "ml", "main.ospml", 'print "back to ML"\n', "back to ML");
  expect(servers).toEqual([]);
});

test("a phone shows the editor first and brings the output into view on Run @safari", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/playground/");
  await expect(page.locator("#output-text")).toContainText(/Getting the compiler ready|Press Run/);
  const editor = await page.locator("#source-code").boundingBox();
  expect(editor.y, "the editor starts in the top half of the screen").toBeLessThan(422);
  for (const id of ["flavor-ml", "flavor-py", "btn-run"]) {
    const box = await page.locator(`#${id}`).boundingBox();
    expect(box.height, `${id} is big enough to tap`).toBeGreaterThanOrEqual(40);
  }
  const clipped = await page.locator("#source-code").evaluate((el) => el.scrollWidth - el.clientWidth);
  expect(clipped, "the example fits the screen's width").toBeLessThanOrEqual(1);
  await ready(page);
  await expect(page.locator("#output-text")).toContainText("Press Run");
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("Hello, WebAssembly!", { timeout: scaledTimeout(30_000) });
  await expect(page.locator("#output-text")).toBeInViewport();
});

test("a wide screen gives the editor and output the page's full height", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/playground/");
  const editor = await page.locator("#source-code").boundingBox();
  expect(editor.height).toBeGreaterThan(400);
  const banner = await page.locator("#banner").boundingBox();
  expect(900 - banner.y - banner.height, "no dead space under the page").toBeLessThan(40);
});

test("the install test runs as a preset in ML, Default and Python, as the old playground's sample did", async ({ page }) => {
  await page.goto("/playground/");
  await ready(page);
  for (const [flavor, filename] of [["ml", "main.ospml"], ["osp", "main.osp"], ["py", "main.py"]]) {
    await page.locator(`#flavor-${flavor}`).click();
    await page.locator("#presets").getByRole("button", { name: "Test with fakes" }).click();
    await expect(page.locator("#source-code")).toHaveValue(/install/);
    await expect(page.locator("#source-filename")).toHaveText(filename);
    await page.locator("#btn-run").click();
    await expect(page.locator("#output-text")).toContainText("ok 3 - a read-only disk changes nothing", {
      timeout: scaledTimeout(30_000),
    });
  }
});

test("a shared link opens on its flavor and source, and Run writes the link", async ({ page }) => {
  const source = "void main() {\n  print('shared=${6 * 7}');\n}\n";
  await page.goto(`/playground/#dart/${encodeURIComponent(source)}`);
  await ready(page);
  await expect(page.locator("#flavor-dart")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#source-code")).toHaveValue(source);
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("shared=42", { timeout: scaledTimeout(30_000) });
  await page.locator("#flavor-ml").click();
  await page.locator("#source-code").fill('print "linked"\n');
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("linked", { timeout: scaledTimeout(30_000) });
  expect(decodeURIComponent(new URL(page.url()).hash)).toBe('#ml/print "linked"\n');
});

test("an old playground link opens its Default source, and a malformed link opens the starter", async ({ page }) => {
  const source = 'print("old link")\n';
  await page.goto(`/playground/#${encodeURIComponent(source)}`);
  await ready(page);
  await expect(page.locator("#flavor-osp")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#source-code")).toHaveValue(source);
  await page.goto("/playground/#ml/%E0%A4%A");
  await page.reload();
  await ready(page);
  await expect(page.locator("#flavor-ml")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#source-code")).toHaveValue(/WebAssembly/);
});

test("typing stays visible when the page's script cannot run", async ({ browser }) => {
  const context = await browser.newContext({ javaScriptEnabled: false });
  const page = await context.newPage();
  await page.goto("/playground/");
  const editor = page.locator("#source-code");
  await editor.fill("print 1");
  const [text, behind] = await editor.evaluate((el) =>
    [getComputedStyle(el).color, getComputedStyle(document.querySelector(".editor-hl")).backgroundColor]
      .map((color) => {
        const [r, g, b, alpha = 1] = color.match(/[\d.]+/g).map(Number);
        if (alpha < 1) return Number.NaN;
        const [lr, lg, lb] = [r, g, b].map((c) => (c / 255 <= 0.04045 ? c / 255 / 12.92 : ((c / 255 + 0.055) / 1.055) ** 2.4));
        return 0.2126 * lr + 0.7152 * lg + 0.0722 * lb;
      }));
  expect((Math.max(text, behind) + 0.05) / (Math.min(text, behind) + 0.05), "the typed text is readable").toBeGreaterThan(7);
  await context.close();
});

test("a compiler that cannot load says so where the output would be, and the keyboard never lands on a hidden control", async ({ page }) => {
  await page.route(/osprey-browser\.wasm/, (route) => route.abort());
  await page.goto("/playground/");
  await expect(page.locator("#banner")).toContainText("Could not load the browser compiler");
  await expect(page.locator("#output-text")).toContainText("The compiler did not load");
  await expect(page.locator("#source-hl")).toContainText("greet");
  await page.locator("#btn-open-bundle").focus();
  await page.keyboard.press("Tab");
  await expect(page.locator("#btn-reset")).toBeFocused();
});

/** Holds every download of the "Test with fakes" example until the returned function is called. */
async function holdInstallExample(page, finish = (route) => route.continue().catch(() => {})) {
  let release;
  const held = new Promise((resolve) => { release = resolve; });
  await page.route(/\/install[^/]*\.ospml/, async (route) => { await held; await finish(route); });
  return release;
}

const installExample = (page) => page.locator("#presets").getByRole("button", { name: "Test with fakes" });

test("Run pressed while an example downloads runs that example, never the one before it", async ({ page }) => {
  const release = await holdInstallExample(page);
  await page.goto("/playground/");
  await ready(page);
  await installExample(page).click();
  await expect(page.locator("#banner")).toHaveText("Loading Test with fakes…");
  await page.locator("#btn-run").click();
  await expect(page.locator("#btn-run")).toBeDisabled();
  await expect(page.locator("#btn-compile")).toBeDisabled();
  await expect(page.locator("#output-text")).not.toContainText("Hello, WebAssembly!");
  release();
  await expect(page.locator("#output-text")).toContainText("ok 3 - a read-only disk changes nothing", { timeout: scaledTimeout(30_000) });
  await expect(page.locator("#output-text")).not.toContainText("Hello, WebAssembly!");
  await expect(page.locator("#source-code")).toHaveValue(/install/);
  await expect(page.locator("#btn-run")).toBeEnabled();
});

for (const [choice, choose, expected] of [
  ["typing", (page) => page.locator("#source-code").fill('print "mine"\n'), 'print "mine"\n'],
  ["another example", (page) => page.locator("#presets").getByRole("button", { name: "Effects & match" }).click(), /effect Audit/],
  ["another syntax", (page) => page.locator("#flavor-py").click(), /def greet/],
  ["Reset", (page) => page.locator("#btn-reset").click(), /^greet name/],
]) {
  for (const waiting of [false, true]) test(`${choice} while an example downloads${waiting ? " and Run waits for it" : ""} is kept, and the download stops`, async ({ page }) => {
    const release = await holdInstallExample(page);
    await page.goto("/playground/");
    await ready(page);
    await installExample(page).click();
    const stopped = page.waitForEvent("requestfailed", (request) => /\/install[^/]*\.ospml/.test(request.url()));
    if (waiting) {
      await page.locator("#btn-run").click();
      await expect(page.locator("#btn-run")).toBeDisabled();
    }
    await choose(page);
    await stopped;
    await expect(page.locator("#btn-run"), "a stopped download never holds Run back").toBeEnabled();
    await expect(page.locator("#btn-compile")).toBeEnabled();
    release();
    await page.evaluate(() => new Promise((resolve) => setTimeout(resolve, 200)));
    await expect(page.locator("#source-code")).toHaveValue(expected);
    await expect(page.locator("#banner")).toHaveText("Press Run.");
    await expect(page.locator("#output-text"), "the cancelled Run ran nothing").toContainText(choice === "Reset" ? "Reset to the starter" : "Press Run");
  });
}

test("an example that is not a project says it could not load, and Run works again", async ({ page }) => {
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.route(/flutter-counter\.json/, (route) => route.fulfill({ json: { manifest: "x", files: [["a.txt", "b"]] } }));
  await page.goto("/playground/");
  await ready(page);
  await page.locator("#flavor-dart").click();
  await page.locator("#presets").getByRole("button", { name: "Flosprey Counter" }).click();
  await expect(page.locator("#banner")).toHaveText("Could not load Flosprey Counter. Use Open project… to load it from a file.");
  await expect(page.locator("#output-text")).toContainText("Project bundle has no .dart or .ospml source files.");
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("Hello from Dart on WebAssembly!", { timeout: scaledTimeout(30_000) });
  expect(errors).toEqual([]);
});

test("an example loaded without a working compiler never says to press Run", async ({ page }) => {
  await page.route(/osprey-browser\.wasm/, (route) => route.abort());
  await page.goto("/playground/");
  await expect(page.locator("#banner")).toContainText("Could not load the browser compiler");
  await installExample(page).click();
  await expect(page.locator("#source-code")).toHaveValue(/install/);
  await expect(page.locator("#banner")).toContainText("Could not load the browser compiler");
  await expect(page.locator("#compile-metrics")).toHaveText("load failed");
});

test("Run pressed while an example fails to download says so and runs nothing", async ({ page }) => {
  const release = await holdInstallExample(page, (route) => route.abort());
  await page.goto("/playground/");
  await ready(page);
  await installExample(page).click();
  await page.locator("#btn-run").click();
  release();
  await expect(page.locator("#output-text")).toContainText("Could not load Test with fakes");
  await expect(page.locator("#btn-run")).toBeEnabled();
  await expect(page.locator("#output-text")).not.toContainText("Hello, WebAssembly!");
});
