// Page-health checks for every template at every breakpoint:
// no JS errors, no failed requests, no horizontal overflow, dark theme intact,
// site chrome present, the logo image resolving, and Osprey code highlighted.
const fs = require("node:fs");
const path = require("node:path");
const { test, expect, SITE, builtPages, PAGES, VIEWPORTS, collectProblems, waitForSiteRequests, paintedColours, expectRedirect, openDesktopSection } = require("./helpers");

const OSPREY_CODE = /<code([^>]*)class="language-(?:osprey(?:-ml)?|ospml|osp)"[^>]*>([\s\S]*?)<\/code>/g;
const COMMENT_TOKEN = /<span class="token comment">[\s\S]*?<\/span>/g;
const OSPREY_BLOCKS = "pre > code.language-osprey, pre > code.language-osprey-ml";

const brokenSpecLinks = (sources) => {
  const origin = "https://spec.test";
  const pages = new Map(sources.map(([url, html]) => [url, new DOMParser().parseFromString(html, "text/html")]));
  return [...pages].flatMap(([from, document]) => [...document.querySelectorAll("a[href]")].flatMap((link) => {
    const url = new URL(link.getAttribute("href"), origin + from);
    if (url.origin !== origin || !url.pathname.startsWith("/spec/")) return [];
    const target = pages.get(url.pathname);
    const found = target && (!url.hash || target.getElementById(decodeURIComponent(url.hash.slice(1))));
    return found ? [] : [`${from} -> ${url.pathname}${url.hash}`];
  }));
};

test("every specification link and section anchor resolves", async ({ page }) => {
  const subjects = fs.readdirSync(path.join(SITE, "spec"), { withFileTypes: true }).filter((entry) => entry.isDirectory());
  const sources = ["", ...subjects.map((entry) => entry.name)].map((slug) => [
    `/spec/${slug ? `${slug}/` : ""}`, fs.readFileSync(path.join(SITE, "spec", slug, "index.html"), "utf8"),
  ]);
  expect(sources.length).toBeGreaterThan(40);
  expect(await page.evaluate(brokenSpecLinks, sources)).toEqual([]);
});

test("specification links resolve across subject folders and duplicate URLs are rejected", () => {
  const { resolveLink, pagesFrom } = require("../scripts/copy-spec.js");
  const root = path.resolve("../../../docs/specs");
  const file = path.join(root, "platforms/0038-iOSTarget.md");
  const compiler = path.join(root, "compiler/iOSCodegen.md");
  const pages = new Map([[compiler, { permalink: "/spec/ioscodegen/" }]]);
  expect(resolveLink("../compiler/iOSCodegen.md#ios-host-abi", file, pages)).toBe("/spec/ioscodegen/#ios-host-abi");
  expect(resolveLink("../README.md", file, pages)).toBe("/spec/");
  expect(resolveLink("../../../src/toolchain/crates/osprey-cli/src/ios.rs", file, pages)).toBe("https://github.com/Nimblesite/osprey/blob/main/src/toolchain/crates/osprey-cli/src/ios.rs");
  expect(resolveLink("https://example.com/#host", file, pages)).toBe("https://example.com/#host");
  expect(() => resolveLink("../../../../outside", file, pages)).toThrow("Link escapes repository");
  const spec = { file, section: { slug: "platforms", title: "Platform integration" } };
  expect(() => pagesFrom([spec, spec])).toThrow("Duplicate specification URL");
  const { cleanContent } = require("../scripts/copy-spec.js");
  const prose = "Apply `f[int](value)` like [iOS](../compiler/iOSCodegen.md).\n```python\nPrice[int](...)\n```";
  expect(cleanContent(prose, file, pages)).toBe("Apply `f[int](value)` like [iOS](/spec/ioscodegen/).\n```python\nPrice[int](...)\n```");
});

test("specifications separate the language from hosts, tools and applications", async ({ page }) => {
  await page.goto("/spec/");
  for (const category of ["language", "compiler", "runtime", "platforms", "tooling", "ecosystem", "applications"]) {
    await expect(page.locator(`main a[href="/spec/${category}/"]`).first()).toBeVisible();
  }
  await page.goto("/spec/language/");
  await expect(page.locator('main a[href="/spec/0017-algebraiceffects/"]')).toBeVisible();
  await expect(page.locator('main a[href="/spec/0033-ospreygithubaction/"], main a[href="/spec/0038-iostarget/"], main a[href="/spec/0039-androidtarget/"]')).toHaveCount(0);
  await page.goto("/spec/platforms/");
  await expect(page.locator('main a[href="/spec/0038-iostarget/"]')).toBeVisible();
  await expect(page.locator('main a[href="/spec/0039-androidtarget/"]')).toBeVisible();
  await page.goto("/spec/0038-iostarget/");
  await expect(page.locator('main a[href="/spec/ioscodegen/"]')).toBeVisible();
});

