// What the playground opens on [FERROUI-WASM-NATIVE]: Orrery, an Osprey Native app compiled in the page and drawn by FerroUI.
// A site without FerroUI's library or the app's bundle fails every test here.
const { test, expect, scaledTimeout, expectSource, typeSource, editorValue, expectNoSidewaysScroll } = require("./helpers");
const { appOpened, openPlayground, runOnFerroUi, accessibleApp, clickControl, expectNoProblems } = require("./ferroui");

const DAY = /\d{1,2} [A-Z][a-z]+ \d{4}/;
const MS_PER_DAY = 86_400_000;
// The scene is 900 by 640 units with the Sun in the middle. Neptune is straight to its right as 2027 starts.
const SCENE_WIDTH = 900;
const SCENE_HEIGHT = 640;
const SUN = { x: 450, y: 320 };
const NEPTUNE = { from: 301, angle: -0.04, perDay: (2 * Math.PI) / 60_190 };

/** Where Neptune stands in the scene on the day shown. */
async function neptuneAt(host) {
  const angle = NEPTUNE.angle - ((await shownDay(host) - Date.UTC(2027, 0, 1)) / MS_PER_DAY) * NEPTUNE.perDay;
  return { x: SUN.x + NEPTUNE.from * Math.cos(angle), y: SUN.y + NEPTUNE.from * Math.sin(angle) };
}

/** Where a point of the scene is on the page: the whole scene is in the middle of the room over the words. */
async function skyPlace(page, host) {
  const pane = await page.frameLocator("#ferroui-host iframe").locator("canvas").first().boundingBox();
  const room = (await host.getByText(DAY).first().boundingBox()).y - pane.y - 10;
  const unit = Math.min(pane.width / SCENE_WIDTH, room / SCENE_HEIGHT);
  const [left, top] = [(pane.width - SCENE_WIDTH * unit) / 2, (room - SCENE_HEIGHT * unit) / 2];
  return ({ x, y }) => [pane.x + left + x * unit, pane.y + top + y * unit];
}

const shownDay = async (host) => Date.parse(`${DAY.exec(await host.innerText())[0]} UTC`);

