// [WEBSITE-PROSE-NAVIGATION] Page tree and article outline.
const { test, expect, expectLinks, expectHeadings, expectEmbeddedFilms, expectNoSidewaysScroll, expectMovedProducts, expectRedirect, openDesktopSection } = require("./helpers");

const DOC_SECTIONS = ["Start", "Flavors", "Build applications", "Language", "Profiling", "Test and ship", "Proofs", "Reference"];

test.describe("documentation sub-page navigation", () => {
  test("groups subpages and identifies the current desktop page", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/docs/documentation/");
    await expect(page.locator(".prose-layout .prose")).toBeVisible();
    const navigation = page.locator(".toc-aside .docs-nav-desktop");
    await expect(navigation).toBeVisible();
    await expect(navigation.locator(".docs-nav-section-title")).toHaveText(DOC_SECTIONS);
    await expect(navigation.getByRole("link", { name: "Document your modules", exact: true })).toHaveClass(/active/);
  });

  test("the site Docs link opens the documentation index, whose sidebar holds every section", async ({ page }) => {
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/");
    await page.locator("#site-navigation").getByRole("link", { name: "Docs", exact: true }).click();
    await expect(page).toHaveURL(/\/docs\/$/);
    await expect(page.locator(".docs-nav-desktop .docs-nav-section-title")).toHaveText(DOC_SECTIONS);
  });

  test("Reference lists benchmarks, releases and credits", async ({ page }) => {
    const reference = await openDesktopSection(page, "/docs/releases/", "Reference");
    await expect(reference.getByRole("link", { name: "Benchmarks", exact: true })).toHaveAttribute("href", "/benchmarks/");
    await expect(reference.getByRole("link", { name: "Releases", exact: true })).toHaveAttribute("aria-current", "page");
    await expect(reference.getByRole("link", { name: "Credits", exact: true })).toHaveAttribute("href", "/credits/");
    await expect(page.locator("h1")).toHaveText("Releases");
    await expect(page.locator(".prose a[href='https://github.com/Nimblesite/osprey/releases']")).toHaveCount(1);
    // [WEBSITE-RELEASES] Each release is a heading linking its notes, its date, and the
    // pull requests it shipped, titles cleaned of spec IDs and version prefixes.
    const releases = page.locator(".prose h2 a[href^='https://github.com/Nimblesite/osprey/releases/tag/v']");
    expect(await releases.count()).toBeGreaterThan(30);
    await expect(page.locator(".prose h2 + p").first()).toContainText("Latest");
    await expect(page.locator(".prose h2", { hasText: /^v0\.37\.0$/ })).toHaveCount(1);
    const shipped = page.locator(".prose h2:has-text('v0.37.0') + p + ul li a");
    await expect(shipped).toContainText(["Native-hosted apps use the kit/app host entry", "Publish packages from main through GitHub Actions"]);
    await expect(shipped.first()).toHaveAttribute("href", "https://github.com/Nimblesite/osprey/pull/473");
    await expect(page.locator(".prose ul li a", { hasText: /\[[A-Z-]+\]|^v\d+\.\d+\.\d+:/ })).toHaveCount(0);
    await expect(page.locator(".prose table")).toHaveCount(0);
    await expect(page.locator("#site-navigation a.active")).toHaveText("Docs");
  });

  // The contributing page is the repository's CONTRIBUTING.md, so the two never drift apart.
  test("Contributing renders the repository guide with every link resolved", async ({ page }) => {
    const reference = await openDesktopSection(page, "/docs/contributing/", "Reference");
    await expect(reference.getByRole("link", { name: "Contributing", exact: true })).toHaveAttribute("aria-current", "page");
    await expect(page.locator("h1")).toHaveText("Contributing to Osprey");
    await expect(page.locator(".prose h2")).toHaveText(["Start by building an app", "One large pull request, not many small ones", "Every change comes with tests", "Syntax changes: discuss first", "License"]);
    const prose = page.locator(".prose");
    await expect(prose).toContainText("Every bug starts with a GitHub issue");
    await expect(prose).toContainText("NIMBLESITE PTY LTD");
    await expect(prose).toContainText("bundle related work into one large, comprehensive pull request");
    await expect(prose.locator("a[href='/docs/installation/']")).toHaveCount(1);
    await expect(prose.locator("a[href='https://github.com/Nimblesite/osprey-native']")).toHaveCount(1);
    await expect(prose.locator("a[href='https://ospreynative.dev/docs/first-app/']")).toHaveCount(1);
    await expect(prose.locator("a[href='https://github.com/Nimblesite/osprey/blob/main/AGENTS.md']")).toHaveCount(1);
    await expect(prose.locator("a[href='https://github.com/Nimblesite/osprey/tree/main/.agents/rules/']")).toHaveCount(1);
    await expect(prose.locator("a[href='https://github.com/Nimblesite/osprey/blob/main/.agents/rules/tests.md']")).toHaveCount(1);
    await expect(prose.locator("a[href='https://github.com/Nimblesite/osprey/blob/main/LICENSE']")).toHaveCount(1);
    await expect(prose.locator("a[href$='.md']:not([href^='https://'])")).toHaveCount(0);
    await expect(page.locator("footer").getByRole("link", { name: "Contributing", exact: true })).toHaveAttribute("href", "/docs/contributing/");
  });

  // Osprey Packages lives in its own repository ([REPO-SPLIT]): it keeps one short page here that
  // points to its own website and plays its own film.
  test("Osprey Packages is one page that points to its own website and plays its own film", async ({ page }) => {
    const nav = await openDesktopSection(page, "/docs/package-manager/", "Build applications");
    await expect(nav.getByRole("link", { name: "Packages", exact: true })).toHaveAttribute("aria-current", "page");
    await expect(page.locator("h1")).toContainText("Osprey Packages");
    await expect(page.locator('.prose a[href="https://packages.ospreylang.dev/"]').first()).toBeVisible();
    await expect(page.locator('.prose a[href="https://github.com/Nimblesite/osprey-packages"]').first()).toBeVisible();
    await expect(page.locator(".prose h2")).toHaveCount(0);
    await expect(page.locator(".prose figure.video")).toHaveCount(1);
    const player = page.locator('.prose figure.video-embedded[data-video="package-manager"] video');
    await expect(player).toBeVisible();
    const src = await player.locator("source").first().getAttribute("src");
    expect((await page.request.get(src)).status(), src).toBe(200);
    await expect(page.locator('.prose img, script[type="application/ld+json"]:has-text("VideoObject")')).toHaveCount(0);
    await expectRedirect(page.request, "/docs/packages-in-vscode/", "https://packages.ospreylang.dev/docs/");
  });

  // The page answers a question and sends showcases to the examples page: no film or screenshot here.
  test("the applications page says what runs, where, and what does not, and leads to the examples", async ({ page }) => {
    await openDesktopSection(page, "/docs/apps/", "Build applications");
    await expect(page.locator("h1")).toHaveText("What runs on Osprey?");
    const sections = ["Desktop and mobile apps: Osprey Native", "Web servers", "AI and machine learning", "WebAssembly", "What does not run yet"];
    expect(await expectHeadings(page, "h2", sections)).toEqual(sections);
    for (const kind of ["Desktop apps", "Mobile apps", "Web servers", "Command-line tools", "AI models", "Browser programs"]) {
      await expect(page.locator(".prose table tbody tr", { hasText: kind }), kind).toHaveCount(1);
    }
    for (const hash of await page.locator('.prose table a[href^="#"]').evaluateAll((links) => links.map((link) => link.getAttribute("href")))) {
      await expect(page.locator(`h2${hash}`), hash).toHaveCount(1);
    }
    await expectLinks(page, ["https://packages.ospreylang.dev/", "/docs/c-abi/", "/status/"]);
    await expect(page.locator(".prose video, .prose img")).toHaveCount(0);
  });

  // The applications page names each product and leads to the examples page, which plays its film; the
  // split products' own websites and repositories carry their guides ([REPO-SPLIT]).
  test("the applications page shows every product with its film, website and source", async ({ page }) => {
    const nav = await openDesktopSection(page, "/docs/apps/", "Build applications");
    await expect(nav.getByRole("link", { name: "What runs on Osprey", exact: true })).toHaveAttribute("aria-current", "page");
    await expectLinks(page, ["https://ospreynative.dev/", "https://perceptionsynth.studio/", "/docs/package-manager/", "/playground/", "/docs/tutorials/express-typescript/", "/docs/python/#local-llms"]);
    await expectMovedProducts(page);
    await expectNoSidewaysScroll(page);
    const examples = page.locator('.prose a.btn-primary[href="/docs/examples/"]');
    await expect(examples).toHaveCount(1);
    await expect(examples).toBeInViewport();
    await examples.click();
    await expect(page).toHaveURL(/\/docs\/examples\/$/);
    await expectHeadings(page, "h2", ["Perception: a music studio", "Vigil: what is your Mac up to?", "Flosprey: Flutter™ apps without Flutter's engine", "shadcn components on a GPU canvas", "One app on web, Android and iPhone", "Osprey Agent: a native coding agent", "GPU scenes", "Programs to clone and run"]);
    await expectLinks(page, ["https://ospreynative.dev/", "https://perceptionsynth.studio/", "https://github.com/Nimblesite/perception", "https://github.com/Nimblesite/vigil", "https://github.com/Nimblesite/osprey-native/tree/main/src/osprey/examples"]);
    await expectEmbeddedFilms(page, ["perception-bend-a-synth", "light-orchestra", "vigil", "wonderous", "agent-native"]);
    await expectMovedProducts(page);
    await expectNoSidewaysScroll(page);
  });

  for (const height of [600, 900]) {
    test(`each navigation column stays in view and scrolls on its own at ${height}px`, async ({ page }) => {
      await page.setViewportSize({ width: 1440, height });
      await page.goto("/docs/effects/");
      const navigation = page.locator(".docs-nav-desktop");
      await expect(navigation.getByRole("link", { name: "Error handling", exact: true })).toBeInViewport();
      await expect(navigation.getByRole("link", { name: "Effects and handlers", exact: true })).toBeInViewport();
      await page.locator(".prose").hover();
      await page.mouse.wheel(0, 4000);
      await expect.poll(() => page.evaluate(() => window.scrollY)).toBeGreaterThan(2000);
      await expect(navigation).toBeInViewport();
      const outline = page.getByRole("navigation", { name: "On this page" });
      const active = outline.locator('.toc-link.active[aria-current="location"]');
      const article = await page.locator(".prose").boundingBox();
      const tree = await navigation.boundingBox();
      expect(tree.x + tree.width).toBeLessThan(article.x);
      expect((await outline.boundingBox()).x).toBeGreaterThan(article.x + article.width);
      await expect(navigation.locator(".toc-link")).toHaveCount(0);
      await expect(navigation.locator(".active")).toHaveCount(1);
      await expect(active).toHaveCount(1);
      await expect(active).toBeInViewport();
      const pageScroll = await page.evaluate(() => window.scrollY);
      await navigation.hover();
      await page.mouse.wheel(0, 5000);
      await expect.poll(() => navigation.evaluate((nav) => nav.scrollTop + nav.clientHeight >= nav.scrollHeight - 1)).toBe(true);
      expect(await page.evaluate(() => window.scrollY)).toBe(pageScroll);
      const lastLink = navigation.getByRole("link", { name: "Credits", exact: true });
      await expect(lastLink).toBeInViewport();
      await navigation.getByRole("link", { name: "API reference", exact: true }).click();
      await expect(page).toHaveURL(/\/docs\/stdlib\/$/);
    });
  }

  test("mobile docs groups expose the current section and expand on demand", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto("/docs/documentation/");
    const navigation = page.locator(".docs-nav-mobile");
    await expect(navigation).toBeVisible();
    await navigation.locator(":scope > summary").click();
    await expect(navigation.locator(".docs-nav-section-title")).toHaveText(DOC_SECTIONS);
    await expect(navigation.getByRole("link", { name: "Document your modules", exact: true })).toBeVisible();
    const firstApp = navigation.getByRole("link", { name: "My first app", exact: true });
    await expect(firstApp).toBeHidden();
    await navigation.locator("summary", { hasText: "Start" }).click();
    await expect(firstApp).toBeVisible();
    await firstApp.click();
    await expect(page).toHaveURL(/\/docs\/my-first-app\/$/);
  });

  test("mobile reference navigation works without JavaScript", async ({ browser }) => {
    const context = await browser.newContext({ javaScriptEnabled: false, viewport: { width: 390, height: 844 } });
    const page = await context.newPage();
    await page.goto("/docs/functions/map/");
    const navigation = page.locator(".docs-nav-mobile");
    await navigation.locator(":scope > summary").click();
    const functions = navigation.getByRole("link", { name: "API reference", exact: true });
    await expect(functions).toBeVisible();
    await expect(functions).toHaveAttribute("aria-current", "location");
    await navigation.locator("summary", { hasText: "Build applications" }).click();
    await navigation.getByRole("link", { name: "Packages", exact: true }).click();
    await expect(page).toHaveURL(/\/docs\/package-manager\/$/);
    await context.close();
  });

  // Package APIs live on the registry (packages.ospreylang.dev), not on this site; the API reference
  // is one menu item that stays marked on every functions, types, operators and keywords page.
  test("API reference is one menu item covering every built-in reference page", async ({ page }) => {
    expect((await page.request.get("/docs/packages/json/")).status()).toBe(404);
    await page.setViewportSize({ width: 1440, height: 900 });
    await page.goto("/docs/stdlib/");
    const sidebar = page.locator(".docs-nav-desktop");
    for (const old of ["API overview", "Functions", "Types", "Operators", "Keywords", "@osprey/json"]) await expect(sidebar.getByRole("link", { name: old, exact: true }), old).toHaveCount(0);
    await expect(sidebar.getByRole("link", { name: "API reference", exact: true })).toHaveAttribute("aria-current", "page");
    await expect(page.locator('.prose a[href="https://packages.ospreylang.dev/"]')).toHaveCount(1);
    for (const href of ["/docs/functions/", "/docs/types/", "/docs/operators/", "/docs/keywords/"]) {
      await page.goto("/docs/stdlib/");
      await page.locator(`.prose a[href="${href}"]`).click();
      await expect(page).toHaveURL(new RegExp(`${href}$`));
      await expect(sidebar.getByRole("link", { name: "API reference", exact: true }), href).toHaveAttribute("aria-current", "location");
    }
  });

  // The name is the released one, and a test keeps its name [CI-CODE-RULES]. The page is one file in one flavor as before; since
  // its JSON sample went, that flavor is ML (`mlTwins: manual`), as in its film.
  test("keeps the single-file first app tutorial in Default flavor", async ({ page }) => {
    await page.goto("/docs/my-first-app/");
    await expect(page.locator('.prose pre[data-flavor="ml"]')).not.toHaveCount(0);
    await expect(page.locator('.prose pre[data-flavor="default"]')).toHaveCount(0);
  });
});

