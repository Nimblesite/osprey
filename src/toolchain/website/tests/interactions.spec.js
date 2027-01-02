const { test, expect, paintedColours, openInstallation, scaledTimeout } = require("./helpers");

// The buttons are the queries the Osprey program printed, in its order.
async function queriesOfTheProgram(database) {
  const sql = database.getByLabel("SQL query");
  await expect(database.locator(".database-queries button")).toHaveText(["Revenue by region", "Top products by revenue", "Order grade mix", "Biggest orders"]);
  await expect(sql).toHaveValue(/^SELECT region, SUM\(qty \* price\) AS revenue/);
  await database.getByRole("button", { name: "Order grade mix" }).click();
  await expect(database.locator(".database-table th")).toHaveText(["grade", "orders", "revenue"]);
  await expect(database.locator(".database-table tbody tr")).toHaveCount(3);
  await expect(database.locator(".database-table")).toContainText("Premium");
  await expect(database.locator(".database-table table")).toBeVisible();
  await expect(database.locator(".database-editor .token.keyword").first()).toBeVisible();
  await expect(sql, "the plain text never covers its coloured copy").toHaveCSS("color", "rgba(0, 0, 0, 0)");
}

// The program is beside its database, and a row the reader adds is found by the next query.
async function sourceAndOwnRows(page, database) {
  await expect(page.locator("#editor")).toBeVisible();
  await expect(page.locator("#editor .view-line span[class^=mtk]").first()).toBeVisible();
  const query = async (sql) => {
    await database.getByLabel("SQL query").fill(sql);
    await database.getByRole("button", { name: "Run query" }).click();
  };
  await query("INSERT INTO sales VALUES (9, 'TestBrew', 'North', 1, 14);");
  await expect(database.getByRole("status")).toHaveText("Done. 1 changed.");
  await expect(database.locator(".database-totals tr", { hasText: "order count" }).locator("td")).toHaveText(["order count", "8", "9"]);
  await expect(database.locator(".database-totals")).toContainText("Rows you change here change only in SQLite.");
  await query("SELECT product FROM sales WHERE product = 'TestBrew';");
  await expect(database.locator(".database-table")).toContainText("TestBrew");
  await expect(database.getByRole("status")).toHaveText("1 row");
}