// A block is unhighlighted when it has no tokens or an ML `(* … *)` comment
// outside a comment token. The /wasm/ studio fills #src-code at runtime; the
// browser check below waits for its tokens.
const unhighlightedBlocks = (file) =>
  [...fs.readFileSync(path.join(SITE, file), "utf8").matchAll(OSPREY_CODE)]
    .filter(([, attributes, body]) => !attributes.includes('id="src-code"'))
    .filter(([, , body]) => !body.includes('class="token') || body.replace(COMMENT_TOKEN, "").replace(/<[^>]+>/g, "").includes("(*"))
    .map(([, , body]) => `${file}: ${body.slice(0, 60)}`);

test("every built page ships its Osprey code highlighted", () => {
  const pages = builtPages();
  expect(pages).toContain("index.html");
  expect(pages.flatMap(unhighlightedBlocks)).toEqual([]);
});

const DARK_BACKGROUNDS = ["rgb(12, 19, 37)", "rgb(7, 13, 31)", "rgb(25, 31, 50)"];

for (const pg of PAGES) {
  test.describe(`page: ${pg.name}`, () => {
    test(`loads cleanly with dark theme, chrome, logo and highlighted code (${pg.path})`, async ({ page }) => {
      const problems = collectProblems(page, pg.name);
      const resp = await page.goto(pg.path, { waitUntil: "domcontentloaded" });
      expect(resp.status(), "HTTP status").toBeLessThan(400);
      await page.waitForLoadState("load");
      await page.evaluate(() => document.fonts.ready);
      await expect(page.locator("main")).toBeVisible();
      await waitForSiteRequests(page, problems, pg.name);
      await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));

      expect(problems.pageErrors, "uncaught page errors").toEqual([]);
      expect(problems.consoleErrors, "console errors").toEqual([]);
      expect(problems.failedRequests, "failed requests").toEqual([]);

      const bg = await page.evaluate(() => getComputedStyle(document.body).backgroundColor);
      expect(DARK_BACKGROUNDS, `body background was ${bg}`).toContain(bg);
      await expect(page.locator(".site-header")).toBeVisible();
      // The theme toggle must stay hidden — the design is dark-only.
      await expect(page.locator(".theme-toggle")).toBeHidden();
      // Full-screen app-like pages (playground, wasm studio) hide the footer.
      if (!pg.fullscreen) {
        await expect(page.locator(".site-footer")).toBeVisible();
      }

      const bgImage = await page.evaluate(() =>
        getComputedStyle(document.querySelector(".logo"), "::before").backgroundImage
      );
      const match = bgImage.match(/url\(["']?([^"')]+)["']?\)/);
      expect(match, "logo ::before background-image url").toBeTruthy();
      const res = await page.request.get(match[1]);
      expect(res.status(), "logo request status").toBe(200);

      for (const block of await page.locator(OSPREY_BLOCKS).all()) {
        await expect(block.locator(".token").first()).toBeAttached();
        expect(await paintedColours(block.or(block.locator(".token"))), await block.textContent()).toBeGreaterThan(1);
      }
    });

    for (const vp of VIEWPORTS) {
      test(`no horizontal overflow @ ${vp.name} (${pg.path})`, async ({ page }) => {
        await page.setViewportSize({ width: vp.width, height: vp.height });
        await page.goto(pg.path, { waitUntil: "domcontentloaded" });
        await page.waitForLoadState("load");
        await page.evaluate(() => document.fonts.ready);
        await expect.poll(() => page.evaluate(
          () => document.documentElement.scrollWidth - window.innerWidth
        ), "document must fit after fonts and layout settle").toBeLessThanOrEqual(2);
      });
    }
  });
}

const proseOffsets = (elements) => elements.map((element) => {
  const { x, width } = element.getBoundingClientRect();
  return Math.abs(x + width / 2 - window.innerWidth / 2);
});

async function expectNavigationFits(links) {
  for (const link of await links.all()) await expect(link).toBeInViewport({ ratio: 1 });
  const overflowing = await links.evaluateAll((elements) => elements
    .filter((element) => element.scrollWidth > element.clientWidth)
    .map((element) => element.textContent.trim()));
  expect(overflowing, "navigation text must fit inside each link's target").toEqual([]);
}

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