test("long-form pages share an outline and only documentation pages include the page tree", async ({ page }) => {
  for (const [width, panel] of [[1440, ".docs-nav-desktop"], [390, ".docs-nav-mobile"]]) {
    await page.setViewportSize({ width, height: 900 });
    for (const url of ["/docs/", "/docs/effects/", "/spec/0001-introduction/", "/credits/", "/status/", "/docs/types/"]) {
      await page.goto(url);
      await expect(page.locator(".toc-aside"), url).toHaveCount(1);
      await expect(page.locator(".toc, .toc-title"), url).toHaveCount(0);
      await expect(page.locator(`${panel} .docs-nav-section-title`).filter({ hasText: "Reference" }), url).toHaveCount(1);
      await expect(page.locator(`${panel} .docs-nav-list a[aria-current]`), url).toHaveCount(1);
    }
    for (const url of ["/blog/2026-11-03-osprey-agent-and-pydantic-ai-port/", "/blog/2026-10-05-effect-handlers-you-can-call/", "/blog/2026-10-25-python-packages-osprey-uv/"]) {
      await page.goto(url);
      await expect(page.locator(".toc-aside"), url).toHaveCount(1);
      await expect(page.locator(".prose-outline > summary, .prose-outline-title"), url).toHaveText(["On this page", "On this page"]);
      await expect(page.locator(".toc-aside").getByText(/Start here|Documentation|Browse documentation|Mathlib/), url).toHaveCount(0);
      if (width < 1024) await page.locator(".prose-outline > summary").click();
      const first = page.locator(`.prose-outline .toc-link`).first();
      await expect(first, url).toBeVisible();
      const target = (await first.getAttribute("href")).slice(1);
      await first.click();
      await expect(page.locator(`.prose-outline .toc-link.active`), url).toHaveAttribute("href", `#${target}`);
    }
  }
});