test.describe("desktop interactions", () => {
  test.use({ viewport: { width: 1440, height: 900 } });

  test("nav links navigate to the right pages", async ({ page }) => {
    await page.goto("/");
    const menu = page.locator("#site-navigation");
    await expect(menu.locator("li a")).toHaveText(["Docs", "Examples", "Playground", "Blog", "GitHub"]);
    await menu.getByRole("link", { name: "Docs", exact: true }).click();
    await expect(page).toHaveURL(/\/docs\/$/);
    const guide = page.locator(".docs-nav-desktop").getByRole("link", { name: "Error handling", exact: true });
    await guide.click();
    await expect(page).toHaveURL(/\/docs\/error-handling\/$/);
    await expect(guide).toHaveAttribute("aria-current", "page");
    await expect(menu.locator('[aria-current="location"]')).toHaveText("Docs");
    await menu.getByRole("link", { name: "Blog", exact: true }).click();
    await expect(page).toHaveURL(/\/blog\/$/);
  });

  test("Docs is one link, active on pages listed only in the docs sidebar, and Discord is the header's button", async ({ page }) => {
    for (const url of ["/docs/", "/spec/language/", "/spec/0001-introduction/", "/docs/releases/", "/credits/", "/benchmarks/"]) {
      await page.goto(url);
      await expect(page.locator(".nav-group, #site-navigation summary")).toHaveCount(0);
      const docs = page.locator("#site-navigation").getByRole("link", { name: "Docs", exact: true });
      await expect(docs).toHaveAttribute("href", "/docs/");
      await expect(docs, url).toHaveClass(/active/);
    }
    for (const [url, label] of [["/docs/examples/", "Examples"], ["/playground/", "Playground"], ["/blog/", "Blog"], ["/", null]]) {
      await page.goto(url);
      const active = page.locator("#site-navigation a.active");
      if (label) await expect(active, url).toHaveText(label);
      else await expect(active, url).toHaveCount(0);
    }
    const discord = page.locator(".nav-actions .nav-cta");
    await expect(discord).toHaveText("Discord");
    await expect(discord).toHaveAttribute("href", "https://discord.gg/VvFk7kuBNE");
    const [cta, links] = await Promise.all([discord.boundingBox(), page.locator("#site-navigation").boundingBox()]);
    expect(cta.x, "Discord sits right of the menu").toBeGreaterThan(links.x + links.width);
  });

  test("header links work without JavaScript", async ({ browser }) => {
    for (const width of [1440, 390]) {
      const context = await browser.newContext({ javaScriptEnabled: false, viewport: { width, height: 900 } });
      const page = await context.newPage();
      await page.goto("/");
      await page.locator("#site-navigation").getByRole("link", { name: "Docs", exact: true }).click();
      await expect(page).toHaveURL(/\/docs\/$/);
      await context.close();
    }
  });

  test("logo returns to home", async ({ page }) => {
    await page.goto("/spec/0001-introduction/");
    await page.locator(".logo").click();
    await expect(page).toHaveURL(/\/$/);
    await expect(page.locator(".hero")).toBeVisible();
  });

  test("hero fills the viewport before scroll", async ({ page }) => {
    await page.goto("/");
    const { heroH, winH } = await page.evaluate(() => ({
      heroH: document.querySelector(".hero").getBoundingClientRect().height,
      winH: window.innerHeight,
    }));
    // Hero + the in-flow sticky header should cover the viewport.
    expect(heroH).toBeGreaterThanOrEqual(winH - 70);
    // The next section must start below the fold.
    const nextTop = await page.evaluate(
      () => document.querySelector("#showcase").getBoundingClientRect().top
    );
    expect(nextTop).toBeGreaterThanOrEqual(winH - 5);
  });

  test("hero has a title and two working CTAs", async ({ page }) => {
    await page.goto("/");
    await expect(page.locator(".hero-title")).toContainText("Safe, elegant, fast.");
    await expect(page.locator(".hero-title")).not.toContainText("Logic");
    await expect(page.locator(".hero-actions .btn")).toHaveCount(2);
    await expect(page.locator(".home > section").nth(1)).toHaveId("showcase");
    await expect(page.locator("#showcase #examples")).toBeVisible();
    await openInstallation(page);
    await page.goto("/");
    await page.locator(".hero-actions .btn", { hasText: "Try Osprey Online" }).click();
    await expect(page).toHaveURL(/\/playground\/$/);
  });

  test("install is a compact strip that leads to the getting started guide", async ({ page }) => {
    await page.goto("/");
    await openInstallation(page);
    const guide = page.locator("article");
    await expect(page).toHaveURL(/\/docs\/installation\/$/);
    await expect(guide.locator("h2").first()).toContainText("Recommended");
    await expect(guide.locator("pre").first()).toHaveText("code --install-extension nimblesite.osprey");
    await expect(guide.locator("#macos")).toBeVisible();
    await expect(guide.locator("#linux")).toBeVisible();
    await expect(guide.locator("#windows")).toBeVisible();
    await expect(guide).toContainText("brew install nimblesite/tap/osprey");
    await expect(guide).toContainText("scoop install osprey");
    await expect(guide).toContainText("scoop bucket add nimblesite https://github.com/Nimblesite/scoop-bucket");
    await checkInstallCommands(page, guide);
  });

  async function checkInstallCommands(page, guide) {
    for (const width of [1280, 390]) {
      await page.setViewportSize({ width, height: 900 });
      for (const command of ["code --install-extension nimblesite.osprey", "brew install nimblesite/tap/osprey", "scoop bucket add nimblesite https://github.com/Nimblesite/scoop-bucket", "scoop install osprey"]) {
        const block = guide.locator("pre", { hasText: command }).first();
        await expect(block, command).toBeVisible();
        expect(await block.evaluate((el) => el.scrollWidth <= el.clientWidth || ["auto", "scroll"].includes(getComputedStyle(el).overflowX)), `${command} is cut off at ${width}px`).toBe(true);
      }
    }
  }

  test("wasm demo seeds a browser SQLite db and runs queries", async ({ page }) => {
    await page.route("https://cdn.jsdelivr.net/**", (route) => route.abort());
    for (const asset of ["/wasm/wasi-shim.mjs", "/playground/samples/studio.osp", "/wasm/build/osprey-browser.wasm"]) {
      const res = await page.request.get(asset);
      expect(res.status(), `${asset} status`).toBe(200);
    }
    // The old page's address opens the example: the Osprey program ran, SQLite loaded, and the database is seeded.
    await page.goto("/wasm/");
    await page.getByRole("button", { name: "Run", exact: true }).click();
    const database = page.locator(".database");
    await expect(database.locator(".database-totals")).toContainText("SQLite gets the same totals.", { timeout: scaledTimeout(60_000) });
    for (const [total, osprey, sqlite] of [["order count", "8", "8"], ["total units", "42", "42"], ["total revenue", "483", "483"], ["revenue tier", "FLAGSHIP", "–"], ["premium orders", "4", "4"]]) {
      await expect(database.locator(".database-totals tr", { hasText: total }).locator("td")).toHaveText([total, osprey, sqlite]);
    }
    await expect(page.locator("h1")).toHaveText("Osprey Playground");
    await queriesOfTheProgram(database);
    await expect(page.locator("#tab-ferroui")).toHaveAttribute("aria-selected", "true");
    await sourceAndOwnRows(page, database);
  });

  test("prose page headings track scrolling in their own outline", async ({ page }) => {
    await page.goto("/spec/0001-introduction/");
    await expect(page.locator(".toc, .toc-aside nav:not(.docs-nav)")).toHaveCount(0);
    const links = page.locator(".prose-outline .toc-link");
    expect(await links.count()).toBeGreaterThan(0);

    // Clicking a TOC link jumps to that section.
    const second = links.nth(1);
    const href = await second.getAttribute("href");
    await second.click();
    await expect(page).toHaveURL(new RegExp(href.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "$"));
    const targetVisible = await page.locator(href).isVisible();
    expect(targetVisible).toBeTruthy();

    // Scrolling by hand clears the clicked section and updates the active link.
    const active = page.locator(".prose-outline .toc-link.active");
    await expect(active).toHaveAttribute("href", href);
    await page.locator(href).hover();
    await page.mouse.wheel(0, -10_000);
    await expect.poll(() => page.evaluate(() => window.scrollY)).toBe(0);
    await expect(active).toHaveCount(1);
    await expect(active).toHaveAttribute("href", await links.first().getAttribute("href"));
  });

  test("prose headings render as plain text, not links", async ({ page }) => {
    await page.goto("/spec/0001-introduction/");
    const h2 = page.locator(".prose h2").first();
    const color = await h2.evaluate((el) => getComputedStyle(el).color);
    // on-surface (#dce1fb) — NOT the cyan link colour (#77d7f4 / #bdeeff).
    expect(color).toBe("rgb(220, 225, 251)");
  });
});

