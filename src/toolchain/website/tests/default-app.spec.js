// What the playground opens on [FERROUI-WASM-NATIVE]: Orrery, an Osprey Native app compiled in the page and drawn by FerroUI.
// A site without FerroUI's library or the app's bundle fails every test here.
const { test, expect, scaledTimeout, expectSource, typeSource, editorValue, expectNoSidewaysScroll } = require("./helpers");
const { openPlayground, runOnFerroUi, accessibleApp, clickControl, expectNoProblems } = require("./ferroui");

const DAY = /\d{1,2} [A-Z][a-z]+ \d{4}/;
const MS_PER_DAY = 86_400_000;
// The scene is 900 by 640 units with the Sun in the middle; on the days shown, Neptune is straight to its right.
const SCENE_WIDTH = 900;
const NEPTUNE = { x: 751, y: 308 };

const shownDay = async (host) => Date.parse(`${DAY.exec(await host.innerText())[0]} UTC`);

async function openOrrery(page) {
  const problems = await openPlayground(page);
  await expectSource(page, /Orrery: the real solar system, in Osprey Native/);
  await expect(page.locator("#source-filename")).toHaveText("main.ospml");
  await runOnFerroUi(page);
  const host = await accessibleApp(page);
  await expect(host).toContainText(DAY, { timeout: scaledTimeout(15_000) });
  return { problems, host };
}

/** The colours in a picture of what the browser shows of the app, and how much of it is the night sky's. */
async function appPicture(page) {
  const png = (await page.frameLocator("#ferroui-host iframe").locator("canvas").first().screenshot()).toString("base64");
  return page.evaluate(async (data) => {
    const bytes = Uint8Array.from(atob(data), (c) => c.charCodeAt(0));
    const image = await createImageBitmap(new Blob([bytes], { type: "image/png" }));
    const context = Object.assign(document.createElement("canvas"), { width: image.width, height: image.height }).getContext("2d");
    context.drawImage(image, 0, 0);
    const pixels = new Uint32Array(context.getImageData(0, 0, image.width, image.height).data.buffer);
    const night = pixels.filter((p) => (p & 255) < 20 && ((p >> 8) & 255) < 20 && ((p >> 16) & 255) < 40).length;
    const sunny = pixels.filter((p) => (p & 255) > 240 && ((p >> 8) & 255) > 190 && ((p >> 16) & 255) > 90).length;
    return { colours: new Set(pixels).size, night: night / pixels.length, sunny };
  }, png);
}

test("the playground opens on Orrery, whose planets move, stop and go where its controls send them @safari", async ({ page }) => {
  test.setTimeout(scaledTimeout(90_000));
  const { problems, host } = await openOrrery(page);

  const picture = await appPicture(page);
  expect(picture.colours, "the sun's glow, eight planets and their wakes").toBeGreaterThan(300);
  expect(picture.night, "a night sky around them").toBeGreaterThan(0.4);
  expect(picture.sunny, "the sun is lit").toBeGreaterThan(20);

  const first = await shownDay(host);
  expect(first).toBeGreaterThanOrEqual(Date.UTC(2027, 0, 1));
  await expect.poll(() => shownDay(host), { message: "days pass by themselves" }).toBeGreaterThan(first + 5 * MS_PER_DAY);

  await clickControl(page, host, "Pause");
  await expect(host.getByRole("button", { name: "Play", exact: true })).toBeAttached();
  const paused = await shownDay(host);
  await page.waitForTimeout(500);
  expect(await shownDay(host), "a paused sky stands still").toBe(paused);

  await clickControl(page, host, "Forward 30 days");
  await expect.poll(() => shownDay(host)).toBe(paused + 30 * MS_PER_DAY);
  await clickControl(page, host, "Back 30 days");
  await expect.poll(() => shownDay(host)).toBe(paused);
  await clickControl(page, host, "Play");
  await expect.poll(() => shownDay(host), { message: "Play starts time again" }).toBeGreaterThan(paused);
  await expectNoSidewaysScroll(page);
  expectNoProblems(problems);
});

test("pressing a planet in the sky follows it @safari", async ({ page }) => {
  test.setTimeout(scaledTimeout(90_000));
  const { problems, host } = await openOrrery(page);
  await expect(host).toContainText("Saturn is");
  await clickControl(page, host, "Pause");
  const sky = await page.frameLocator("#ferroui-host iframe").locator("canvas").first().boundingBox();
  const unit = sky.width / SCENE_WIDTH;
  await page.mouse.click(sky.x + NEPTUNE.x * unit, sky.y + NEPTUNE.y * unit);
  await expect(host).toContainText("Neptune is");
  await expect(host).toContainText("Found by arithmetic before anyone saw it.");
  await page.mouse.click(sky.x + 20 * unit, sky.y + 20 * unit);
  await page.waitForTimeout(300);
  await expect(host, "empty sky keeps the planet followed").toContainText("Neptune is");
  expectNoProblems(problems);
});

test("an edit to the view is in the app at the next Run, a mistake is named, and Reset brings the original back", async ({ page }) => {
  test.setTimeout(scaledTimeout(120_000));
  const { problems, host } = await openOrrery(page);
  const original = await editorValue(page);
  await typeSource(page, original.replace('"Forward 30 days"', '"Leap ahead"'));
  await runOnFerroUi(page);
  await accessibleApp(page);
  await expect(host.getByRole("button", { name: "Leap ahead", exact: true })).toBeAttached({ timeout: scaledTimeout(15_000) });
  await expect(host.getByRole("button", { name: "Forward 30 days" })).toHaveCount(0);

  await typeSource(page, original.replace("orrery::Forward)", "orrery::Sideways)"));
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text .error-line").first()).toContainText("main.ospml:", { timeout: scaledTimeout(60_000) });

  await page.locator("#btn-reset").click();
  await expectSource(page, original);
  await runOnFerroUi(page);
  expectNoProblems(problems);
});

test("a program written over Orrery runs by itself, and undoing that brings Orrery back @safari", async ({ page }) => {
  test.setTimeout(scaledTimeout(90_000));
  await openPlayground(page);
  await expectSource(page, /Orrery/);
  const original = await editorValue(page);
  await typeSource(page, 'print "my own ${6 * 7}"\n');
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toHaveText(/^my own 42/, { timeout: scaledTimeout(30_000) });
  await typeSource(page, original);
  await runOnFerroUi(page);
  await expect(await accessibleApp(page)).toContainText(DAY, { timeout: scaledTimeout(15_000) });
});

test("without FerroUI's library the page says what did not load, and without the app's bundle what is missing", async ({ page }) => {
  await page.route("**/wasm/build/ferroui/ferroui-loader.js*", (route) => route.fulfill({ status: 404, body: "Not Found" }));
  await openPlayground(page);
  await expectSource(page, /Orrery/);
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText(/FerroUI did not load from .*\/wasm\/build\/ferroui\//, { timeout: scaledTimeout(60_000) });
  await expect(page.locator("#banner")).toHaveText("Could not run main.ospml.");
  await expect(page.locator("#btn-run")).toBeEnabled();

  await page.route("**/wasm/build/orrery.json*", (route) => route.fulfill({ status: 404, body: "Not Found" }));
  await page.reload();
  await expect(page.locator("#banner")).toContainText("Could not load Orrery.");
  await expect(page.locator("#output-text")).toContainText("not available on this site (HTTP 404)");
});