async function expectAtRest(page, id, height, name) {
  // The heading settles in view, below the sticky header and (on mobile) the sticky menu bar.
  const clear = await page.evaluate(() => Math.max(...[".site-header", ".toc-aside"].map((s) => {
    const r = document.querySelector(s).getBoundingClientRect();
    return ["sticky", "fixed"].includes(getComputedStyle(document.querySelector(s)).position) && r.bottom < 200 ? r.bottom : 0;
  })));
  await expect.poll(() => page.locator(`#${id}`).evaluate(async (h, [top, bottom]) => {
    const before = h.getBoundingClientRect().top;
    await new Promise((resolve) => { setTimeout(resolve, 100); });
    const r = h.getBoundingClientRect();
    // While the page still glides, the outline's links can move from under the pointer, and the next click misses.
    return r.top === before && Math.round(r.top) >= top && r.bottom <= bottom;
  }, [Math.floor(clear), height]), `${name} settles in view`).toBe(true);
}

for (const [width, height] of [[1440, 900], [390, 844]]) {
  test(`choosing a heading in the side panel selects it at ${width}px`, async ({ browser }) => {
    const context = await browser.newContext({ viewport: { width, height }, hasTouch: width < 1024 });
    const page = await context.newPage();
    await page.goto("/docs/my-first-app/");
    const names = ["Step 3: Read the file", "Step 4: Turn each line into a payment", "Step 5: Find what repeats", "Use your own statement", "Step 1: Set up VS Code", "Step 6: Add up the cost", "Next steps"];
    for (const name of names) {
      if (width < 1024) await page.locator(".prose-outline > summary").click();
      const link = page.locator(`.prose-outline .toc-link`, { hasText: name });
      await (width < 1024 ? link.tap() : link.click());
      await expect(page.locator(`.prose-outline .toc-link.active`), `${name} is selected`).toHaveText(name);
      await expectAtRest(page, (await link.getAttribute("href")).slice(1), height, name);
    }
    // Scrolling by hand after a choice hands selection back to the scroll position.
    await page.mouse.move(width / 2, height / 2);
    await page.mouse.wheel(0, -400);
    await page.keyboard.press("Home");
    await expect(page.locator(`.prose-outline .toc-link.active`)).toHaveText("Step 1: Set up VS Code");
    await context.close();
  });
}