test("proof steps and bullets keep a clear gutter and separate wrapped items @safari", async ({ page }) => {
  await page.goto("/docs/proofs/formal-verification/");
  await page.evaluate(() => document.fonts.ready);
  for (const [heading, count, indent] of [
    ["what-makes-a-proof-count", 5, 34],
    ["the-problem-giving-memory-back", 3, 24],
  ]) {
    const list = page.locator(`#${heading} + p + :is(ol, ul)`);
    await expect(list.getByRole("listitem")).toHaveCount(count);
    const { gutter, gaps, overflow } = await list.evaluate(el => {
      const rows = [...el.children].map(item => item.getBoundingClientRect());
      const gutter = el.querySelector("strong").getBoundingClientRect().left - el.getBoundingClientRect().left;
      const gaps = rows.slice(1).map((row, i) => row.top - rows[i].bottom);
      return { gutter, gaps, overflow: el.scrollWidth - el.clientWidth };
    });
    expect(gutter).toBeGreaterThanOrEqual(indent);
    expect(Math.min(...gaps)).toBeGreaterThanOrEqual(10);
    expect(overflow).toBeLessThanOrEqual(0);
  }
});

test.describe("blog search and social metadata", () => {
  const path = "/blog/2026-07-25-semver-is-all-lies-please-stop/";
  const image = "https://www.ospreylang.dev/assets/images/blog/semver-is-all-lies-please-stop.png";

  test("SemVer article exposes its editorial image and complete BlogPosting data", async ({ page }) => {
    await page.goto(path, { waitUntil: "domcontentloaded" });
    await expect(page).toHaveTitle("SemVer Is All Lies. Please Stop");
    await expect(page.locator('meta[property="og:image"]')).toHaveAttribute("content", image);
    await expect(page.locator('meta[name="twitter:image"]')).toHaveAttribute("content", image);
    await expect(page.locator('meta[property="article:author"]')).toHaveAttribute(
      "content",
      "https://www.christianfindlay.com/"
    );
    await expect.poll(() => page.locator(".prose-hero")
      .evaluate((element) => element.currentSrc && new URL(element.currentSrc).pathname))
      .toBe("/assets/images/blog/semver-is-all-lies-please-stop.webp");

    const data = JSON.parse(await page.locator('script[type="application/ld+json"]').textContent());
    const post = data["@graph"].find((item) => item["@type"] === "BlogPosting");
    expect(post).toMatchObject({
      headline: "SemVer Is All Lies. Please Stop",
      mainEntityOfPage: { "@type": "WebPage", "@id": `https://www.ospreylang.dev${path}` },
      publisher: { "@id": "https://www.ospreylang.dev/#organization" },
      author: { name: "Christian Findlay", url: "https://www.christianfindlay.com/" },
    });
    expect(Array.isArray(post.image)).toBe(true);
    expect(post.image.length).toBeGreaterThanOrEqual(6);
    expect(post.image[0]).toMatchObject({
      "@type": "ImageObject",
      url: image,
      contentUrl: image,
      width: 1600,
      height: 840,
      representativeOfPage: true,
    });
    expect(post.description).toContain("Osprey's package manager");
    expect(post.dateModified).toBe(post.datePublished);

    const breadcrumb = data["@graph"].find((item) => item["@type"] === "BreadcrumbList");
    expect(breadcrumb.itemListElement.map((item) => item.name)).toEqual([
      "Home",
      "Blog",
      "SemVer Is All Lies. Please Stop",
    ]);
  });

  test("the two error model covers follow their cards to the article and social preview @safari", async ({ page }) => {
    for (const [slug, image, subject] of [
      ["2026-12-13-designing-osprey-error-model-proofs-benchmarks-review", "three-agents-error-model", /drafting pens/i],
      ["2026-12-12-error-handling-without-exceptions-result-use-try", "error-handling-result-use-try", /marble/i],
    ]) {
      await page.goto("/blog/");
      const path = `/assets/images/blog/${image}`;
      const cover = page.locator(`.card-media[href="/blog/${slug}/"] img`);
      await expect(cover).toHaveAttribute("src", path + ".png");
      await cover.click();
      await expect(page).toHaveURL(new RegExp(`/blog/${slug}/$`));
      const hero = page.locator(".prose-hero");
      await expect(hero).toHaveAttribute("alt", subject);
      await expect.poll(() => hero.evaluate(img => [new URL(img.currentSrc).pathname, img.naturalWidth, img.naturalHeight]))
        .toEqual([path + ".webp", 1600, 840]);
      await expect(page.locator('meta[property="og:image"]')).toHaveAttribute("content", "https://www.ospreylang.dev" + path + ".png");
    }
  });

  test("blog prioritises the newest article and links to error handling with WebP art, SEO, diagram and runnable example", async ({ page }, testInfo) => {
    const { executeExample } = require("./helpers");
    const slug = "/blog/2026-12-12-error-handling-without-exceptions-result-use-try/";
    const heroPng = "https://www.ospreylang.dev/assets/images/blog/error-handling-result-use-try.png";
    await page.goto("/blog/", { waitUntil: "domcontentloaded" });
    const cards = page.locator(".blog-posts .card");
    const dates = await cards.locator("time").evaluateAll(times => times.map(t => t.dateTime));
    expect(dates).toEqual([...dates].sort().reverse());
    const article = cards.locator(`.card-title a[href="${slug}"]`);
    await expect(article).toHaveText("Result, use, and try: Error Handling Without Exceptions");
    const covers = await cards.locator(".card-media img").evaluateAll(images =>
      images.map(img => [img.closest(".card").matches(":first-child"), img.loading, img.fetchPriority]));
    expect(covers.length).toBeGreaterThan(1);
    for (const [lead, loading, priority] of covers) {
      expect([loading, priority]).toEqual(lead ? ["eager", "high"] : ["lazy", "auto"]);
    }

    await article.click();
    await expect(page).toHaveURL(new RegExp(`${slug}$`));
    await expect(page).toHaveTitle("Result, use, and try: Error Handling Without Exceptions");
    await expect(page.locator('meta[property="og:image"]')).toHaveAttribute("content", heroPng);
    await expect(page.locator('meta[name="twitter:image"]')).toHaveAttribute("content", heroPng);
    await expect(page.locator(".prose-hero")).toHaveAttribute("loading", "eager");
    await expect(page.locator(".prose-hero")).toHaveAttribute("fetchpriority", "high");
    await expect.poll(() => page.locator(".prose-hero").evaluate((el) => new URL(el.currentSrc).pathname))
      .toBe("/assets/images/blog/error-handling-result-use-try.webp");
    await expect(page.locator("figure.diagram pre.mermaid svg")).toBeVisible();

    const data = JSON.parse(await page.locator('script[type="application/ld+json"]').textContent());
    const post = data["@graph"].find((item) => item["@type"] === "BlogPosting");
    expect(post).toMatchObject({
      headline: "Result, use, and try: Error Handling Without Exceptions",
      mainEntityOfPage: { "@type": "WebPage", "@id": `https://www.ospreylang.dev${slug}` },
      author: { name: "Christian Findlay", url: "https://www.christianfindlay.com/" },
    });
    expect(Array.isArray(post.image)).toBe(true);
    expect(post.image.length).toBeGreaterThanOrEqual(5);
    expect(post.image[0]).toMatchObject({
      "@type": "ImageObject",
      url: heroPng,
      contentUrl: heroPng,
      width: 1600,
      height: 840,
      representativeOfPage: true,
    });
    const text = (await page.locator("article.prose").innerText()).toLowerCase();
    expect(text).not.toContain("algebraic effect");
    expect(text).not.toContain("continuation");
    const snippet = await page.locator("pre > code.language-osprey", { hasText: "fn charge(" }).textContent();
    expect(await executeExample(snippet, testInfo.outputPath("blog-error-handling/charge.osp")))
      .toBe("charged Ada 120\ndeclined: Bob needs 120, has 50\nfallback\n");
  });

  test("repo-split article keeps WebP art, social cards and Mermaid diagram [REPO-SPLIT]", async ({ page }) => {
    const slug = "/blog/2026-12-06-splitting-osprey-into-four-repositories/";
    const heroPng = "https://www.ospreylang.dev/assets/images/blog/splitting-osprey-repos.png";
    await page.goto("/blog/", { waitUntil: "domcontentloaded" });
    const card = page.locator(".blog-posts .card", { has: page.locator(`.card-title a[href="${slug}"]`) });
    await expect(card).toHaveCount(1);
    await expect(card.locator(".card-media img")).toHaveAttribute("loading", "lazy");

    await card.locator(".card-title a").click();
    await expect(page).toHaveURL(new RegExp(`${slug}$`));
    await expect(page.locator('meta[property="og:image"]')).toHaveAttribute("content", heroPng);
    await expect(page.locator('meta[name="twitter:image"]')).toHaveAttribute("content", heroPng);
    await expect(page.locator(".prose-hero")).toHaveAttribute("fetchpriority", "high");
    await expect.poll(() => page.locator(".prose-hero").evaluate((el) => new URL(el.currentSrc).pathname))
      .toBe("/assets/images/blog/splitting-osprey-repos.webp");
    await expect(page.locator("figure.diagram pre.mermaid svg")).toBeVisible();
    for (const url of ["https://ospreynative.dev/", "https://packages.ospreylang.dev/", "https://perceptionsynth.studio/"]) {
      await expect(page.locator(`article.prose a[href="${url}"]`).first()).toBeVisible();
    }
  });
});

