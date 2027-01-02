// Moved and merged pages: every old URL in _data/redirects.json still answers,
// sends the reader on to its new home, and that home exists; no live page or nav
// link points at an old URL. Also pins the Dependent types guide's runnable examples.
// [WEBSITE-REDIRECTS] [REPO-SPLIT-NATIVE-APPS]
const fs = require("node:fs");
const path = require("node:path");
const { test, expect, SITE, builtPages, expectSource } = require("./helpers");

const REDIRECTS = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../src/_data/redirects.json"), "utf8"));
const internal = REDIRECTS.filter(({ to }) => to.startsWith("/"));

async function expectArrival(page, { from, to }) {
  await page.goto(from);
  const [pathname, anchor] = to.split("#");
  await expect.poll(() => new URL(page.url()).pathname, { message: from }).toBe(pathname);
  if (anchor === "example/sqlite") await expect(page.locator('#presets [aria-pressed="true"]'), from).toHaveText("SQLite database");
  else if (anchor) await expect(page.locator(`[id="${anchor}"]`), `${from} → #${anchor}`).toHaveCount(1);
  await expect(page.locator("h1")).not.toHaveText(/has moved/);
}
test("every moved page redirects to a page that exists", async ({ page }) => {
  expect(REDIRECTS.length).toBeGreaterThanOrEqual(60);
  expect(new Set(REDIRECTS.map(({ from }) => from)).size).toBe(REDIRECTS.length);
  for (const { from, to, title } of REDIRECTS) {
    expect(from, from).toMatch(/^\/[A-Za-z0-9_/-]*\/$/);
    expect(to, from).toMatch(/^(\/|https:\/\/)/);
    expect(REDIRECTS.some((r) => r.from === to.split("#")[0]), `${from} chains to another redirect`).toBe(false);
    const html = fs.readFileSync(path.join(SITE, from, "index.html"), "utf8");
    expect(html, from).toContain(`<meta http-equiv="refresh" content="0; url=${to}">`);
    expect(html, from).toContain(`<link rel="canonical" href="${to.startsWith("/") ? "https://www.ospreylang.dev" + to : to}">`);
    expect(html, from).toContain('<meta name="robots" content="noindex">');
    expect(html, from).toContain(`<h1>${title} has moved</h1>`);
    expect(html, from).toContain(`<a href="${to}">`);
  }
  for (const redirect of internal) await expectArrival(page, redirect);
});