// Vigil and Perception have their sections on the examples page, which the applications page leads to.
test("the docs index sends each product to the applications page and each split site [REPO-SPLIT]", async ({ page }) => {
  await page.goto("/docs/");
  await expect(page.locator("article h2", { hasText: "Build applications" })).toHaveCount(1);
  await expect(page.locator('article img[src*="/images/native/"]')).toHaveCount(0);
  const links = page.locator('xpath=//article//h2[normalize-space()="Build applications"]/following-sibling::ul[1]/li/strong/a');
  await expect(links.first()).toHaveText("Osprey Native");
  for (const [name, path] of [["Osprey Native", "/docs/apps/#desktop-and-mobile-apps-osprey-native"], ["Vigil", "/docs/examples/#vigil-what-is-your-mac-up-to"], ["Perception", "/docs/examples/#perception-a-music-studio"], ["Packages", "/docs/package-manager/"], ["WebAssembly", "/docs/apps/#webassembly"]]) {
    await expect(links.filter({ hasText: name }), name).toHaveAttribute("href", path);
    const [route, hash] = path.split("#");
    await page.goto(route);
    await expect(page.locator(hash ? `h2#${hash}` : "h1"), path).toHaveCount(1);
    await page.goto("/docs/");
  }
  const footer = page.locator("footer");
  for (const [name, site] of [["Osprey Native", "https://ospreynative.dev/"], ["Osprey Packages", "https://packages.ospreylang.dev/"], ["Perception", "https://perceptionsynth.studio/"], ["Applications", "/docs/apps/"], ["Examples", "/docs/examples/"]]) {
    await expect(footer.getByRole("link", { name, exact: true })).toHaveAttribute("href", site);
  }
});