// Diagrams. Prose uses ```mermaid (rendered in the browser from the vendored
// runtime) and ```typediagram (rendered to inline SVG at build time) — never
// ASCII art. A silently-unrendered diagram still LOOKS like a code block, so
// these assert the SVG actually exists.
test.describe("diagrams", () => {
  test("mermaid blocks render to SVG in dark theme", async ({ page }) => {
    await page.goto("/spec/0036-structuredconcurrency/", { waitUntil: "domcontentloaded" });
    const blocks = page.locator("figure.diagram pre.mermaid");
    await expect(blocks.first().locator("svg")).toBeVisible();
    // Mermaid renders the blocks one at a time, so wait until every block has its SVG.
    await expect(page.locator("pre.mermaid svg")).toHaveCount(await blocks.count());
    // Mermaid's own dark palette, not the light default on a dark page.
    const fill = await page
      .locator("pre.mermaid svg .node rect, pre.mermaid svg rect.actor")
      .first()
      .evaluate((el) => getComputedStyle(el).fill);
    const [r, g, b] = fill.match(/[\d.]+/g).map(Number);
    expect(0.299 * r + 0.587 * g + 0.114 * b, `node fill was ${fill}`).toBeLessThan(128);
  });

  // `domcontentloaded`, deliberately: the SVG is in the served HTML, so it must
  // be there before any script runs.
  test("typediagram blocks are inline SVG with no client JS", async ({ page }) => {
    await page.goto("/spec/0003-syntax/", { waitUntil: "domcontentloaded" });
    await expect(page.locator("figure.diagram-type > svg").first()).toBeVisible();
  });

  test("no diagram ships as an unrendered code block", async ({ page }) => {
    for (const path of ["/spec/0036-structuredconcurrency/", "/docs/my-first-app/"]) {
      await page.goto(path, { waitUntil: "domcontentloaded" });
      await expect(page.locator("figure.diagram, figure.diagram-type").first()).toBeVisible();
      await expect(page.locator("pre.mermaid:not(:has(svg))")).toHaveCount(0);
      await expect(page.locator("pre.language-mermaid, pre.language-typediagram")).toHaveCount(0);
    }
  });
});

