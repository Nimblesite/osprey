// [PLAYGROUND-ENTRY-POINT] The code on show in the playground holds the entry point of every example, in every syntax, and no
// file the reader cannot see has one.
const { test, expect, expectSource, editorValue } = require("./helpers");
const { openPlayground } = require("./ferroui");

const MAIN = {
  ml: /^main \(\) =/m,
  dart: /^void main\(\)/m,
  osp: /^fn main\(\) =/m,
  py: /^def main\(\):$/m,
  clj: /^\(defn -main \[\]$/m,
};
const COUNT = { ml: 9, dart: 9, osp: 9, py: 9, clj: 7 };
const ANY_MAIN = new RegExp(Object.values(MAIN).map((main) => main.source).join("|"), "m");

async function expectMainShown(page, button, main) {
  const before = await editorValue(page);
  await button.click();
  const name = await button.textContent();
  await expect(button, `${name} is open`).toHaveAttribute("aria-pressed", "true");
  if (name !== "Orrery") await expect.poll(() => editorValue(page), { message: `${name} is on show` }).not.toBe(before);
  await expectSource(page, main);
  const source = await editorValue(page);
  expect(source.match(new RegExp(main.source, "gm")), `${name} has one entry point`).toHaveLength(1);
}

for (const [syntax, main] of Object.entries(MAIN)) {
  test(`every example in ${syntax} shows its entry point`, async ({ page }) => {
    await openPlayground(page);
    await page.locator(`#flavor-${syntax}`).click();
    const buttons = page.locator("#presets button");
    await expect(buttons).toHaveCount(COUNT[syntax]);
    for (const button of (await buttons.all()).reverse()) await expectMainShown(page, button, main);
  });
}

test("no file behind an example holds an entry point", async ({ request }) => {
  for (const app of ["orrery", "counter"]) {
    for (const syntax of ["ml", "dart", "osp", "py"]) {
      const [manifest, files] = await (await request.get(`/wasm/build/${app}-${syntax}.json`)).json();
      const entry = /^entry = "(main\.\w+)"$/m.exec(manifest)[1];
      const holders = files.filter(([path, text]) => !path.includes("/") && ANY_MAIN.test(text)).map(([path]) => path);
      expect(holders, `${app} in ${syntax}`).toEqual([entry]);
    }
  }
});