// [WEBSITE-ASSET-VERSIONS] On 2026-11-06 iPhone Safari lost the documentation
// menu: it kept the previous deploy's prose.css, which hid the menu for markup
// the new HTML no longer had. Every page must reach every section on a phone,
// in Safari and Chromium, and every stylesheet and script URL must name the
// exact bytes it serves, so a browser can never pair new HTML with old CSS.
const { createHash } = require("node:crypto");
// Every menu link in order; a link may leave the site, such as the package manager's spec in its own
// repository. DOC_PAGES are the site pages among them, each opened below.
const DOC_LINKS = require("../src/_data/navigation.json").docs.flatMap((section) => section.items.map((item) => item.url));
const DOC_PAGES = DOC_LINKS.filter((url) => url.startsWith("/"));
// Full-screen tools in the documentation menu use their own page layout; on a
// phone they reach the documentation through the site menu's Docs link.
const STANDALONE = ["/playground/"];
const SECTION_LINKS = ".docs-nav-section > .docs-nav-list > li > a";
// WebKit runs one page of each layout (the first page of every section, and the wide benchmarks
// layout); Chromium runs every page. Every menu page uses one of those two layouts.
const SAFARI_PAGES = [...require("../src/_data/navigation.json").docs.map((section) => section.items[0].url), "/benchmarks/"];
const PHONES = [{ width: 320, height: 568 }, { width: 390, height: 844 }, { width: 430, height: 932 }, { width: 1024, height: 768 }];

