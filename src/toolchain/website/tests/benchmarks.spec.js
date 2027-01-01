// The benchmarks page: its machine menu, its tables at every width, and the guide that quotes its figures.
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

// [BENCH-BY-MACHINE] Each language's newest quiet run on a CPU, unless a run there measured over twice as many programs.
const sizeOf = (run, lang) => Object.values(run.cases).filter((cells) => cells[lang]?.status === "ok").length;
const measuredIn = (run) => [...new Set(Object.values(run.cases).flatMap((cells) => Object.keys(cells)))].filter((l) => sizeOf(run, l));
const quiet = Object.entries(benchmarkRuns).filter(([, run]) => !run.busy).sort(([a], [b]) => (a < b ? 1 : -1)).map(([, run]) => run);
const machines = Object.fromEntries([...new Set(quiet.map((run) => run.cpu))].map((cpu) => {
  const runs = quiet.filter((run) => run.cpu === cpu);
  const columns = Object.fromEntries([...new Set(runs.flatMap(measuredIn))].map((lang) =>
    [lang, runs.find((run) => sizeOf(run, lang) * 2 >= Math.max(...runs.map((other) => sizeOf(other, lang))))]));
  return [cpu, { cpu, columns, runs: runs.filter((run) => Object.values(columns).includes(run)) }];
}));
const shownFirst = machines[benchmarks.cpu];
const figureOn = (machine, program, lang) => machine.columns[lang]?.cases[program]?.[lang];
const programsOn = (machine) => [...new Set(Object.entries(machine.columns).flatMap(([lang, run]) => Object.keys(run.cases).filter((name) => run.cases[name][lang])))];

// Languages with programs but no run yet: an empty column on each machine that compares languages, until a run measures them.
const nativeOn = (machine) => Object.keys(machine.columns).filter((l) => !l.endsWith("wasm"));
const UNMEASURED = Object.entries({ blood: "Blood", rattle: "Rattle" }).filter(([l]) => !Object.values(machines).some((machine) => machine.columns[l])).map(([, label]) => label);
const waitingOn = (machine) => (new Set(nativeOn(machine).map((l) => l.split("-")[0])).size > 1 ? UNMEASURED : []);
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

// Every benchmark table names the machine, the Osprey commit and each language's version and day.
async function expectLabelledTables(panel, count, machine = shownFirst) {
  await expect(panel).toHaveCount(1);
  await expect(panel.locator("table:visible")).toHaveCount(count);
  const captions = panel.locator(".bench-caption:visible:has(+ .bench)");
  await expect(captions).toHaveCount(count);
  for (const caption of await captions.all()) await expectMachineCaption(caption, machine);
  for (const table of await panel.locator("table:visible").all()) await expectVersions(table, machine);
}

async function expectMachineCaption(caption, machine) {
  const ospreys = Object.entries(machine.columns).filter(([l]) => l.startsWith("osprey")).map(([, run]) => run);
  const days = machine.runs.map((run) => run.date.slice(0, 10)).sort();
  const measured = days[0] === days.at(-1) ? days[0] : `${days[0]} to ${days.at(-1)}`;
  for (const fact of [`CPU ${machine.cpu}`, ...machine.runs.map((run) => run.os), `Measured ${measured}`, ospreys.length ? "Osprey commit" : "Osprey not measured here"]) await expect(caption).toContainText(fact);
  for (const { tools, unpublished } of ospreys) {
    await expect(caption).toContainText(tools.Osprey);
    if (!unpublished) await expect(caption.getByRole("link", { name: tools.Osprey })).toHaveAttribute("href", `https://github.com/Nimblesite/osprey/commit/${tools.Osprey}`);
  }
}

