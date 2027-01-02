// Every syntax of the playground has the same examples with the same results [WASM-BROWSER-COMPILER] [FERROUI-WASM-NATIVE].
const { test, expect, scaledTimeout, expectSource, typeSource, editorValue } = require("./helpers");
const { openPlayground, runOnFerroUi, accessibleApp, clickControl, expectNoProblems } = require("./ferroui");

const SHARED = ["Orrery", "SQLite database", "Counter app", "Hello", "Language tour", "Test with fakes", "Effects & match", "Call the page", "Call a library"];
const SYNTAXES = {
  ml: { file: "main.ospml", own: /^controls deck = Ui::column \[$/m, start: /^main \(\) = showInPage \(.+\)$/m },
  dart: { file: "main.dart", own: /^controls\(deck\) => Ui\.column\(\[$/m, start: /^void main\(\) => showInPage\(.+\);$/m },
  osp: { file: "main.osp", own: /^fn controls\(deck\) = Ui::column\(\[$/m, start: /^fn main\(\) = showInPage\(.+\)$/m },
  py: { file: "main.py", own: /^def controls\(deck\):$/m, start: /^def main\(\):\n    return showInPage\(.+\)$/m },
};

const choose = (page, name) => page.locator("#presets").getByRole("button", { name, exact: true }).click();

async function openIn(page, syntax) {
  const problems = await openPlayground(page);
  await page.locator(`#flavor-${syntax}`).click();
  await expect(page.locator("#source-filename")).toHaveText(SYNTAXES[syntax].file);
  return problems;
}

/** Runs the example `name` and reads what it printed, or what reached the page. */
async function printed(page, name, text, place = "#output-text") {
  await choose(page, name);
  await expect(page.locator('#presets [aria-pressed="true"]'), "the open example is the one marked").toHaveText(name);
  await page.mouse.move(0, 0);
  await page.locator("#presets").getByRole("button", { name, exact: true }).hover();
  await expect(page.locator("#about > :visible"), "one text says what it is").toHaveCount(1);
  await expect(page.locator("#about > :visible")).toContainText(/Change it: .*Run/);
  await page.locator("#btn-run").click();
  await expect(page.locator(place), `${name} is in front of the reader`).toBeVisible({ timeout: scaledTimeout(30_000) });
  await expect(page.locator(place), name).toContainText(text, { timeout: scaledTimeout(30_000) });
}

/** The code on show is where the open app starts: without its `main`, no app starts. */
async function expectStartsIn(page, file, start) {
  await expectSource(page, start);
  await typeSource(page, (await editorValue(page)).replace(start, ""));
  await page.locator("#btn-run").click();
  await expect(page.locator("#ferroui-status")).toHaveText("This program drew nothing. What it printed is in the Output tab.", { timeout: scaledTimeout(60_000) });
  await expect(page.locator("#ferroui-host iframe"), "no app starts").toHaveCount(0);
}

for (const [syntax, { file, own, start }] of Object.entries(SYNTAXES)) {
  test(`${file} opens on Orrery, written in its own syntax, and it runs`, async ({ page }) => {
    test.setTimeout(scaledTimeout(90_000));
    const problems = await openIn(page, syntax);
    await expect(page.locator("#presets button")).toHaveText(SHARED);
    await expectSource(page, own);
    await runOnFerroUi(page);
    const host = await accessibleApp(page);
    await expect(host).toContainText(/\d+ \w+ 2027[\s\S]*Saturn is/, { timeout: scaledTimeout(15_000) });
    await expect(host).toContainText("30 days a second");
    await clickControl(page, host, "Pause");
    await expect(host.getByRole("button", { name: "Play", exact: true })).toBeAttached();
    expectNoProblems(problems);
    await expectStartsIn(page, file, start);
  });

  test(`${file} keeps every control of Orrery on a phone's screen`, async ({ page }) => {
    test.setTimeout(scaledTimeout(90_000));
    await page.setViewportSize({ width: 390, height: 844 });
    await openIn(page, syntax);
    await expectSource(page, own);
    await runOnFerroUi(page);
    const host = await accessibleApp(page);
    const pane = await page.locator("#ferroui-host").boundingBox();
    for (const name of ["Pause", "Back 30 days", "Forward 30 days", /30 days a second/, /Choose a moment/]) {
      const control = host.locator("button, select, [role=button], [role=combobox]").filter({ hasText: name }).or(host.getByLabel(name)).first();
      await expect(control, String(name)).toBeAttached({ timeout: scaledTimeout(15_000) });
      const box = await control.boundingBox();
      expect(box.x, `${name} starts on the screen`).toBeGreaterThanOrEqual(pane.x);
      expect(box.x + box.width, `${name} ends on the screen`).toBeLessThanOrEqual(pane.x + pane.width);
    }
  });

  test(`${file} has the same counter, which counts and resets`, async ({ page }) => {
    test.setTimeout(scaledTimeout(90_000));
    const problems = await openIn(page, syntax);
    await choose(page, "Counter app");
    await expectSource(page, /Osprey on FerroUI/);
    await expectSource(page, start);
    await expect(page.locator("#source-filename")).toHaveText(file);
    await runOnFerroUi(page);
    const host = await accessibleApp(page);
    for (const [name, count] of [["Add one", 1], ["Add one", 2], ["Reset", 0]]) {
      await clickControl(page, host, name);
      await expect(host).toContainText(`Clicked ${count} times`, { timeout: scaledTimeout(15_000) });
    }
    expectNoProblems(problems);
  });

  test(`${file} has the same short examples, which print the same`, async ({ page }) => {
    test.setTimeout(scaledTimeout(90_000));
    const problems = await openIn(page, syntax);
    await printed(page, "Hello", /^Hello.*WebAssembly! 40 \+ 2 = 42/);
    await printed(page, "Test with fakes", "# tests=3 passed=3 failed=0 skipped=0");
    await printed(page, "Effects & match", /\[INFO\] compiled in your browser\n\[ALERT\] zero server round-trips/);
    await printed(page, "Call the page", "[render] ready", "#ferroui-host");
    await printed(page, "Call a library", /^FerroUI answered from C: version 1\nFingerprint of its functions: -?\d+/);
    expectNoProblems(problems);
  });
}