for (const page of ["/docs/guarantees/", "/benchmarks/", "/docs/releases/"]) {
  test(`the documentation sidebar opens on a whole entry at ${page}`, async ({ page: tab }) => {
    await tab.setViewportSize({ width: 1440, height: 900 });
    await tab.goto(page);
    const view = await tab.locator(".docs-nav-desktop").evaluate((panel) => {
      const top = panel.getBoundingClientRect().top;
      const boxes = [...panel.querySelectorAll("a, .docs-nav-section-title")].map((e) => e.getBoundingClientRect());
      const active = panel.querySelector(".active").getBoundingClientRect();
      return {
        sliced: boxes.filter((b) => b.top < top - 1 && b.bottom > top + 1).length,
        activeShown: active.top >= top - 1 && active.bottom <= top + panel.clientHeight + 1,
      };
    });
    expect(view).toEqual({ sliced: 0, activeShown: true });
  });
}

test("the lead blog post shows its whole summary", async ({ page }) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto("/blog/");
  const summary = page.locator(".blog-posts .card:first-child .card-excerpt");
  await expect(summary).toBeVisible();
  expect(await summary.evaluate((el) => el.scrollHeight - el.clientHeight)).toBeLessThanOrEqual(1);
});

test("a phone reads the homepage hero without tiny text or tiny buttons", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 });
  await page.goto("/");
  const small = await page.locator(".home-hero").evaluate((hero) => [...hero.querySelectorAll("*")]
    .filter((el) => el.checkVisibility() && [...el.childNodes].some((n) => n.nodeType === 3 && n.data.trim()))
    .filter((el) => parseFloat(getComputedStyle(el).fontSize) < 12).map((el) => el.outerHTML.slice(0, 80)));
  expect(small).toEqual([]);
  for (const button of await page.locator(".flavor-controls button").all()) {
    expect((await button.boundingBox()).height).toBeGreaterThanOrEqual(44);
  }
  await page.locator("#mobile-menu-toggle").click();
  expect(await page.evaluate(() => getComputedStyle(document.body).overflowY)).toBe("hidden");
});

