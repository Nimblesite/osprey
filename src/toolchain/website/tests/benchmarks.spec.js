// The benchmarks page: its run menu, its tables at every width, and the guide that quotes its figures.
const fs = require("node:fs");
const path = require("node:path");
const { test, expect } = require("./helpers");

const proseOffsets = (elements) => elements.map((element) => {
  const { x, width } = element.getBoundingClientRect();
  return Math.abs(x + width / 2 - window.innerWidth / 2);
});

const RUNS = path.resolve(__dirname, "../../benchmarks/results/runs");
const benchmarkRuns = Object.fromEntries(fs.readdirSync(RUNS).map((file) => [path.basename(file, ".json"), JSON.parse(fs.readFileSync(path.join(RUNS, file), "utf8"))]));
const benchmarks = benchmarkRuns["2026-12-26-intel-xeon-processor-2-10ghz-4-cores-virtual-machine"];

// Languages with programs but no run yet: an empty column in each run that compares languages, until a run measures them.
const measuredIn = (run) => [...new Set(Object.values(run.cases).flatMap((cells) => Object.keys(cells)))];
const nativeIn = (run) => measuredIn(run).filter((l) => !l.endsWith("wasm"));
const UNMEASURED = Object.entries({ blood: "Blood", rattle: "Rattle" }).filter(([l]) => !Object.values(benchmarkRuns).some((run) => measuredIn(run).includes(l))).map(([, label]) => label);
const waitingIn = (run) => (new Set(nativeIn(run).map((l) => l.split("-")[0])).size > 1 ? UNMEASURED : []);
const NO_FIGURE = "not measured yet";

// A language without a version has no figure either: a dash in every cell, and no programs.
async function expectNoFigures(table, label) {
  const cells = await table.evaluate((t, name) => {
    const index = [...t.querySelectorAll("thead th")].findIndex((th) => th.textContent.startsWith(name));
    const rows = [...t.querySelectorAll("tbody tr")];
    const own = index < 0 ? rows.filter((tr) => tr.cells[0].textContent.startsWith(name)).flatMap((tr) => [...tr.cells].slice(1)) : rows.map((tr) => tr.cells[index]);
    return own.map((td) => td.textContent.trim());
  }, label);
  expect(cells.length, `${label} has cells`).toBeGreaterThan(0);
  expect(cells.filter((text) => !["—", "0"].includes(text)), `${label} shows no figure`).toEqual([]);
}

// Every benchmark table names the machine, the Osprey commit and each language's version.
async function expectLabelledTables(panel, count, run = benchmarks) {
  await expect(panel).toHaveCount(1);
  await expect(panel.locator("table:visible")).toHaveCount(count);
  const captions = panel.locator(".bench-caption:visible:has(+ .bench)");
  await expect(captions).toHaveCount(count);
  for (const caption of await captions.all()) {
    for (const fact of [`CPU ${run.cpu}`, `OS ${run.os}`, run.tools.Osprey ? `Osprey commit ${run.tools.Osprey}` : "Osprey not in this run", `Run ${run.date}`]) await expect(caption).toContainText(fact);
    if (run.tools.Osprey && !run.unpublished) await expect(caption.getByRole("link", { name: run.tools.Osprey })).toHaveAttribute("href", `https://github.com/Nimblesite/osprey/commit/${run.tools.Osprey}`);
  }
  for (const table of await panel.locator("table:visible").all()) {
    const columns = await table.locator("th.num:not(:text-is('Programs'))").allTextContents();
    const rows = await table.locator("tbody td:first-child:has(.sd)").allTextContents();
    expect(columns.length).toBeGreaterThan(0);
    const names = [...columns, ...rows], waiting = names.some((name) => name.includes("(wasm)")) ? [] : waitingIn(run);
    expect(names.filter((name) => name.endsWith(NO_FIGURE)), "only languages that no run measured lack a version").toEqual(waiting.map((label) => label + NO_FIGURE));
    for (const label of waiting) await expectNoFigures(table, label);
    for (const name of names.filter((one) => !one.endsWith(NO_FIGURE))) expect(Object.values(run.tools).some((version) => name.endsWith(version)), `${name} names its version`).toBe(true);
  }
}

