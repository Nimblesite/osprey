// The playground's "SQLite database" and "Language tour" examples: one program in every syntax, compiled in the page.
// [WASM-BROWSER-COMPILER] [WASM-TARGET]
const fs = require("node:fs");
const path = require("node:path");
const { test, expect, scaledTimeout } = require("./helpers");

const SYNTAXES = ["ml", "dart", "osp", "py", "clj"];
const SAMPLES = path.resolve(__dirname, "../../../osprey/examples/wasm");
const printed = (sample) => fs.readFileSync(path.join(SAMPLES, `${sample}.expectedoutput`), "utf8").trim();

async function runExample(page, name) {
  await page.locator("#presets").getByRole("button", { name, exact: true }).click();
  await page.getByRole("button", { name: "Run", exact: true }).click();
}
async function openDatabase(page) {
  await page.goto("/playground/");
  await runExample(page, "SQLite database");
  await expect(page.locator(".database-totals")).toContainText("SQLite gets the same totals.", { timeout: scaledTimeout(60_000) });
  return page.locator(".database");
}
async function query(view, sql) {
  await view.getByLabel("SQL query").fill(sql);
  await view.getByRole("button", { name: "Run query" }).click();
}

test("the reader adds a row, and SQL that SQLite refuses is explained", async ({ page }) => {
  const view = await openDatabase(page);
  await query(view, "INSERT INTO sales VALUES (9, 'TestBrew', 'North', 1, 14);");
  await expect(view.getByRole("status")).toHaveText("Done. 1 changed.");
  await expect(view.locator(".database-totals")).toContainText("3 differ. Rows you change here change only in SQLite.");
  await view.getByLabel("SQL query").fill("SELECT product FROM sales WHERE product = 'TestBrew';");
  await view.getByLabel("SQL query").press("Control+Enter");
  await expect(view.locator(".database-table tbody")).toHaveText("TestBrew");
  await query(view, "SELEC 1;");
  await expect(view.getByRole("status")).toHaveText('near "SELEC": syntax error');
  await expect(view.locator(".database-table table")).toHaveCount(0);
});

for (const file of ["sql-wasm.js", "sql-wasm.wasm"]) {
  test(`when ${file} does not arrive, the page says so, and Run downloads it again`, async ({ page }) => {
    const blocked = new RegExp(file.replace(".", "\\."));
    await page.route(blocked, (route) => route.abort());
    await page.goto("/playground/");
    await runExample(page, "SQLite database");
    await expect(page.locator("#output-text")).toContainText(`Could not load /assets/vendor/sqlite/${file}`, { timeout: scaledTimeout(60_000) });
    await expect(page.locator("#output-text")).toContainText("Check your connection and press Run again.");
    await expect(page.locator("#ferroui-status")).toHaveText("SQLite did not load. The Output tab says why.");
    await page.unroute(blocked);
    await page.getByRole("button", { name: "Run", exact: true }).click();
    await expect(page.locator(".database-totals")).toContainText("SQLite gets the same totals.", { timeout: scaledTimeout(60_000) });
  });
}

test("the next program replaces the database, and the App tab stops speaking of SQLite", async ({ page }) => {
  await openDatabase(page);
  await runExample(page, "Hello");
  await expect(page.locator("#output-text")).toContainText("Hello, WebAssembly!", { timeout: scaledTimeout(60_000) });
  await expect(page.locator(".database")).toHaveCount(0);
  await expect(page.locator("#ferroui-status")).toHaveText("This program drew nothing. What it printed is in the Output tab.");
});

test("the database fits a phone", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  const view = await openDatabase(page);
  expect(await view.evaluate((el) => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(0);
  for (const button of await view.getByRole("button").all()) expect((await button.boundingBox()).height).toBeGreaterThanOrEqual(44);
});

for (const syntax of SYNTAXES) {
  test(`both WebAssembly samples compile and run in the page in ${syntax}`, async ({ page }) => {
    await page.goto("/playground/");
    await page.locator(`#flavor-${syntax}`).click();
    const names = await page.locator("#presets button").allTextContents();
    expect(names.indexOf("SQLite database"), "second, after Orrery, where the syntax has Orrery").toBe(names.includes("Orrery") ? 1 : 0);
    for (const [name, sample] of [["SQLite database", "studio"], ["Language tour", "hello"]]) {
      await runExample(page, name);
      await expect.poll(async () => (await page.locator("#output-text").textContent()).trim(), { timeout: scaledTimeout(60_000) }).toBe(printed(sample));
    }
  });
}