test.describe("mobile interactions", () => {
  test.use({ viewport: { width: 390, height: 844 } });

  test("mobile menu opens and closes", async ({ page }) => {
    await page.goto("/");
    const toggle = page.locator("#mobile-menu-toggle");
    const links = page.locator(".nav-links");
    await expect(toggle).toBeVisible();
    await expect(links).toBeHidden();
    await toggle.click();
    await expect(links).toBeVisible();
    await expect(links.getByRole("link", { name: "Docs", exact: true })).toBeVisible();
    await toggle.click();
    await expect(links).toBeHidden();
  });

  test("mobile menu link navigates", async ({ page }) => {
    await page.goto("/");
    await page.locator("#mobile-menu-toggle").click();
    await page.locator(".nav-link", { hasText: "Blog" }).click();
    await expect(page).toHaveURL(/\/blog\/$/);
  });

  for (const viewport of [{ width: 320, height: 568 }, { width: 768, height: 320 }, { width: 768, height: 320, font: "monospace" }]) {
    test(`mobile menu links fit within ${viewport.width}x${viewport.height}${viewport.font ? " with fallback font" : ""}`, async ({ page }) => {
      await page.setViewportSize({ width: viewport.width, height: viewport.height });
      await page.goto("/docs/");
      if (viewport.font) await page.addStyleTag({ content: `:root { --font-sans: ${viewport.font}; }` });
      await page.locator("#mobile-menu-toggle").click();
      await page.locator("#site-navigation").evaluate(el => Promise.all(el.getAnimations().map(a => a.finished)));
      const controls = page.locator("#site-navigation > li > a");
      await expect(controls).toHaveText(["Docs", "Examples", "Playground", "Blog", "GitHub"]);
      await expectNavigationFits(controls);
      const rows = await controls.evaluateAll(links => links.map(link => ({
        ...link.getBoundingClientRect().toJSON(), icon: link.querySelector("svg").getBoundingClientRect().x,
      })));
      rows.forEach((row, i) => {
        expect(row.icon).toBe(rows[0].icon);
        expect(row.icon - row.left).toBeLessThan(24);
        expect(row.width).toBeGreaterThan(viewport.width * 0.8);
        expect(row.height).toBeGreaterThanOrEqual(48);
        if (i) expect(row.top).toBeGreaterThanOrEqual(rows[i - 1].bottom);
      });
      await expectNavigationFits(page.locator(".nav-cta"));
    });
  }

  test("hero actions stack full-width on mobile", async ({ page }) => {
    await page.goto("/");
    const widths = await page.evaluate(() => {
      const btns = [...document.querySelectorAll(".hero-actions .btn")];
      return { btn: btns[0].getBoundingClientRect().width, actions: document.querySelector(".hero-actions").getBoundingClientRect().width };
    });
    // Each button should span (nearly) the full actions row.
    expect(widths.btn).toBeGreaterThan(widths.actions * 0.9);
  });

  test("the article outline is a sticky menu on mobile", async ({ page }) => {
    for (const url of ["/spec/0001-introduction/", "/docs/effects/", "/blog/2026-10-05-effect-handlers-you-can-call/"]) {
      await page.goto(url);
      await expect(page.locator(".docs-nav-desktop")).toBeHidden();
      const menu = page.locator(".prose-outline");
      await page.evaluate(() => window.scrollTo(0, 2000));
      const summary = menu.locator(":scope > summary");
      await expect(summary).toBeInViewport();
      expect((await summary.boundingBox()).y).toBeLessThan(120);
      await summary.click();
      const heading = menu.locator(".toc-link").nth(1);
      await expect(heading).toBeVisible();
      const list = menu.locator(".docs-nav-mobile-list");
      expect((await list.boundingBox()).y + (await list.boundingBox()).height).toBeLessThanOrEqual(page.viewportSize().height + 1);
      const href = await heading.getAttribute("href");
      await heading.click();
      await expect(page).toHaveURL(new RegExp(`${href}$`));
      await expect(menu).not.toHaveAttribute("open", "");
      await expect(page.locator(href)).toBeInViewport();
    }
  });

  test("mobile menu supports keyboard dismissal and restores focus", async ({ page }) => {
    await page.goto("/");
    const toggle = page.locator("#mobile-menu-toggle");
    const links = page.locator(".nav-links");
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(toggle).toHaveAttribute("aria-controls", await links.getAttribute("id"));
    await toggle.click();
    await expect(toggle).toHaveAttribute("aria-expanded", "true");
    await expect(links.locator("a").first()).toBeFocused();
    await page.keyboard.press("Escape");
    await expect(links).toBeHidden();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await expect(toggle).toBeFocused();
  });

  test("mobile menu closes outside the header and resets on resize", async ({ page }) => {
    await page.goto("/docs/");
    const toggle = page.locator("#mobile-menu-toggle");
    const links = page.locator(".nav-links");
    await toggle.click();
    await page.mouse.click(10, 800);
    await expect(links).toBeHidden();
    await toggle.click();
    await page.setViewportSize({ width: 1440, height: 900 });
    await expect(links).toBeVisible();
    await expect(toggle).toHaveAttribute("aria-expanded", "false");
    await page.setViewportSize({ width: 390, height: 844 });
    await expect(links).toBeHidden();
  });
});