test.describe("mobile documentation menu", () => {
  test("menus open with brief motion and respect a live reduced-motion change @safari", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.emulateMedia({ reducedMotion: "no-preference" });
    await page.goto("/docs/");
    for (const [control, panel] of [
      ["#mobile-menu-toggle", "#site-navigation"],
      [".docs-nav-mobile > summary", ".docs-nav-mobile nav"],
      [".prose-outline > summary", ".prose-outline nav"],
    ]) {
      await page.locator(control).click();
      const menu = page.locator(panel);
      await expect(menu).toBeVisible();
      await expect(menu).not.toHaveCSS("animation-name", "none");
      expect(await menu.evaluate(el => parseFloat(getComputedStyle(el).animationDuration))).toBeLessThanOrEqual(0.2);
      await page.emulateMedia({ reducedMotion: "reduce" });
      await expect(menu).toHaveCSS("animation-name", "none");
      await page.keyboard.press("Escape");
      await expect(menu).toBeHidden();
      await page.emulateMedia({ reducedMotion: "no-preference" });
    }
  });

  test("phone panels are mutually exclusive and dismissible @safari", async ({ page }) => {
    await page.setViewportSize({ width: 320, height: 568 });
    await page.goto("/docs/");
    const docs = page.locator(".docs-nav-mobile > summary");
    const outline = page.locator(".prose-outline > summary");
    const pages = page.getByRole("navigation", { name: "Documentation pages" });
    const headings = page.getByRole("navigation", { name: "On this page" });
    for (const control of [docs, outline]) {
      await expect(control).toBeInViewport({ ratio: 1 });
      expect((await control.boundingBox()).height).toBeGreaterThanOrEqual(48);
    }
    await docs.click();
    await expect(pages).toBeVisible();
    await outline.click();
    await expect(pages).toBeHidden();
    await expect(headings).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(headings).toBeHidden();
    await expect(outline).toBeFocused();
    await docs.click();
    await page.locator("#mobile-menu-toggle").click();
    await expect(pages).toBeHidden();
    await expect(page.locator("#site-navigation")).toBeVisible();
    await page.keyboard.press("Escape");
    await outline.click();
    await page.mouse.click(10, 550);
    await expect(headings).toBeHidden();
    await page.goto("/docs/proofs/dependent-types/");
    await docs.click();
    const current = pages.locator("a[aria-current]");
    await expect(current).toHaveText("Dependent types");
    await expect(current).toBeInViewport({ ratio: 1 });
    await page.setViewportSize({ width: 1250, height: 640 });
    await expect(page.locator(".docs-nav-desktop .active")).toBeInViewport();
    await page.setViewportSize({ width: 320, height: 568 });
    await expect(pages).toBeHidden();
  });

  test("WebKit covers both menu layouts", () => {
    expect(SAFARI_PAGES.filter((url) => !DOC_PAGES.includes(url))).toEqual([]);
    expect(SAFARI_PAGES).toContain("/benchmarks/");
    expect(new Set(SAFARI_PAGES).size).toBe(SAFARI_PAGES.length);
  });

  for (const url of DOC_PAGES.filter((url) => !STANDALONE.includes(url))) {
    test(`${url} opens every documentation section from the phone menu${SAFARI_PAGES.includes(url) ? " @safari" : ""}`, async ({ page }) => {
      // One load, then every width: the media queries re-apply on resize, so each width is checked
      // on the same page without paying for four navigations (the job has an 8-minute budget).
      await page.setViewportSize(PHONES[0]);
      await page.goto(url);
      const menu = page.locator(".docs-nav-mobile"), summary = menu.locator(":scope > summary");
      // Everything a width shows, read in one round trip; each field is then asserted exactly.
      const snapshot = () => page.evaluate(([links, url]) => {
        const shown = (el) => !!el && el.getClientRects().length > 0 && getComputedStyle(el).visibility !== "hidden";
        const menu = document.querySelector(".docs-nav-mobile"), summary = menu?.querySelector(":scope > summary");
        const box = summary?.getBoundingClientRect(), current = menu?.querySelector(`${links}[href="${url}"]`);
        return {
          summary: shown(summary), text: summary?.textContent.trim(), desktop: shown(document.querySelector(".docs-nav-desktop")),
          inView: !!box && box.top >= 0 && box.bottom <= innerHeight, height: box?.height ?? 0, width: menu?.parentElement.getBoundingClientRect().width ?? 0,
          open: menu?.open ?? false, sections: [...(menu?.querySelectorAll(".docs-nav-section-title") ?? [])].map((el) => el.textContent.trim()),
          hrefs: [...(menu?.querySelectorAll(links) ?? [])].map((a) => a.getAttribute("href")),
          current: current?.getAttribute("aria-current") ?? null, currentShown: shown(current),
        };
      }, [SECTION_LINKS, url]);
      for (const viewport of PHONES) {
        await page.setViewportSize(viewport);
        const at = `${url} at ${viewport.width}px`, closed = await snapshot();
        expect([closed.summary, closed.text, closed.inView, closed.desktop, closed.open], `${at} shows the closed menu, not the desktop panel`)
          .toEqual([true, "Docs", true, false, false]);
        expect(closed.height, `${at}: the menu is a full-size touch target`).toBeGreaterThanOrEqual(48);
        expect(closed.width, `${at}: the menu spans the content column`).toBeGreaterThan(Math.min(viewport.width, 700) * 0.8);
        await summary.click();
        await expect(menu).toHaveAttribute("open", "");
        const open = await snapshot();
        expect(open.sections, `${at} lists every section`).toEqual(DOC_SECTIONS);
        expect(open.hrefs, `${at} lists every page in order`).toEqual(DOC_LINKS);
        expect([open.current, open.currentShown], `${at} marks and shows the current page in its open section`).toEqual(["page", true]);
        await summary.click();
        await expect(menu).not.toHaveAttribute("open", "");
      }
    });
  }

  for (const url of STANDALONE) {
    test(`${url} reaches the documentation from the site menu on a phone @safari`, async ({ page }) => {
      await page.setViewportSize({ width: 390, height: 844 });
      await page.goto(url);
      await expect(page.locator(".docs-nav-mobile")).toHaveCount(0);
      await page.locator("#mobile-menu-toggle").click();
      await page.locator("#site-navigation > li > a", { hasText: "Docs" }).click();
      await expect(page).toHaveURL(/\/docs\/$/);
      await expect(page.locator(".docs-nav-mobile > summary")).toBeVisible();
    });
  }

  test("the phone menu walks from the docs index through every section @safari", async ({ page }) => {
    await page.setViewportSize({ width: 390, height: 844 });
    await page.goto("/docs/");
    const menu = page.locator(".docs-nav-mobile");
    for (const target of [DOC_PAGES[1], DOC_PAGES[DOC_PAGES.length - 1], "/docs/"]) {
      await menu.locator(":scope > summary").click();
      const link = menu.locator(`${SECTION_LINKS}[href="${target}"]`);
      const group = link.locator("xpath=ancestor::details[contains(@class,'docs-nav-section')]");
      if ((await group.getAttribute("open")) === null) await group.locator(":scope > summary").click();
      await link.click();
      await expect(page).toHaveURL(new RegExp(`${target.replace(/\//g, "\\/")}$`));
      await expect(menu.locator(":scope > summary")).toBeVisible();
    }
  });
});