async function openOrrery(page) {
  const problems = await openPlayground(page);
  await expectSource(page, /Orrery: the real solar system, in Osprey Native/);
  await expect(page.locator("#source-filename")).toHaveText("main.ospml");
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

async function expectNightSky(page) {
  const picture = await appPicture(page);
  expect(picture.colours, "the sun's glow, eight planets and their wakes").toBeGreaterThan(300);
  expect(picture.night, "a night sky around them").toBeGreaterThan(0.4);
  expect(picture.sunny, "the sun is lit").toBeGreaterThan(20);
}

async function exerciseTimeControls(page, host) {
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
}

test("the playground opens on Orrery, whose planets move, stop and go where its controls send them @safari", async ({ page }) => {
  test.setTimeout(scaledTimeout(90_000));
  const { problems, host } = await openOrrery(page);
  await expectNightSky(page);
  const first = await shownDay(host);
  expect(first).toBeGreaterThanOrEqual(Date.UTC(2027, 0, 1));
  await expect.poll(() => shownDay(host), { message: "days pass by themselves" }).toBeGreaterThan(first + 5 * MS_PER_DAY);
  await exerciseTimeControls(page, host);
  await expectNoSidewaysScroll(page);
  expectNoProblems(problems);
});

/** The lowest control of the app ends inside it, under a sky that keeps its room, and a mouse wheel moves nothing. */
async function expectFits(page, host, isMobile) {
  const pane = await page.locator("#ferroui-host").boundingBox();
  const top = async (place) => (await place.boundingBox()).y;
  const lowest = host.getByLabel("Speed").or(host.getByText("30 days a second")).last();
  const bottom = async () => { const box = await lowest.boundingBox(); return pane.y + pane.height - box.y - box.height; };
  await expect.poll(bottom, { message: "the room under the lowest control" }).toBeGreaterThanOrEqual(0);
  await expect.poll(bottom, { message: "the controls are at the bottom" }).toBeLessThan(40);
  expect(await top(host.getByText(DAY).first()) - pane.y, "the sky keeps its room").toBeGreaterThan(pane.height * 0.3);
  const before = await top(lowest);
  await page.mouse.move(pane.x + pane.width / 2, pane.y + pane.height / 2);
  if (!isMobile) await page.mouse.wheel(0, 400);
  await page.waitForTimeout(300);
  expect(await top(lowest), "a wheel moves nothing").toBe(before);
}

test("all of Orrery fits its window at every size, and nothing in it scrolls @safari", async ({ page, isMobile }) => {
  test.setTimeout(scaledTimeout(90_000));
  await page.setViewportSize({ width: 1440, height: 900 });
  const { host } = await openOrrery(page);
  await clickControl(page, host, "Pause");
  for (const [width, height] of [[1440, 900], [1280, 620], [1000, 1100], [390, 844]]) {
    await test.step(`${width} by ${height}`, async () => {
      await page.setViewportSize({ width, height });
      if (width <= 768) await page.getByRole("tab", { name: "App" }).click();
      await expectFits(page, host, isMobile);
    });
  }
});

test("pressing a planet in the sky follows it @safari", async ({ page }) => {
  test.setTimeout(scaledTimeout(90_000));
  const { problems, host } = await openOrrery(page);
  await expect(host).toContainText("Saturn is");
  await clickControl(page, host, "Pause");
  const place = await skyPlace(page, host);
  await page.mouse.click(...place(await neptuneAt(host)));
  await expect(host).toContainText("Neptune is");
  await expect(host).toContainText("Found by arithmetic before anyone saw it.");
  await page.mouse.click(...place({ x: 20, y: 20 }));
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
  await page.goto("/playground/");
  await expectSource(page, /Orrery/);
  await expect(page.locator("#output-text")).toContainText(/FerroUI did not load from .*\/wasm\/build\/ferroui\//, { timeout: scaledTimeout(60_000) });
  await expect(page.locator("#banner")).toHaveText("Could not run main.ospml.");
  await expect(page.locator("#btn-run")).toBeEnabled();

  await page.route("**/wasm/build/orrery-ml.json*", (route) => route.fulfill({ status: 404, body: "Not Found" }));
  await page.reload();
  await expect(page.locator("#banner")).toContainText("Could not load Orrery.");
  await expect(page.locator("#output-text")).toContainText("not available on this site (HTTP 404)");
});

test("the page compiles and runs Orrery by itself, and leaves the keyboard to the reader @safari", async ({ page }) => {
  const problems = await openPlayground(page);
  await expect(page.locator("#tab-ferroui")).toHaveAttribute("aria-selected", "true");
  await expect(page.locator("#banner")).toHaveText("Compiled main.ospml and mounted FerroUI on WebAssembly.");
  await page.waitForTimeout(500); // FerroUI's first frames
  expect(await page.evaluate(() => document.activeElement.tagName)).toBe("BODY");
  await expect(await accessibleApp(page)).toContainText(DAY, { timeout: scaledTimeout(15_000) });
  expectNoProblems(problems);
});

test("what the reader does first wins over the run the page starts by itself", async ({ page }) => {
  let release;
  const held = new Promise((resolve) => { release = resolve; });
  await page.route(/osprey-browser\.wasm/, async (route) => { await held; await route.continue(); });
  await page.goto("/playground/");
  await expectSource(page, /Orrery/);
  await page.locator("#presets").getByRole("button", { name: "Hello", exact: true }).click();
  await page.locator("#btn-run").click();
  release();
  await expect(page.locator("#output-text")).toContainText("Hello, WebAssembly!", { timeout: scaledTimeout(45_000) });
  await page.waitForTimeout(1_000);
  await expect(page.locator("#ferroui-host iframe")).toHaveCount(0);
});

for (const [what, file] of [["compiler", /osprey-browser\.wasm/], ["FerroUI library", /ferroui_osprey_browser\.wasm/]]) {
  test(`a ${what} whose download was cut short is fetched again, and Orrery still opens`, async ({ page }) => {
    let served = 0;
    await page.route(file, async (route) => {
      served += 1;
      if (served > 1) return route.continue();
      const body = (await (await route.fetch()).body()).subarray(0, 4_849_659);
      return route.fulfill({ contentType: "application/wasm", body });
    });
    await page.goto("/playground/");
    await appOpened(page);
    expect(served, "the cut-off file and a whole one").toBeGreaterThan(1);
  });
}

test("the editor holds Orrery when Monaco takes over a textarea the browser has emptied @safari", async ({ page }) => {
  let release;
  const held = new Promise((resolve) => { release = resolve; });
  await page.route(/monaco.*editor\.main/, async (route) => { await held; await route.continue(); });
  await page.goto("/playground/", { waitUntil: "domcontentloaded" });
  await expect(page.locator("#source-code")).toHaveValue(/Orrery/);
  // What a browser does when it restores a page's form, with no event to hear.
  await page.locator("#source-code").evaluate((el) => { el.value = ""; });
  release();
  await appOpened(page);
  await expectSource(page, /Orrery: the real solar system/);
});

test("a spinner covers the output while the page loads, compiles and starts an app, and no longer @safari", async ({ page }) => {
  let release;
  const held = new Promise((resolve) => { release = resolve; });
  await page.route(/osprey-browser\.wasm/, async (route) => { await held; await route.continue(); });
  await page.goto("/playground/");
  const spinner = page.locator("#spinner");
  await expect(spinner).toBeVisible();
  await expect(spinner).toHaveText("loading…");
  release();
  await expect(spinner).toHaveText("compiling & running…", { timeout: scaledTimeout(30_000) });
  await appOpened(page);
  await expect(spinner).toBeHidden();
});

test("Run covers the app with the spinner until the next one has started", async ({ page }) => {
  await openPlayground(page);
  await page.locator("#btn-run").click();
  await expect(page.locator("#spinner")).toBeVisible();
  await appOpened(page);
  await expect(page.locator("#spinner")).toBeHidden();
});

test("Run covers the database with the spinner until the next one is there @safari", async ({ page }) => {
  const totals = page.locator(".database-totals");
  await page.goto("/playground/#example/sqlite");
  await expect(totals).toContainText("SQLite gets the same totals.", { timeout: scaledTimeout(60_000) });
  await expect(page.locator("#spinner")).toBeHidden();
  await page.locator("#btn-run").click();
  await expect(page.locator("#spinner")).toBeVisible();
  await expect(page.locator("#spinner")).toBeHidden({ timeout: scaledTimeout(60_000) });
  await expect(totals).toContainText("SQLite gets the same totals.");
});

const aboutText = (page) => page.getByRole("region", { name: "About this example" });
const exampleButton = (page, name) => page.locator("#presets").getByRole("button", { name, exact: true });

test("the page is split down the middle, and says what Orrery is, which libraries it uses and how to change it", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await openPlayground(page);
  const divider = await page.locator("#splitter").boundingBox();
  expect(Math.abs(divider.x + divider.width / 2 - 720), "the divider's distance from the middle").toBeLessThan(15);
  const about = aboutText(page);
  await exampleButton(page, "Orrery").hover();
  await expect(about).toContainText("Osprey Native");
  await expect(about).toContainText("Use other libraries:");
  await expect(about.getByRole("link", { name: "the package manager" })).toBeVisible();
  const overflow = (id) => page.locator(id).evaluate((el) => el.scrollWidth - el.clientWidth);
  expect(await overflow("#presets"), "every example's button is in view").toBeLessThanOrEqual(0);
  expect((await page.locator("#editor").boundingBox()).height, "the code keeps its room").toBeGreaterThan(400);
  await typeSource(page, 'print "mine"\n');
  await page.mouse.move(0, 0);
  await expect(about, "the reader's own program has no such text").toBeHidden();
});

test("an example's text shows only under a hovered button, and moves and covers nothing else", async ({ page }) => {
  await openPlayground(page);
  const box = (selector) => page.locator(selector).first().boundingBox();
  const [row, code, pane] = [await box(".playground-files"), await box("#editor"), await box(".playground-pane")];
  await expect(aboutText(page)).toBeHidden();
  expect(Math.abs(code.y - row.y - row.height), "nothing lies between the buttons and the code").toBeLessThan(2);
  for (const name of ["Orrery", "Call a library", "Effects & match"]) {
    await exampleButton(page, name).hover();
    await expect(page.locator("#about > :visible")).toHaveAttribute("data-example", name);
    const text = await box("#about");
    expect(text.y, "it covers no button").toBeGreaterThanOrEqual(row.y + row.height);
    expect(text.x + text.width, "it stays on its side of the divider").toBeLessThanOrEqual(pane.x + pane.width);
    expect(await box("#editor"), "the code does not move").toEqual(code);
  }
  await expectSource(page, /Orrery/);
  await page.mouse.move(pane.x + 300, pane.y + pane.height - 20);
  await expect(aboutText(page)).toBeHidden();
});

test("an example's text stays while the mouse is on it, shows for the keyboard, and Escape puts it away", async ({ page }) => {
  await openPlayground(page);
  await exampleButton(page, "Orrery").hover();
  const link = aboutText(page).getByRole("link", { name: "the package manager" });
  await link.hover();
  await page.waitForTimeout(600); // longer than the text takes to go
  await expect(link).toBeVisible();
  await page.mouse.move(0, 0);
  await expect(link).toBeHidden();
  await exampleButton(page, "Orrery").focus();
  await page.keyboard.press("Tab");
  await expect(aboutText(page)).toContainText("Sales that you can query.");
  await page.keyboard.press("Escape");
  await expect(aboutText(page)).toBeHidden();
});

test("on a phone About opens the text over the code, and Close gives the code back @safari", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await openPlayground(page);
  const about = page.locator("#about");
  await expect(about).toBeHidden();
  await page.getByRole("button", { name: "About", exact: true }).click();
  await expect(about).toContainText("The solar system, drawn by libraries.");
  await expect(about).toBeInViewport({ ratio: 0.9 });
  await page.getByRole("button", { name: "Close", exact: true }).click();
  await expect(about).toBeHidden();
  await expectNoSidewaysScroll(page);
});