const orphanedDocs = (sources) => {
  const pages = new Map(sources.map(([url, html]) => [url, new DOMParser().parseFromString(html, "text/html")]));
  const reached = new Set(["/docs/"]);
  for (const url of reached) {
    for (const link of pages.get(url)?.querySelectorAll("a[href]") || []) {
      const target = new URL(link.getAttribute("href"), "https://docs.test" + url);
      if (target.origin === "https://docs.test" && pages.has(target.pathname)) reached.add(target.pathname);
    }
  }
  return [...pages.keys()].filter((url) => !reached.has(url)).sort();
};

test("every published docs page is reachable from documentation home", async ({ page }) => {
  const root = path.join(SITE, "docs");
  const sources = fs.readdirSync(root, { recursive: true }).filter((file) => file.endsWith(".html")).map((file) => [
    "/docs/" + file.replaceAll(path.sep, "/").replace(/index\.html$/, ""), fs.readFileSync(path.join(root, file), "utf8"),
  ]).filter(([, html]) => !html.includes('http-equiv="refresh"')); // a moved page is a redirect, not a published page
  expect(sources.length).toBeGreaterThan(100);
  expect(await page.evaluate(orphanedDocs, sources)).toEqual([]);
  expect(await page.evaluate(orphanedDocs, [["/docs/", ""], ["/docs/forgotten/", ""]])).toEqual(["/docs/forgotten/"]);
});

test("reactive signals is in the Language section and its ML example is highlighted", async ({ page }) => {
  const section = await openDesktopSection(page, "/docs/reactive-signals/", "Language");
  await expect(section.getByRole("link", { name: "Reactive signals", exact: true })).toHaveClass(/active/);
  const code = page.locator('pre[data-flavor="ml"] code').filter({ hasText: "signalSnapshot label" });
  await expect(code).toHaveCount(1);
  await expect(code.locator(".token.keyword").first()).toBeAttached();
  expect(await paintedColours(code.locator(".token"))).toBeGreaterThan(1);
});

test("resumptions guide is in Language nav, renders diagram, omits deferred multishot, and runs all examples", async ({ page }, testInfo) => {
  const { executeExample } = require("./helpers");
  const section = await openDesktopSection(page, "/docs/resumptions/", "Language");
  await expect(section.getByRole("link", { name: "Resumptions", exact: true })).toHaveClass(/active/);
  await expect(page.locator("figure.diagram svg")).toHaveCount(1);
  const mlCode = page.locator('pre[data-flavor="ml"] code').filter({ hasText: "chargeOrder orderId" });
  await expect(mlCode).toHaveCount(1);
  await expect(mlCode.locator(".token.keyword").first()).toBeAttached();
  expect(await paintedColours(mlCode.locator(".token"))).toBeGreaterThan(1);
  const text = (await page.locator("article").innerText()).toLowerCase();
  expect(text).not.toContain("control many");
  expect(text).not.toContain("replayable");
  expect(text).not.toContain("multi-shot");
  const txOsp = await page.locator("pre > code.language-osprey", { hasText: "fn chargeOrder" }).textContent();
  const txMl = await page.locator("pre > code.language-osprey-ml", { hasText: "chargeOrder orderId" }).textContent();
  const authOsp = await page.locator("pre > code.language-osprey", { hasText: "fn deleteAccount" }).textContent();
  const authMl = await page.locator("pre > code.language-osprey-ml", { hasText: "deleteAccount target" }).textContent();
  const txExpected = "open ord-7\ndebited ord-7\ncommit ord-7\ncharged ord-7 | blocked ord-8: maintenance mode\n";
  const authExpected = "deleted acct-42 by ada | denied: requires admin\n";
  expect(await executeExample(txOsp, testInfo.outputPath("resumptions/tx.osp"))).toBe(txExpected);
  expect(await executeExample(txMl, testInfo.outputPath("resumptions/tx.ospml"))).toBe(txExpected);
  expect(await executeExample(authOsp, testInfo.outputPath("resumptions/auth.osp"))).toBe(authExpected);
  expect(await executeExample(authMl, testInfo.outputPath("resumptions/auth.ospml"))).toBe(authExpected);
});

