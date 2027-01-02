// The playground is the browser compiler [WASM-BROWSER-COMPILER]: the site's Playground link opens it,
// and running Osprey ML and Dart sends nothing to any server, the retired fly.io compiler included.
// browser-compiler.spec.js covers what it compiles; moved-pages.spec.js the /wasm/compiler/ redirect.
const { test, expect, scaledTimeout, expectSource, typeSource, paintedColours } = require("./helpers");
const { appOpened } = require("./ferroui");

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

// What the playground opens on, and Reset brings back.
const STARTER = /^\/\/ Orrery: the real solar system, in Osprey Native\./;

/** The page is ready once the app it opens on runs. */
async function ready(page) {
  await appOpened(page);
}

/** A shared link's program waits for Run. */
async function linkReady(page) {
  await expect(page.locator("#banner")).toHaveText("Compiler ready in your browser. Press Run.", { timeout: scaledTimeout(45_000) });
  await expect(page.locator("#ferroui-status")).not.toContainText("FerroUI running");
}

async function runs(page, flavor, filename, source, expected) {
  await page.locator(`#flavor-${flavor}`).click();
  await expect(page.locator(`#flavor-${flavor}`)).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#source-filename")).toHaveText(filename);
  await typeSource(page, source);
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

async function expectSourceFits(page) {
  await page.locator("#editor .monaco-editor").first().waitFor();
  const clipped = await page.evaluate(() => {
    const [editor] = window.monaco.editor.getEditors();
    return editor.getScrollWidth() - editor.getLayoutInfo().contentWidth;
  });
  expect(clipped, "the example fits the screen's width").toBeLessThanOrEqual(1);
}

async function expectPhoneControls(page) {
  const editor = await page.locator("#editor").boundingBox();
  expect(editor.y, "the editor starts in the top half of the screen").toBeLessThan(422);
  for (const id of ["flavor-ml", "flavor-py", "flavor-clj", "btn-run"]) {
    const box = await page.locator(`#${id}`).boundingBox();
    expect(box.height, `${id} is big enough to tap`).toBeGreaterThanOrEqual(40);
  }
}

test("a phone shows the editor first and brings the output into view on Run @safari", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/playground/");
  await expect(page.locator("#spinner"), "it says at once that it is working").toBeVisible();
  await page.getByRole("tab", { name: "Code" }).click();
  await expectPhoneControls(page);
  await expectSourceFits(page);
  await ready(page);
  await expect(page.locator("#spinner")).toBeHidden();
  await page.locator("#presets").getByRole("button", { name: "Hello" }).click();
  await expectSourceFits(page);
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("Hello, WebAssembly!", { timeout: scaledTimeout(30_000) });
  await expect(page.locator("#output-text")).toBeInViewport();
});

test("a wide screen gives the editor and output the page's full height", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/playground/");
  const editor = await page.locator("#editor").boundingBox();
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
    await expectSource(page, /install/);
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
  await linkReady(page);
  await expect(page.locator("#flavor-dart")).toHaveAttribute("aria-pressed", "true");
  await expectSource(page, source);
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("shared=42", { timeout: scaledTimeout(30_000) });
  await page.locator("#flavor-ml").click();
  await typeSource(page, 'print "linked"\n');
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("linked", { timeout: scaledTimeout(30_000) });
  expect(decodeURIComponent(new URL(page.url()).hash)).toBe('#ml/print "linked"\n');
});

test("an old playground link opens its Default source, and a malformed link opens the starter", async ({ page }) => {
  const source = 'print("old link")\n';
  await page.goto(`/playground/#${encodeURIComponent(source)}`);
  await linkReady(page);
  await expect(page.locator("#flavor-osp")).toHaveAttribute("aria-pressed", "true");
  await expectSource(page, source);
  await page.goto("/playground/#ml/%E0%A4%A");
  await page.reload();
  await ready(page);
  await expect(page.locator("#flavor-ml")).toHaveAttribute("aria-pressed", "true");
  await expectSource(page, STARTER);
});