for (const width of [1200, 1280, 1440, 1680, 1920]) {
  test(`benchmark columns fit beside the documentation sidebar at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/benchmarks/");
    await page.evaluate(() => document.fonts.ready);
    const sidebar = page.locator(".docs-nav-desktop");
    const current = sidebar.getByRole("link", { name: "Benchmarks", exact: true });
    await expect(current).toHaveAttribute("aria-current", "page");
    await expect(current).toBeInViewport({ ratio: 1 });
    const rail = await sidebar.boundingBox();
    const centers = await page.locator(".prose > :is(h1, p), .prose [role=tabpanel]:not([hidden]) > :is(h2, p)").evaluateAll(proseOffsets);
    expect(Math.max(...centers), "benchmark prose must be centered in the viewport").toBeLessThanOrEqual(2);
    const tabs = page.getByRole("tablist", { name: "Benchmark results" });
    const panel = page.getByRole("tabpanel");
    const cases = Object.keys(benchmarks.cases).length;

    await expect(tabs.getByRole("tab")).toHaveText(["Compare", "Time", "Memory", "WebAssembly"]);
    await expect(tabs.getByRole("tab", { name: "Compare" })).toHaveAttribute("aria-selected", "true");
    const relative = panel.locator("table:visible");
    for (const text of ["Compared with", "Programs", "Osprey (ARC)", "Osprey (GC)", "Osprey (ownership)", "Rust", "Haskell"]) {
      await expect(relative).toContainText(text);
    }
    const [table, title] = await Promise.all([relative.boundingBox(), panel.locator(".bench-caption:visible").boundingBox()]);
    expect(Math.abs(table.x - title.x), "the table lines up with its label").toBeLessThanOrEqual(2);
    await checkLabels(1);

    await tabs.getByRole("tab", { name: "Compare" }).focus();
    await page.keyboard.press("ArrowRight");
    await expect(tabs.getByRole("tab", { name: "Time" })).toBeFocused();
    await checkFigures(/mean .*median .*standard deviation .*measured \d{4}-\d{2}-\d{2}/);
    await expect(panel.locator("td.col-osprey .sd:visible").first()).toHaveText(/^±\d/);
    await tabs.getByRole("tab", { name: "Memory" }).click();
    await checkFigures(/peak live allocation size \d+ bytes/);
    await tabs.getByRole("tab", { name: "WebAssembly" }).click();
    await checkLabels(2);

    await sidebar.getByRole("link", { name: "Releases", exact: true }).click();
    await expect(page).toHaveURL(/\/docs\/releases\/$/);

    async function checkFigures(tooltip) {
      await checkLabels(1);
      const figures = panel.locator("table:visible");
      await expect(current).toBeInViewport({ ratio: 1 });
      expect((await figures.boundingBox()).x).toBeGreaterThan(rail.x + rail.width);
      expect(await figures.evaluate((t) => t.clientWidth / t.closest("article").clientWidth)).toBeGreaterThan(0.95);
      await expect(figures.locator("tbody tr")).toHaveCount(cases);
      await expect(figures.locator("td.col-osprey").first()).toHaveAttribute("title", tooltip);
    }

    async function checkLabels(count) {
      await expectLabelledTables(panel, count);
      for (const shown of await panel.locator("table:visible").all()) {
        const [inner, outer] = await shown.evaluate(t => [t.scrollWidth - t.clientWidth, t.parentElement.scrollWidth - t.parentElement.clientWidth]);
        expect(Math.max(0, inner, outer), "every benchmark column must fit without horizontal scrolling").toBe(0);
        const bounds = await shown.locator("th:last-child").boundingBox();
        expect(bounds.x).toBeGreaterThanOrEqual(0);
        expect(bounds.x + bounds.width).toBeLessThanOrEqual(width);
      }
    }
  });
}

for (const viewport of [{ width: 390, height: 844 }, { width: 1280, height: 900 }]) {
  test(`the run menu switches every benchmark table at ${viewport.width}px @safari`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.goto("/benchmarks/");
    const menu = page.getByRole("combobox", { name: "Run" });
    const panel = page.getByRole("tabpanel");
    await expect(menu.locator("option")).toHaveCount(Object.keys(benchmarkRuns).length);
    for (const [name, run] of Object.entries(benchmarkRuns)) {
      await menu.selectOption(name);
      const native = nativeIn(run);
      for (const tab of ["Time", "Memory"]) {
        await page.getByRole("tab", { name: tab }).click();
        await expectLabelledTables(panel, 1, run);
        await expect(panel.locator("table:visible th.num")).toHaveCount(native.length + waitingIn(run).length);
        await expect(panel.locator("table:visible tbody tr")).toHaveCount(Object.keys(run.cases).length);
      }
      await page.getByRole("tab", { name: "Time" }).click();
      const [program, cells] = Object.entries(run.cases)[0];
      const row = panel.locator("table:visible tr").filter({ has: page.getByRole("cell", { name: program, exact: true }) });
      const shown = (seconds) => (seconds * 1000).toLocaleString("en-US", { minimumFractionDigits: 1, maximumFractionDigits: 1 });
      await expect(row).toContainText(shown(cells[native[0]].mean));
      await page.getByRole("tab", { name: "Compare" }).click();
      const ospreyHere = native.some((l) => l.startsWith("osprey")), compares = ospreyHere && native.some((l) => !l.startsWith("osprey"));
      await expect(panel.locator("table:visible")).toHaveCount(compares ? 1 : 0);
      if (!compares) await expect(panel).toContainText(`This run measured ${ospreyHere ? "only" : "no"} Osprey`);
      await page.getByRole("tab", { name: "WebAssembly" }).click();
      if (native.length === measuredIn(run).length) await expect(panel).toContainText("This run has no WebAssembly figures.");
      else await expect(panel.locator("table:visible").last()).toBeVisible();
      await page.locator("details.prose-more summary").click();
      if (run.note) await expect(page.locator("details.prose-more")).toContainText(run.note);
      await page.locator("details.prose-more summary").click();
      expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), "no sideways scrolling").toBeLessThanOrEqual(0);
    }
  });
}

test("Python interop guide's Codon comparison matches the recorded benchmark results", async ({ page }) => {
  const results = benchmarks;
  const ratios = Object.values(results.cases).filter((c) => c.codon?.status === "ok" && c["osprey-arc"]?.status === "ok")
    .map((c) => c["osprey-arc"].mean / c.codon.mean);
  const geomean = Math.exp(ratios.reduce((sum, r) => sum + Math.log(r), 0) / ratios.length).toFixed(2);
  const slower = ratios.filter((r) => r >= 1);
  await page.goto("/docs/python/interop/");
  await expect(page.locator(".prose li", { hasText: "Linux and macOS today; Windows coming soon." })).toHaveCount(1);
  await expect(page.locator(".prose li", { hasText: "library.keep(obj)" })).toContainText("never cross this bridge");
  const section = page.locator(".prose p", { hasText: "Codon" });
  await expect(section).toContainText(`${geomean}×`);
  await expect(section).toContainText(`${ratios.filter((r) => r < 1).length} of ${ratios.length}`);
  const word = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine"][slower.length] ?? `${slower.length}`;
  await expect(section).toContainText(`The other ${word} take up to ${Math.max(...slower).toFixed(1)}× as long`);
  await expect(section.locator('a[href="/benchmarks/"]')).toHaveCount(1);
  await page.locator('.prose a[href="/benchmarks/"]').first().click();
  await expect(page.locator("main")).toContainText("Codon");
});