test("error handling guide is plain English (no algebraic-effects jargon), in Language nav, and runs its pipeline examples", async ({ page }, testInfo) => {
  const { executeExample } = require("./helpers");
  const section = await openDesktopSection(page, "/docs/error-handling/", "Language");
  await expect(section.getByRole("link", { name: "Error handling", exact: true })).toHaveClass(/active/);
  const text = (await page.locator("article").innerText()).toLowerCase();
  expect(text).not.toContain("algebraic effect");
  expect(text).toContain("try");
  expect(text).toContain("finally");
  const osp = await page.locator("pre > code.language-osprey", { hasText: "fn charge(" }).textContent();
  const ml = await page.locator("pre > code.language-osprey-ml", { hasText: "charge (id, amount)" }).textContent();
  const expected = "charged Ada 120\ndeclined: Bob needs 120, has 50\nfallback\n";
  expect(await executeExample(osp, testInfo.outputPath("error-handling/charge.osp"))).toBe(expected);
  expect(await executeExample(ml, testInfo.outputPath("error-handling/charge.ospml"))).toBe(expected);
});

for (const viewport of [{ width: 320, height: 568 }, { width: 768, height: 320 }]) {
  test(`site menu keeps every link inside ${viewport.width}x${viewport.height}`, async ({ page }) => {
    await page.setViewportSize(viewport);
    await page.goto("/docs/proofs/");
    await page.locator("#mobile-menu-toggle").click();
    await expectNavigationFits(page.locator("#site-navigation > li > a"));
    await expectNavigationFits(page.locator(".nav-cta"));
  });
}

test("AI section handles product failures without the removed abort helpers", async ({ page }) => {
  await expectRedirect(page.request, "/docs/cpu-or-gpu/", "/docs/apps/#ai-and-machine-learning");
  await page.goto("/docs/apps/");
  const code = (await page.locator('#ai-and-machine-learning ~ div pre code, #ai-and-machine-learning ~ pre code').allTextContents()).join("\n");
  expect(code).toContain("    def mat_mul(a: B, b: B, rows: int, inner: int, cols: int) -> Result[B, str]:");
  expect(code).toContain("answered(gpuMatMul(a, b, rows, inner, cols))");
  expect(code).not.toContain("orAbort");
  await expect(page.locator("article")).toContainText("device-kernel faults");
});