test("no built page or navigation links to a moved URL", () => {
  const moved = new Set(REDIRECTS.map(({ from }) => from));
  const nav = JSON.stringify(JSON.parse(fs.readFileSync(path.resolve(__dirname, "../src/_data/navigation.json"), "utf8")));
  for (const from of moved) expect(nav, from).not.toContain(`"${from}"`);
  const pages = builtPages();
  expect(pages.length).toBeGreaterThan(100);
  for (const file of pages) {
    const html = fs.readFileSync(path.join(SITE, file), "utf8");
    if (html.includes('http-equiv="refresh"')) continue;
    const stale = [];
    for (const [, href] of html.matchAll(/href="([^"#?]+)/g)) {
      if (moved.has(href)) stale.push(href);
    }
    expect(stale, `${file} links to moved URLs`).toEqual([]);
  }
});

function readPages(batch) {
  const parser = new DOMParser();
  return batch.map(([url, html]) => {
    const doc = parser.parseFromString(html, "text/html");
    const { origin } = new URL(url);
    const links = [...doc.querySelectorAll("a[href]")].map(a => new URL(a.getAttribute("href"), url))
      .filter(link => link.origin === origin && link.pathname.endsWith("/"))
      .map(link => link.pathname + link.hash);
    return {
      url, title: doc.title, links: [...new Set(links)], ids: [...doc.querySelectorAll("[id]")].map(el => el.id),
      headings: doc.querySelectorAll("h1").length, canonical: doc.querySelector('link[rel="canonical"]')?.href,
      description: doc.querySelector('meta[name="description"]')?.content,
      image: doc.querySelector('meta[property="og:image"]')?.content,
    };
  });
}

async function publishedPages(page) {
  const xml = fs.readFileSync(path.join(SITE, "sitemap.xml"), "utf8");
  const sources = [...xml.matchAll(/<loc>([^<]+)<\/loc>/g)].map(([, url]) =>
    [url, fs.readFileSync(path.join(SITE, new URL(url).pathname, "index.html"), "utf8")]);
  const pages = new Map();
  const batchSize = 20;
  for (let i = 0; i < sources.length; i += batchSize) {
    const batch = await page.evaluate(readPages, sources.slice(i, i + batchSize));
    for (const entry of batch) pages.set(new URL(entry.url).pathname, entry);
  }
  return pages;
}

async function checkDestination(page, pages, link) {
  const [to, id] = link.split("#");
  if (!pages.has(to)) return false;
  if (!id || pages.get(to).ids.includes(decodeURIComponent(id))) return true;
  // Playground share links encode a program in the fragment. Open each in a fresh document.
  if (to !== "/playground/" || !id.includes("/")) return false;
  await page.goto("about:blank");
  await page.goto(link);
  await expectSource(page, decodeURIComponent(id.slice(id.indexOf("/") + 1)));
  return true;
}

test("every sitemap page has its own title, one main heading, preview metadata and working links", async ({ page }) => {
  const pages = await publishedPages(page);
  expect(pages.size).toBeGreaterThan(400);
  const titles = new Map();
  const errors = [];
  for (const [from, entry] of pages) {
    if (!entry.title || !entry.description || !entry.image || entry.canonical !== entry.url || entry.headings !== 1) errors.push(from);
    if (titles.has(entry.title)) errors.push(`${from} shares a title with ${titles.get(entry.title)}`);
    titles.set(entry.title, from);
    for (const link of entry.links) {
      if (!await checkDestination(page, pages, link)) errors.push(`${from} → ${link}`);
    }
  }
  expect(errors).toEqual([]);
});

test("follow typed effects from the docs to the current release and choose a memory model for installation", async ({ page }) => {
  await page.goto("/docs/");
  const article = page.locator("article");
  await article.getByRole("link", { name: "Typed algebraic effects", exact: true }).click();
  await expect(article).toContainText("dependency injection");
  await article.getByRole("link", { name: "Feature status" }).click();
  await expect(page.locator("#typed-algebraic-effects")).toBeInViewport();
  await article.locator('a[href="/docs/releases/"]').first().click();
  const latest = article.locator("h2 a[href*='/releases/tag/']").first();
  await expect(latest).toHaveText(/^v\d+\.\d+\.\d+/);
  await expect(article.locator("h2 + p").first()).toContainText("Latest");
  await article.locator('a[href="/docs/installation/"]').first().click();
  await expect(article.locator("#windows + p")).toContainText("--memory=arc");
  await article.locator('a[href="/docs/memory/"]').first().click();
  await expect(article.locator("table").first().locator("tbody tr td:nth-child(2)")).toHaveText(["--memory=gc", "--memory=arc", "--memory=ownership"]);
});

test("the Dependent types guide shows both disciplines, their output and their rejections", async ({ page }) => {
  await page.goto("/docs/proofs/");
  const nav = page.locator('.docs-nav-desktop a[href^="/docs/proofs/"]');
  await expect(nav).toHaveText(["Formal verification", "Dependent types", "Kernel, Workbench and Mathlib"]);
  // Guarantees sit beside Testing, where a reader checking their code looks for them.
  const shelf = page.locator('.docs-nav-desktop a[href="/docs/testing/"]').locator("xpath=ancestor::ul[1]").locator("a");
  await expect(shelf.first()).toHaveText("Testing");
  await expect(shelf.nth(1)).toHaveText("Guarantees");
  await expect(shelf.nth(1)).toHaveAttribute("href", "/docs/guarantees/");
  await page.locator('.docs-nav-desktop a[href="/docs/proofs/dependent-types/"]').click();
  await expect(page).toHaveURL(/\/docs\/proofs\/dependent-types\/$/);
  const main = page.locator("main");
  await expect(page.locator("h1")).toContainText("Dependent types");
  for (const text of [
    "// osprey: types=bounded", "// @bound p in 0..100", "export scale (p, total) = intDiv (total * p, 100)",
    "bounded/out-of-range: argument `p` to `scale` is in [150, 150], outside [0, 100]", "bounded/unknown",
    "// osprey: types=dependent", "theorem admin_reads", "canRead : (string) -> bool",
    "grantVia<t0, t1, t2> : ((t0) -> t1, (t1) -> t2, t0) -> t2", "admin true, guest false, via editor ada as editor reads",
    "dependent/kernel: type mismatch: `a` has type `Admin` but `Editor` was expected", "\"@osprey/bounded\"",
  ]) await expect(main, text).toContainText(text);
  await expect(main.locator("pre")).toHaveCount(7);
  await expect(main.locator('a[href="/spec/0049-dependenttypesandproofs/"]')).toHaveCount(1);
  await expect(main.locator('a[href="https://github.com/Nimblesite/osprey/tree/main/src/osprey/examples/disciplines"]')).toHaveCount(1);
});

test("the guide's examples are the CI-tested discipline programs, byte for byte", () => {
  const guide = fs.readFileSync(path.resolve(__dirname, "../src/docs/proofs/dependent-types.md"), "utf8");
  const root = path.resolve(__dirname, "../../../osprey/examples/disciplines");
  const read = (file) => fs.readFileSync(path.join(root, file), "utf8");
  for (const file of ["bounded_roundtrip/expectedoutput", "dependent_roundtrip/expectedoutput"]) {
    for (const line of read(file).trim().split("\n")) expect(guide, file).toContain(line.split(" = ").at(-1));
  }
  for (const file of ["bounded_roundtrip/rejected.expectedoutput", "dependent_roundtrip/rejected.expectedoutput"]) {
    expect(guide, file).toContain(read(file).trim().split("/src/").at(-1));
  }
  for (const file of ["bounded_roundtrip/src/percent.ospml", "dependent_roundtrip/src/access.ospml"]) {
    const code = read(file).split("\n").filter((line) => /^\s*(export|theorem|\/\/ @bound|\/\/ osprey:)/.test(line));
    expect(code.length, file).toBeGreaterThanOrEqual(4);
    for (const line of code) expect(guide, file).toContain(line);
  }
});

// [VERIFY-EFFECTS] The Guarantees guide quotes the effects round trip `make _test_disciplines` runs: its output,
// its promises, the module it refuses and the diagnostics of three of its mutants.
test("the Guarantees guide quotes the CI-tested effects round trip, byte for byte", () => {
  const guide = fs.readFileSync(path.resolve(__dirname, "../src/docs/guarantees.md"), "utf8");
  const root = path.resolve(__dirname, "../../../osprey/examples/disciplines/bounded_effects_roundtrip");
  const read = (file) => fs.readFileSync(path.join(root, file), "utf8").trim();
  for (const file of ["rejected", "mutants/ensures-handle", "mutants/requires-violated", "mutants/requires-unknown"]) {
    expect(guide, file).toContain(read(`${file}.expectedoutput`).split("/src/").at(-1));
  }
  expect(guide).toContain(`prints \`${read("expectedoutput").split("\n")[0]}\``);
  expect(guide, "the refused handler module").toContain(read("src/bad.ospml.rejected"));
  const promises = read("src/vault.ospml").split("\n")
    .filter((line) => /^\s*(\/\/ @(requires|ensures)|export (effect|scale|share|quarter))/.test(line));
  expect(promises.length).toBeGreaterThanOrEqual(8);
  for (const line of promises) expect(guide, line).toContain(line);

  // [#606] Every refused and multi-module snippet on /docs/guarantees/ runs in `make _test_disciplines`.
  const bounded = path.resolve(__dirname, "../../../osprey/examples/disciplines/bounded_roundtrip");
  const readBounded = (file) => fs.readFileSync(path.join(bounded, file), "utf8").trim();
  expect(guide, "multi-module caller").toContain(readBounded("src/main.ospml"));
  for (const mutant of ["guard-range", "builtins-range", "dynamic-unknown", "rebind-contract", "index-contract"]) {
    expect(guide, `${mutant} source`).toContain(readBounded(`mutants/${mutant}.ospml.rejected`));
    const expected = readBounded(`mutants/${mutant}.expectedoutput`).replace(/^target\/disciplines\/bounded_roundtrip\/src\//gm, "");
    expect(guide, `${mutant} diagnostic`).toContain(expected);
  }
});

test("plain text code blocks show their angle brackets on every page", () => {
  const pages = fs.readdirSync(SITE, { recursive: true }).filter((file) => file.endsWith(".html"));
  let blocks = 0;
  for (const file of pages) {
    const html = fs.readFileSync(path.join(SITE, file), "utf8");
    for (const [, code] of html.matchAll(/<pre class="language-text"><code class="language-text">([\s\S]*?)<\/code><\/pre>/g)) {
      blocks += 1;
      expect(code, file).not.toMatch(/<[A-Za-z/]/);
    }
  }
  expect(blocks).toBeGreaterThan(20);
  const escaped = (file) => fs.readFileSync(path.join(SITE, file), "utf8");
  expect(escaped("docs/proofs/dependent-types/index.html")).toContain("grantVia&lt;t0, t1, t2&gt; : ((t0) -&gt; t1, (t1) -&gt; t2, t0) -&gt; t2");
  expect(escaped("blog/2026-07-25-exceptions-and-panics-were-a-mistake/index.html")).toContain("A -&gt; Result&lt;B, E&gt;");
  expect(escaped("spec/0043-pythonflavorports/index.html")).toContain("src/osprey/packages/&lt;name&gt;/");
});