test.describe("versioned stylesheets and scripts", () => {
  const sha = (body) => createHash("sha256").update(body).digest("hex").slice(0, 12);
  const LOCAL = /^\/(?!\/)[^?#]+\.(?:css|js|mjs|wasm|json)(\?v=[0-9a-f]+)?$/;
  const VENDOR = /^\/(?:assets\/vendor|wasm\/build\/ferroui)\//;
  const JS_REF = /(["'])((?:\/(?!\/)|\.\.?\/)[^?#"'\s]+\.(?:js|mjs|wasm|json)(?:\?v=[0-9a-f]+)?)\1/g;

  async function expectVersioned(request, base, refs, seen) {
    for (const ref of refs) {
      const url = new URL(ref, base);
      if (url.origin !== new URL(base).origin || !LOCAL.test(url.pathname + url.search) || seen.has(url.href)) continue;
      seen.add(url.href);
      const response = await request.get(url.href);
      expect(response.ok(), `${url.pathname} is served`).toBe(true);
      const body = await response.body();
      expect(url.search, `${url.pathname} carries a content version`).toBe(`?v=${sha(body)}`);
      if (url.pathname.endsWith(".css")) {
        const imports = [...body.toString("utf8").matchAll(/url\(\s*["']?([^"')\s]+)/g)].map(([, href]) => href);
        await expectVersioned(request, url.href, imports, seen);
      } else if (/\.(?:js|mjs)$/.test(url.pathname) && !VENDOR.test(url.pathname)) {
        const imports = [...body.toString("utf8").matchAll(JS_REF)].map(([, , href]) => href);
        await expectVersioned(request, url.href, imports, seen);
      }
    }
  }

  test("every page's local CSS, JS, Worker and Wasm URLs name the bytes they serve", async ({ page, request }) => {
    const seen = new Set();
    for (const url of ["/", "/docs/", "/docs/effects/", "/spec/0001-introduction/", "/blog/", "/playground/"]) {
      await page.goto(url);
      const refs = await page.evaluate(() => [
        ...[...document.querySelectorAll('link[rel="stylesheet"][href]')].map((el) => el.getAttribute("href")),
        ...[...document.querySelectorAll("script[src]")].map((el) => el.getAttribute("src")),
      ]);
      const local = refs.filter((ref) => !/^https?:/.test(ref));
      expect(local.length, `${url} loads site stylesheets and scripts`).toBeGreaterThan(1);
      for (const ref of local) expect(ref, `${url} references ${ref} with a version`).toMatch(/\?v=[0-9a-f]{12}$/);
      await expectVersioned(request, page.url(), local, seen);
    }
    for (const required of [
      "/css/prose.css?v=",
      "/js/wasm-compiler-worker.mjs?v=",
      "/js/wasm-app-worker.mjs?v=",
      "/wasm/browser-compiler.mjs?v=",
      "/wasm/build/ferroui-abi.json?v=",
      "/wasm/build/osprey-browser.wasm?v=",
      "/wasm/build/osprey_runtime_wasm_arc.wasm?v=",
    ]) {
      expect([...seen].some((href) => href.includes(required)), `${required} is versioned`).toBe(true);
    }
  });
});