test("long authored guides retain a useful image or inline video per 500 prose words", async ({ page }) => {
  const { execFileSync } = require("node:child_process");
  const markdown = require("markdown-it")();
  const repo = path.resolve(__dirname, "../../../..");
  const ignored = new Set(fs.readFileSync(path.join(repo, "src/toolchain/website/.eleventyignore"), "utf8").split("\n")
    .map(line => line.trim()).filter(line => line && !line.startsWith("#"))
    .map(line => `src/toolchain/website/${line}`));
  const files = execFileSync("git", ["ls-files", "src/toolchain/website/src/docs"], { cwd: repo, encoding: "utf8" }).trim().split("\n")
    .filter(file => file.endsWith(".md") && !ignored.has(file));
  for (const file of files) {
    const source = fs.readFileSync(path.join(repo, file), "utf8");
    const prose = source.replace(/^---\n[\s\S]*?\n---\n/, "").replace(/{[%{][\s\S]*?[%}]}/g, "");
    const words = markdown.parse(prose, {}).filter(token => token.type === "inline")
      .flatMap(token => token.children || []).filter(token => ["text", "code_inline"].includes(token.type))
      .reduce((count, token) => count + (token.content.match(/\b[\w]+(?:['’-][\w]+)*\b/g) || []).length, 0);
    // Pages for AI agents carry no images or videos; the For AI test asserts that.
    if (words < 500 || /^audience:\s*ai$/m.test(source)) continue;
    const route = source.match(/^permalink:\s*["']?([^\s"']+)/m)?.[1]
      || `/${file.replace(/^src\/toolchain\/website\/src\//, "").replace(/(?:index)?\.md$/, "")}${file.endsWith("index.md") ? "" : "/"}`;
    await page.goto(route);
    const article = page.locator("article");
    const images = article.locator("img:not(.video-card img)");
    const videos = article.locator("figure.video video");
    expect(await images.count() + await videos.count(), `${file}: ${words} words`).toBeGreaterThanOrEqual(Math.ceil(words / 500));
    for (const image of await images.all()) {
      await image.scrollIntoViewIfNeeded();
      expect(await image.evaluate(async el => { await el.decode(); return el.naturalWidth; }), file).toBeGreaterThan(0);
      await expect(image).toHaveAttribute("alt", /\S/);
    }
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), file).toBe(true);
  }
});

// [FLAVOR-BOUNDARY] The Flavors page explains the concept first, then shows one program in every
test("Dart flavor page maps Dart to Osprey, shows dartRun, links the spec and is listed in llms.txt", async ({ page, request }) => {
  await page.goto("/docs/dart/");
  const headings = await page.locator(".prose h2").allTextContents();
  for (const heading of ["How Dart becomes Osprey", "Call Dart from another flavor", "What Dart flavor does not do yet", "Use Dart in a project", "Specification"]) expect(headings).toContain(heading);
  const rows = page.locator(".prose table").first().locator("tbody tr");
  expect(await rows.count()).toBeGreaterThanOrEqual(13);
  for (const cell of ["A record", "A numbered slot in a store", "One union type", "A module", "DartThrow"]) await expect(page.locator(".prose table").first()).toContainText(cell);
  await expect(page.locator("pre > code.language-dart")).toContainText("// osprey: flavor=dart");
  await expect(page.locator("pre > code.language-osprey-ml")).toContainText("dartRun");
  await expect(page.locator("pre > code.language-toml")).toContainText("dart_sources");
  await expect(page.locator('.prose a[href="/spec/0057-dartflavorsyntax/"]')).not.toHaveCount(0);
  const llms = await (await request.get("/llms.txt")).text();
  expect(llms).toContain("Dart flavor: Dart 3 and Flutter code compiled by Osprey");
  expect(llms).toContain("/docs/dart/");
});

// flavor; each block compiles natively and prints the same line.
test("Flavors page explains flavors, runs one program in all four, and shows Python's rejections and ports", async ({ page }, testInfo) => {
  const { execFileSync } = require("node:child_process");
  const { executeExample, exampleResult } = require("./helpers");
  await page.goto("/docs/flavors/");
  const headings = await page.locator(".prose h2").allTextContents();
  expect(headings[0]).toBe("What a flavor is");
  for (const heading of ["One program, every flavor", "Choose a flavor", "Mix flavors in a project", "Python flavor", "TypeScript flavor", "Dart flavor", "Converting between flavors"]) expect(headings).toContain(heading);
  await expect(page.locator('.prose a[href="/docs/dart/"]')).toHaveCount(1);
  const intro = page.locator(".prose p").first();
  for (const phrase of ["syntax flavor", "Default", "ML", "Python", "TypeScript", "Dart"]) await expect(intro).toContainText(phrase);
  // Each flavor's Square arm; dropping it must fail with the same shared diagnostic.
  const shapes = [
    ["language-osprey", "shapes.osp", "type Shape = Circle", "    Square { side } => side * side\n"],
    ["language-osprey-ml", "shapes.ospml", "type Shape =", "        Square side => side * side\n"],
    ["language-python", "shapes.py", "@union", "        case Square(side=side):\n            return side * side\n"],
    ["language-ts", "shapes.ts", 'kind: "circle"', '    case "square":\n      return shape.side * shape.side;\n'],
  ];
  for (const [language, name, marker, arm] of shapes) {
    const source = await page.locator(`pre > code.${language}`, { hasText: marker }).first().textContent();
    expect(await executeExample(source, testInfo.outputPath(`shapes/${name}`)), name).toBe("area: 9.0\n");
    expect(source, `${name} has its Square arm`).toContain(arm);
    const rejected = await exampleResult(source.replace(arm, ""), testInfo.outputPath(`missing/${name}`));
    expect(rejected, `${name} without Square`).toContain("This match on `Shape` has no arm for Square. Add the missing arms, or a `_` arm.");
  }
  // Valid CPython that Osprey refuses: a list with no single element type.
  const source = await page.locator("pre > code.language-python", { hasText: 'row = [42, "Ada", 3.5]' }).textContent();
  const file = testInfo.outputPath("row.py");
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, source);
  expect(execFileSync("python3", [file], { encoding: "utf8" })).toBe("Ada scored 3.5\n");
  const rejected = await exampleResult(source, testInfo.outputPath("osprey/row.py"));
  expect(rejected).toContain("3:6: The types `int` and `string` do not match. Change one side so both have the same type.");
  expect(rejected).toContain("3:6: The types `int` and `float` do not match. Change one side so both have the same type.");
  const fixed = await page.locator("pre > code.language-python", { hasText: "class Row:" }).textContent();
  expect(await executeExample(fixed, testInfo.outputPath("fixed/row.py"))).toBe("Ada scored 3.5\n");
  const account = await page.locator("pre > code.language-python", { hasText: "class Account:" }).textContent();
  expect(await executeExample(account, testInfo.outputPath("account/account.py"))).toBe("log: Alice withdraws 30\nlog: Alice withdraws 300\nAlice now has 70\ndeclined: Alice has only 100\n");
  await expect(page.locator('img[src="/assets/images/guides/python-flavor-static-types.png"]')).toHaveCount(1);
  // Imports reach Osprey's ports of Python packages; AI ports link to osprey-ai and core ports live here.
  const text = await page.locator(".prose").innerText();
  for (const name of ["jinja2", "fastapi", "express"]) {
    expect(text, name).toContain(`@osprey/${name}`);
    expect(fs.existsSync(path.resolve(__dirname, `../../../osprey/packages/${name}/src`)), name).toBe(true);
  }
  for (const name of ["numpy", "torch", "transformers", "scipy", "sklearn", "tokenizers", "tiktoken", "safetensors", "faiss", "einops", "pydantic_ai"]) {
    expect(text, name).toContain(`@osprey/${name}`);
    expect(await page.locator(`.prose a[href="https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/${name}"]`).count(), name).toBeGreaterThanOrEqual(1);
  }
  const imports = await page.locator("pre > code.language-python", { hasText: "from numpy import Array, Errors, Host" }).textContent();
  expect(imports).toContain("from faiss import Flat, Normalize");
  // The LLM section keeps GPT-2 and names the in-progress Qwen model and server.
  await expect(page.locator("#local-llms")).toHaveCount(1);
  for (const phrase of ["GPT-2", "Qwen3.8-27B", "Ollama-compatible server", "local coding model plan"]) expect(text).toContain(phrase);
  await expect(page.locator('.prose a[href="/docs/tutorials/express-typescript/"]')).toHaveCount(1);
  for (const [old, to] of [["/docs/python/flavor/", "/docs/flavors/#python-flavor"], ["/docs/typescript/flavor/", "/docs/flavors/#typescript-flavor"]]) await expectRedirect(page.request, old, to);
});

// The agents' page states directives, maps every repository of the platform, and lists only commands
// and flags the compiler's own usage text knows.
test("For AI page maps the platform and lists only real compiler commands", async ({ page }) => {
  const { spawnSync } = require("node:child_process");
  await page.goto("/docs/for-ai/");
  const prose = page.locator(".prose");
  const headings = await prose.locator("h2").allTextContents();
  expect(headings.slice(0, 2)).toEqual(["Directives", "The platform"]);
  for (const heading of ["Install", "Commands", "Projects", "Arithmetic policy", "Python flavor: rejected constructs", "Index", "Report failures"]) expect(headings).toContain(heading);
  expect(await prose.locator("h2#directives + ol > li").count()).toBeGreaterThanOrEqual(10);
  for (const repo of ["osprey", "osprey-native", "osprey-packages", "perception", "vigil"]) {
    await expect(prose.locator(`a[href="https://github.com/Nimblesite/${repo}"]`), repo).toHaveCount(1);
  }
  for (const phrase of ["Vigil", "Osprey Native", "Osprey Packages", "Perception", "depend on the compiler"]) await expect(prose).toContainText(phrase);
  const usage = spawnSync(path.resolve(__dirname, "../../../../target/release/osprey"), [], { encoding: "utf8" });
  const known = `${usage.stdout}${usage.stderr}`;
  expect(known).toContain("usage: osprey");
  const commands = await prose.locator("h2#commands + table tbody tr td:first-child code").allTextContents();
  expect(commands.length).toBeGreaterThanOrEqual(15);
  for (const command of commands.filter((c) => c.startsWith("osprey "))) {
    for (const flag of command.match(/--[a-z-]+/g) || []) expect(known, `${command}: ${flag}`).toContain(flag);
    const sub = command.split(" ")[1];
    if (!sub.includes(".") && !sub.startsWith("-") && !sub.startsWith("<")) expect(known, `${command}: ${sub}`).toContain(`osprey ${sub}`);
  }
  await expect(page.locator("article img, article video, article iframe")).toHaveCount(0);
  for (const href of ["https://ospreynative.dev/", "https://packages.ospreylang.dev/", "https://perceptionsynth.studio/"]) await expect(prose.locator(`a[href="${href}"]`).first(), href).toBeAttached();
  await expectRedirect(page.request, "/docs/python/for-ai/", "/docs/for-ai/");
  for (const href of ["/docs/flavors/", "/docs/python/interop/", "/docs/effects/", "/docs/functions/", "/spec/", "/status/", "/llms.txt"]) {
    await expect(prose.locator(`a[href="${href}"]`).first(), href).toBeAttached();
    expect((await page.request.get(href)).status(), href).toBe(200);
  }
});

// The Testing guide quotes the example project and prints exactly what running it prints, passing
// and broken; the broken copy flips one comparison so the spy test must catch the charge.
test("Testing guide shows the example suite's real passing, failing, filtered and coverage output", async ({ page }) => {
  const { spawnSync } = require("node:child_process");
  const osprey = path.resolve(__dirname, "../../../../target/release/osprey");
  const example = path.resolve(__dirname, "../../../osprey/examples/testing");
  const run = (dir, ...args) => spawnSync(osprey, ["test", dir, ...args], { encoding: "utf8" });
  const tap = (out) => out.split("\n").filter((line) => /^(ok|not ok|1\.\.|# (tests|suites|expect))/.test(line)).join("\n");
  await page.goto("/docs/testing/");
  const blocks = (await page.locator(".prose pre code").allTextContents()).map((block) => block.trim());
  const passing = run(path.join(example, "tests"));
  expect(passing.status).toBe(0);
  expect(blocks).toContain(tap(passing.stdout));
  const broken = fs.mkdtempSync(path.join(require("node:os").tmpdir(), "osprey-testing-"));
  fs.cpSync(example, broken, { recursive: true });
  const source = path.join(broken, "src/checkout.osp");
  fs.writeFileSync(source, fs.readFileSync(source, "utf8").replace("cents <= 0", "cents < 0"));
  const failing = run(path.join(broken, "tests"));
  fs.rmSync(broken, { recursive: true, force: true });
  expect(failing.status).toBe(1);
  expect(blocks).toContain(tap(failing.stdout));
  const filtered = run(path.join(example, "tests"), "--filter", "a declined card says why");
  expect(tap(filtered.stdout)).toBe("ok 1 - a declined card says why\n1..1\n# tests=1 passed=1 failed=0 skipped=0\n# suites: 1 passed, 0 failed");
  const coverage = run(path.join(example, "tests"), "--coverage").stdout;
  for (const row of ["100.0% (5/5 lines)", "85.7% (12/14 lines)", "# coverage total: 89.5% (17/19 lines)"]) {
    expect(coverage, row).toContain(row);
    await expect(page.locator(".prose")).toContainText(row);
  }
  for (const file of ["src/checkout.osp", "tests/checkout.test.osp"]) {
    expect(blocks.some((block) => block === fs.readFileSync(path.join(example, file), "utf8").trim()), file).toBe(true);
  }
  for (const name of ["expect", "check", "expectTrue", "expectAll", "expectError"]) await expect(page.locator(".prose table")).toContainText(name);
  for (const href of ["/docs/effects/", "/docs/hunt/", "/docs/proofs/formal-verification/", "/spec/0027-testingframework/"]) {
    expect((await page.request.get(href)).status(), href).toBe(200);
  }
});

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

// [MEM-OWNERSHIP-STATIC-VERIFICATION-COMPILER] #844
test("Compare the compiled list proof with each broken instruction order @safari", async ({ page }) => {
  for (const guide of ["formal-verification", "how-proofs-check-code"]) {
    await page.goto(`/docs/proofs/${guide}/`);
    const trace = page.getByRole("group", { name: "How grow handles memory" });
    const result = trace.getByRole("status");
    await expect(result).toContainText("Only the new list remains");
    await trace.getByRole("radio", { name: "Original" }).focus();
    const rows = await trace.locator("label").evaluateAll(nodes => nodes.map(node => node.offsetTop));
    expect(new Set(rows).size).toBeLessThanOrEqual(2);
    for (const [name, reason] of [
      ["Leak", "Both lists remain"],
      ["Double free", "already freed"],
      ["Early free", "cannot read"],
    ]) {
      await page.keyboard.press("ArrowRight");
      await expect(trace.getByRole("radio", { name })).toBeChecked();
      await expect(result).toContainText(reason);
      await expect(result).toContainText("Rejected");
      expect(await trace.evaluate(el => el.scrollWidth <= el.clientWidth && el.getBoundingClientRect().right <= innerWidth)).toBe(true);
    }
    for (const name of ["Double free", "Leak", "Original"]) {
      await page.keyboard.press("ArrowLeft");
      await expect(trace.getByRole("radio", { name })).toBeChecked();
    }
    await expect(result).toContainText("Accepted");
    await expect(page.locator("main")).toContainText("For explanatory value only");
    await expect(result).toContainText("Only the new list remains");
    await trace.locator("label").filter({ hasText: "Early free" }).click();
    await expect(result).toContainText("cannot read");
  }
});