for (const width of [360, 390, 430]) {
  test(`a ${width}px phone compares benchmark figures side by side @safari`, async ({ page }) => {
    await page.setViewportSize({ width, height: 844 });
    await page.goto("/benchmarks/");
    const region = page.getByRole("region", { name: "Benchmark results, scrollable" });
    const overflow = (el) => el.scrollWidth - el.clientWidth;
    const right = async (cell) => { const box = await cell.boundingBox(); return box.x + box.width; };
    expect(await region.evaluate(overflow), "the whole Compare table fits").toBeLessThanOrEqual(0);
    await expect(page.locator(".bench-caption:visible")).toContainText(/CPU .+OS .+Osprey commit .+Measured \d{4}-\d{2}-\d{2}/);

    for (const tab of ["Time", "Memory"]) {
      await page.getByRole("tab", { name: tab }).click();
      await region.focus();
      await expect(region).toBeFocused();
      const head = region.locator("thead th"), row = region.locator("tbody tr").nth(12).locator("td");
      await expect(head.nth(1)).toContainText("Osprey (ARC)");
      expect(await right(head.nth(3)), "Osprey, Rust and checked Rust show before any scrolling").toBeLessThanOrEqual(width);
      expect(await row.first().evaluate((el) => parseFloat(getComputedStyle(el).fontSize)), "readable figures").toBeGreaterThanOrEqual(13);
      expect(await region.evaluate((el) => [...el.querySelectorAll("tbody td:first-child")]
        .filter((td) => td.scrollWidth > td.clientWidth).map((td) => td.textContent)), "no program name is cut, even before the web font loads").toEqual([]);

      await page.evaluate(() => document.fonts.ready);
      await region.evaluate((el) => { el.scrollTop = 200; el.scrollLeft = 170; });
      const pinned = async () => (await right(row.nth(1)));
      await expect.poll(async () => {
        const lefts = await row.evaluateAll((cells) => cells.slice(2).map((td) => td.getBoundingClientRect().left));
        const edge = await pinned();
        return Math.min(...lefts.map((left) => Math.abs(left - edge)));
      }, { message: "a column starts right beside Osprey's, never half hidden" }).toBeLessThanOrEqual(2);
      // One measurement of all four: the page can still move between two, when a font arrives or the focus scrolls it.
      const [name, osprey, top, frame] = await region.evaluate((el) => {
        const cells = el.querySelectorAll("tbody tr")[12].querySelectorAll("td");
        return [cells[0], cells[1], el.querySelector("thead th"), el].map((one) => one.getBoundingClientRect().toJSON());
      });
      expect(Math.abs(name.x - frame.x), "the program's name stays").toBeLessThanOrEqual(2);
      expect(Math.abs(osprey.x - (name.x + name.width)), "Osprey's figure stays beside it").toBeLessThanOrEqual(2);
      expect(Math.abs(top.y - frame.y), "the language names stay").toBeLessThanOrEqual(2);
    }

    const more = page.locator("details.prose-more");
    await expect(more).not.toHaveAttribute("open");
    await expect(more.locator("li").first()).toBeHidden();
    await more.locator("summary").click();
    await expect(more.getByText("Osprey checks integer overflow")).toBeVisible();
    expect(await page.locator("html").evaluate(overflow), "the page itself never scrolls sideways").toBeLessThanOrEqual(0);
  });
}