test("typing stays visible when the page's script cannot run", async ({ browser }) => {
  const context = await browser.newContext({ javaScriptEnabled: false });
  const page = await context.newPage();
  await page.goto("/playground/");
  const editor = page.locator("#source-code");
  await editor.fill("print 1");
  const [text, behind] = await editor.evaluate((el) =>
    [getComputedStyle(el).color, getComputedStyle(el).backgroundColor]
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
  await expect(page.locator("#editor .view-lines")).toContainText("Orrery");
  await page.locator("#presets button").last().focus();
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
  await expectSource(page, /install/);
  await expect(page.locator("#btn-run")).toBeEnabled();
});

for (const [choice, choose, expected] of [
  ["typing", (page) => typeSource(page, 'print "mine"\n'), 'print "mine"\n'],
  ["another example", (page) => page.locator("#presets").getByRole("button", { name: "Effects & match" }).click(), /effect Audit/],
  ["another syntax", (page) => page.locator("#flavor-py").click(), /^# osprey: flavor=python\n# osprey: namespace=app\n# Orrery/],
  ["Reset", (page) => page.locator("#btn-reset").click(), STARTER],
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
    await expectSource(page, expected);
    await expect(page.locator("#banner")).toHaveText(["Reset", "another syntax"].includes(choice) ? "Compiler ready in your browser. Press Run." : "Press Run.");
    await expect(page.locator("#output-text"), "the cancelled Run ran nothing").toHaveText(choice === "Reset" ? "Reset to the starter example." : "");
  });
}

test("an example that is not a project says it could not load, and Run works again", async ({ page }) => {
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  await page.route(/counter-dart\.json/, (route) => route.fulfill({ json: ["x", [["a.txt", "b"]]] }));
  await page.goto("/playground/");
  await ready(page);
  await page.locator("#flavor-dart").click();
  await page.locator("#presets").getByRole("button", { name: "Hello" }).click();
  await page.locator("#presets").getByRole("button", { name: "Counter app" }).click();
  await expect(page.locator("#banner")).toHaveText("Could not load Counter app.");
  await expect(page.locator("#output-text")).toContainText("Project bundle has no .dart source file.");
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("Hello from Dart on WebAssembly!", { timeout: scaledTimeout(30_000) });
  expect(errors).toEqual([]);
});

test("an example loaded without a working compiler never says to press Run", async ({ page }) => {
  await page.route(/osprey-browser\.wasm/, (route) => route.abort());
  await page.goto("/playground/");
  await expect(page.locator("#banner")).toContainText("Could not load the browser compiler");
  await installExample(page).click();
  await expectSource(page, /install/);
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

// What the fly.io playground's page had, kept on the browser compiler.
test("the editor is Monaco from this site, coloured in every syntax, with the file's line numbers", async ({ page }) => {
  const scripts = [];
  page.on("request", (request) => { if (/monaco/.test(request.url())) scripts.push(new URL(request.url()).hostname); });
  await page.goto("/playground/");
  await ready(page);
  expect(new Set(scripts)).toEqual(new Set(["localhost"]));
  await expect(page.locator("#editor .line-numbers").first()).toHaveText("1");
  for (const flavor of ["ml", "dart", "osp", "py", "clj"]) {
    await page.locator(`#flavor-${flavor}`).click();
    await expect.poll(() => paintedColours(page.locator('#editor .view-line span[class*="mtk"]')), { message: flavor }).toBeGreaterThan(1);
  }
});

test("an error names its place, a click on it goes there, and Clear empties the output", async ({ page }) => {
  await page.goto("/playground/");
  await ready(page);
  await typeSource(page, 'x = 1\nprint (3 + "x")\nprint (nope 3)\n');
  await page.locator("#btn-run").click();
  const errors = page.locator("#output-text button.error-line");
  await expect(errors).toHaveCount(2, { timeout: scaledTimeout(30_000) });
  await expect(page.locator("#compile-metrics")).toHaveClass(/err/);
  for (const [index, lineNumber, column] of [[1, 3, 1], [0, 2, 10]]) {
    await expect(errors.nth(index)).toContainText(`main.ospml:${lineNumber}:${column}:`);
    await errors.nth(index).click();
    await expect(page.locator(".highlighted-error-line").first()).toBeVisible();
    expect(await page.evaluate(() => ({ ...window.monaco.editor.getEditors()[0].getPosition() }))).toEqual({ lineNumber, column });
  }
  await page.locator("#btn-clear").click();
  await expect(page.locator("#output-text")).toBeEmpty();
});

/** Drags the splitter from its middle by `dx`, `dy`. */
async function dragSplitter(page, dx, dy) {
  const at = await page.locator("#splitter").boundingBox();
  const [x, y] = [at.x + at.width / 2, at.y + at.height / 2];
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + dx, y + dy, { steps: 4 });
  await page.mouse.up();
}

test("the splitter resizes the editor, by pointer and by keyboard", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/playground/");
  await ready(page);
  const width = async () => (await page.locator("#editor").boundingBox()).width;
  const before = await width();
  await dragSplitter(page, -200, 0);
  const dragged = await width();
  expect(before - dragged).toBeGreaterThan(190);
  await page.locator("#splitter").press("ArrowRight");
  expect(await width()).toBeGreaterThan(dragged);
});

async function followErrorToCode(page) {
  await typeSource(page, "print (nope 3)\n");
  await page.locator("#btn-run").click();
  await page.locator("#output-text button.error-line").click({ timeout: scaledTimeout(30_000) });
  await expect(page.locator(".highlighted-error-line").first(), "a mistake leads back to its line").toBeVisible();
}

test("a phone gives the code, the output and the app the whole screen in turn @safari", async ({ page }) => {
  test.setTimeout(scaledTimeout(90_000));
  await page.setViewportSize({ width: 390, height: 664 });
  await page.goto("/playground/");
  await ready(page);
  const height = async (id) => (await page.locator(id).boundingBox())?.height ?? 0;
  expect(await height("#panel-ferroui"), "the app").toBeGreaterThan(330);
  expect(await height("#editor"), "the code is away").toBe(0);
  await page.getByRole("tab", { name: "Code" }).click();
  expect(await height("#editor"), "the code").toBeGreaterThan(330);
  await expect(page.locator("#panel-ferroui")).toBeHidden();
  await page.locator("#btn-run").click();
  await expect(page.locator("#spinner"), "Run turns to the result").toBeVisible();
  await ready(page);
  await page.locator("#presets").getByRole("button", { name: "Counter app" }).click();
  expect(await height("#editor"), "an example opens on its code").toBeGreaterThan(330);
  await followErrorToCode(page);
});

test("the playground still edits and runs when Monaco cannot load", async ({ page }) => {
  await page.route(/monaco/, (route) => route.abort());
  await page.goto("/playground/");
  await ready(page);
  await page.locator("#source-code").fill('print "plain"\nprint (nope 3)\n');
  await page.locator("#source-code").press("ControlOrMeta+Enter");
  await page.locator("#output-text button.error-line").click({ timeout: scaledTimeout(30_000) });
  expect(await page.locator("#source-code").evaluate((el) => el.selectionStart)).toBe('print "plain"\n'.length);
  await page.locator("#source-code").fill('print "plain"\n');
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toHaveText(/^plain/, { timeout: scaledTimeout(30_000) });
});

test("an address that names the database example opens it, runs it, and Reset leads back to Orrery @safari", async ({ page }) => {
  await page.goto("/playground/#example/sqlite");
  const view = page.locator("#ferroui-host .database");
  await expect(view.locator(".database-totals")).toContainText("SQLite gets the same totals.", { timeout: scaledTimeout(60_000) });
  await expect(page.locator('#presets [aria-pressed="true"]')).toHaveText("SQLite database");
  await expectSource(page, /Sales in a database/);
  await expect(page.locator("#spinner")).toBeHidden();
  await typeSource(page, 'print "::OSPREY-STUDIO|1\\n::DDL\\nnonsense"\n');
  await page.locator("#btn-run").click();
  await expect(page.locator("#ferroui-host").getByRole("alert")).toContainText("SQLite refused the program’s rows");
  await typeSource(page, 'print "plain"\n');
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toHaveText("plain");
  await expect(view, "the next run closes the database").toHaveCount(0);
  await page.locator("#btn-reset").click();
  await expectSource(page, /Orrery: the real solar system/);
});
