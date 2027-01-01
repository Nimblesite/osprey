// The playground with an app on FerroUI in it [FERROUI-WASM], shared by the specs that run one.
const { expect, scaledTimeout, collectProblems } = require("./helpers");

async function openPlayground(page) {
  const problems = collectProblems(page, "playground");
  await page.goto("/playground/");
  await expect(page.locator("#banner")).toContainText("Compiler ready in your browser", {
    timeout: scaledTimeout(45_000),
  });
  return problems;
}

const expectTab = (page, tab, limit) =>
  expect(page.locator(`#tab-${tab}`)).toHaveAttribute("aria-selected", "true", { timeout: scaledTimeout(limit) });

async function runOnFerroUi(page) {
  // So the status read below is this run's, not the last one's.
  await page.locator("#ferroui-status").evaluate((el) => { el.textContent = ""; });
  await page.locator("#btn-run").click();
  await expectTab(page, "ferroui", 60_000);
  await expect(page.locator("#ferroui-status")).toContainText("FerroUI running", { timeout: scaledTimeout(60_000) });
}

/** FerroUI's app on the page, its controls and words readable through the browser's accessibility tree. */
async function accessibleApp(page) {
  const host = page.frameLocator("#ferroui-host iframe").locator("#app");
  await expect(host.locator("canvas").first()).toBeVisible({ timeout: scaledTimeout(30_000) });
  const enable = host.getByRole("button", { name: "Enable accessibility" });
  await expect(enable).toBeAttached({ timeout: scaledTimeout(15_000) });
  await enable.evaluate((el) => el.click());
  return host;
}

/**
 * Presses the middle of a FerroUI control, where its accessible twin says it is drawn. One scrolled out of a phone's
 * short pane is pressed through that twin, as VoiceOver does.
 */
async function clickControl(page, host, name) {
  const control = host.getByRole("button", { name, exact: true });
  await expect(control).toBeAttached({ timeout: scaledTimeout(15_000) });
  const [box, pane] = [await control.boundingBox(), await page.locator("#ferroui-host").boundingBox()];
  expect(box, `${name} is drawn`).toBeTruthy();
  const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
  if (y < pane.y + pane.height) await page.mouse.click(x, y);
  else await control.evaluate((el) => el.click());
}

function expectNoProblems(problems) {
  expect(problems.pageErrors, "uncaught page errors").toEqual([]);
  expect(problems.consoleErrors, "console errors").toEqual([]);
  expect(problems.failedRequests, "failed requests").toEqual([]);
}

module.exports = { openPlayground, expectTab, runOnFerroUi, accessibleApp, clickControl, expectNoProblems };
