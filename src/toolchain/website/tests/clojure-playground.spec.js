// Clojure in the playground [WASM-BROWSER-COMPILER] [FLAVOR-CLOJURE-BOUNDARY]: its own examples, compiled and run in the page.
const { test, expect, scaledTimeout, expectSource, typeSource, editorValue, paintedColours } = require("./helpers");
const { openPlayground, expectNoProblems } = require("./ferroui");

const EXAMPLES = {
  Hello: /^Hello, WebAssembly! 40 \+ 2 = 42\n$/,
  "Game of Life": /Generation 0\n\. # \.[\s\S]*Generation 12\n/,
  "Bank ledger": /refused Not enough money[\s\S]*Money kept\? true/,
  "Any shape of data": /email: nothing[\s\S]*total 21\.25/,
  "Strong typing": /1 \+ "2" -> refused: A string is not a number: "2"[\s\S]*Is 1 the text "1"\? false/,
  "Language tour": /^OSPREY -> WebAssembly/,
};

async function openClojure(page) {
  const problems = await openPlayground(page);
  await page.locator("#flavor-clj").click();
  await expect(page.locator("#source-filename")).toHaveText("main.clj");
  return problems;
}

async function run(page, expected) {
  await page.locator("#btn-run").click();
  await expect(page.locator("#spinner")).toBeHidden({ timeout: scaledTimeout(30_000) });
  await expect(page.locator("#output-text")).toBeVisible();
  await expect.poll(() => page.locator("#output-text").innerText()).toMatch(expected);
}

/** The text about the example `name`, under its hovered button or, on a phone, behind About, says what Osprey does. */
async function expectTyped(page, name, isMobile) {
  const button = page.locator("#presets").getByRole("button", { name, exact: true });
  if (isMobile) await page.getByRole("button", { name: "About", exact: true }).click();
  else {
    await page.mouse.move(0, 0);
    await button.hover();
  }
  const about = page.locator("#about > :visible");
  await expect(about).toHaveCount(1);
  await expect(about).toContainText("Osprey is strongly typed, and Clojure does not change that");
  await expect(about).toContainText("Change it:");
  if (isMobile) await page.getByRole("button", { name: "Close", exact: true }).click();
}

test("every Clojure example says what it is, that Osprey is strongly typed, and runs @safari", async ({ page, isMobile }) => {
  test.setTimeout(scaledTimeout(90_000));
  const problems = await openClojure(page);
  await expect(page.locator("#presets button")).toHaveText(["SQLite database", ...Object.keys(EXAMPLES)]);
  for (const [name, printed] of Object.entries(EXAMPLES)) {
    await page.locator("#presets").getByRole("button", { name, exact: true }).click();
    await expectTyped(page, name, isMobile);
    await run(page, printed);
  }
  expectNoProblems(problems);
});

test("a Clojure type mistake stops the program with what it printed and why", async ({ page }) => {
  await openClojure(page);
  await typeSource(page, '(println "before")\n(println (+ 1 "2"))\n(println "after")\n');
  await run(page, /before[\s\S]*ClassCastException[\s\S]*A string is not a number: "2"/);
  await expect(page.locator("#output-text")).not.toContainText("after");
  await expect(page.locator("#compile-metrics")).toHaveClass(/err/);
});

test("an unknown Clojure name is refused at its place, a shared link keeps Clojure, and the code is coloured", async ({ page }) => {
  await openClojure(page);
  await expect.poll(() => paintedColours(page.locator('#editor .view-line span[class*="mtk"]'))).toBeGreaterThan(1);
  await typeSource(page, "(println (missing 1))\n");
  await run(page, /main\.clj:1:10: Clojure cannot find `missing` here/);
  await typeSource(page, '(println (str "li" "nked"))\n');
  await run(page, /^linked/);
  const source = await editorValue(page);
  await page.reload();
  await expect(page.locator("#flavor-clj")).toHaveAttribute("aria-pressed", "true");
  await expectSource(page, source);
});