async function expectVersions(table, machine) {
  const columns = await table.locator("th.num:not(:text-is('Programs'))").allTextContents();
  const rows = await table.locator("tbody td:first-child:has(.sd)").allTextContents();
  expect(columns.length).toBeGreaterThan(0);
  const titles = await table.locator("th.num[title]").evaluateAll((ths) => ths.map((th) => th.title));
  expect(titles.length, "every measured column names its day").toBe(columns.filter((name) => !name.endsWith(NO_FIGURE)).length);
  for (const title of titles) expect(machine.runs.map((run) => `Measured ${run.date.slice(0, 10)} on ${run.os}`)).toContain(title);
  const names = [...columns, ...rows], waiting = names.some((name) => name.includes("(wasm)")) ? [] : waitingOn(machine);
  expect(names.filter((name) => name.endsWith(NO_FIGURE)), "only languages that no machine measured lack a version").toEqual(waiting.map((label) => label + NO_FIGURE));
  for (const label of waiting) await expectNoFigures(table, label);
  for (const name of names.filter((one) => !one.endsWith(NO_FIGURE))) expect(machine.runs.some((run) => Object.values(run.tools).some((version) => name.endsWith(version))), `${name} names its version`).toBe(true);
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

const shownTime = (seconds) => (seconds * 1000).toLocaleString("en-US", { minimumFractionDigits: 1, maximumFractionDigits: 1 });

// Time and Memory: a column for each language of the machine, a row for each program, and its first program's own figures.
async function expectMachineFigures(page, panel, machine, native) {
  const programs = programsOn(machine).filter((name) => native.some((l) => figureOn(machine, name, l)));
  for (const tab of ["Memory", "Time"]) {
    await page.getByRole("tab", { name: tab }).click();
    await expectLabelledTables(panel, 1, machine);
    await expect(panel.locator("table:visible th.num")).toHaveCount(native.length + waitingOn(machine).length);
    await expect(panel.locator("table:visible tbody tr")).toHaveCount(programs.length);
  }
  const row = panel.locator("table:visible tr").filter({ has: page.getByRole("cell", { name: programs[0], exact: true }) });
  const timed = native.map((l) => figureOn(machine, programs[0], l)).filter((cell) => cell?.status === "ok" && cell.mean);
  expect(timed.length).toBeGreaterThan(0);
  for (const cell of timed) await expect(row).toContainText(shownTime(cell.mean));
}

// Compare and WebAssembly say so when the machine has nothing to show there.
async function expectMachineComparison(page, panel, machine, native) {
  await page.getByRole("tab", { name: "Compare" }).click();
  const ospreyHere = native.some((l) => l.startsWith("osprey")), compares = ospreyHere && native.some((l) => !l.startsWith("osprey"));
  await expect(panel.locator("table:visible")).toHaveCount(compares ? 1 : 0);
  if (!compares) await expect(panel).toContainText(`This machine measured ${ospreyHere ? "only" : "no"} Osprey`);
  await page.getByRole("tab", { name: "WebAssembly" }).click();
  if (native.length === Object.keys(machine.columns).length) await expect(panel).toContainText("This machine has no WebAssembly figures.");
  else await expect(panel.locator("table:visible").last()).toBeVisible();
}

async function expectMachineNotes(page, machine) {
  await page.locator("details.prose-more summary").click();
  for (const { note } of machine.runs.filter((run) => run.note)) await expect(page.locator("details.prose-more").getByText(note)).toBeVisible();
  await page.locator("details.prose-more summary").click();
  expect(await page.evaluate(() => document.documentElement.scrollWidth - innerWidth), "no sideways scrolling").toBeLessThanOrEqual(0);
}

for (const viewport of [{ width: 390, height: 844 }, { width: 1280, height: 900 }]) {
  test(`the run menu switches every benchmark table at ${viewport.width}px @safari`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.goto("/benchmarks/");
    const menu = page.getByRole("combobox", { name: "Machine" });
    const panel = page.getByRole("tabpanel");
    await expect(menu.locator("option")).toHaveCount(Object.keys(machines).length);
    for (const [index, machine] of Object.values(machines).entries()) {
      await expect(menu.locator("option").nth(index)).toContainText(machine.cpu.replace(" Processor", ""));
      await menu.selectOption({ index });
      const native = nativeOn(machine);
      await expectMachineFigures(page, panel, machine, native);
      await expectMachineComparison(page, panel, machine, native);
      await expectMachineNotes(page, machine);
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
