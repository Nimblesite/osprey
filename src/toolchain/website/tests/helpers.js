// Shared fixtures/data for the Osprey website e2e tests.
const fs = require("node:fs");
const { mkdir, writeFile } = require("node:fs/promises");
const { execFileSync } = require("node:child_process");
const path = require("node:path");
const { test: baseTest, expect } = require("@playwright/test");

// The built site. api-docs.spec.js generates its fixture inside it, under
// DOCS_FIXTURE_PREFIX, so the docs can be served under a URL prefix.
const SITE = path.resolve(__dirname, "..", process.env.SITE_DIR || "_site");
const DOCS_FIXTURE_PREFIX = "docs-contract-";

// Every HTML page the site build produced. A docs fixture is test output that
// another worker creates and deletes at any moment, so the walk never enters it.
const builtPages = () =>
  fs.readdirSync(SITE, { withFileTypes: true })
    .filter((entry) => !entry.name.startsWith(DOCS_FIXTURE_PREFIX))
    .flatMap((entry) => entry.isDirectory()
      ? fs.readdirSync(path.join(SITE, entry.name), { recursive: true }).map((file) => path.join(entry.name, file))
      : [entry.name])
    .filter((file) => file.endsWith(".html"));

// Every distinct page template the site renders.
const PAGES = [
  { name: "home", path: "/", kind: "home" },
  { name: "spec-index", path: "/spec/", kind: "prose" },
  { name: "spec-prose", path: "/spec/0001-introduction/", kind: "prose" },
  { name: "docs-index", path: "/docs/", kind: "prose" },
  { name: "docs-error-handling", path: "/docs/error-handling/", kind: "prose" },
  { name: "docs-effects", path: "/docs/effects/", kind: "prose" },
  { name: "docs-resumptions", path: "/docs/resumptions/", kind: "prose" },
  { name: "docs-flavors", path: "/docs/flavors/", kind: "prose" },
  { name: "docs-dart", path: "/docs/dart/", kind: "prose" },
  { name: "docs-for-ai", path: "/docs/for-ai/", kind: "prose" },
  { name: "docs-testing", path: "/docs/testing/", kind: "prose" },
  { name: "docs-examples", path: "/docs/examples/", kind: "prose" },
  { name: "docs-apps", path: "/docs/apps/", kind: "prose" },
  { name: "docs-python", path: "/docs/python/", kind: "prose" },
  { name: "docs-clojure", path: "/docs/clojure/", kind: "prose" },
  { name: "docs-express-typescript", path: "/docs/tutorials/express-typescript/", kind: "prose" },
  { name: "docs-profiling", path: "/docs/profiling/", kind: "prose" },
  { name: "docs-my-first-app", path: "/docs/my-first-app/", kind: "prose" },
  { name: "docs-tutorials", path: "/docs/tutorials/", kind: "prose" },
  { name: "docs-tutorial-video", path: "/docs/tutorials/chromecast-from-mac/", kind: "prose" },
  { name: "docs-function", path: "/docs/functions/map/", kind: "prose" },
  { name: "docs-type", path: "/docs/types/string/", kind: "prose" },
  { name: "blog-index", path: "/blog/", kind: "listing" },
  { name: "blog-post", path: "/blog/2026-05-17-persistent-collections/", kind: "prose" },
  { name: "blog-gpt2", path: "/blog/2026-10-12-gpt2-on-the-gpu-surface/", kind: "prose" },
  {
    name: "blog-semver-post",
    path: "/blog/2026-07-25-semver-is-all-lies-please-stop/",
    kind: "prose",
  },
  { name: "status", path: "/status/", kind: "prose" },
  { name: "benchmarks", path: "/benchmarks/", kind: "prose" },
  { name: "docs-releases", path: "/docs/releases/", kind: "prose" },
  // Full-screen studio: the 3-tab demo fills the viewport, so the footer is
  // intentionally hidden and the page never scrolls (kind stays "wasm" so the
  // interaction + overflow tests still target it).
  { name: "wasm", path: "/wasm/", kind: "wasm", fullscreen: true },
  { name: "playground", path: "/playground/", kind: "wasm", fullscreen: true },
];

const VIEWPORTS = [
  { name: "desktop", width: 1440, height: 900 },
  { name: "tablet", width: 768, height: 1024 },
  { name: "mobile", width: 390, height: 844 },
];

const KNOWN_ERRORS = [];

const IGNORED_REQUEST_HOSTS = /cdnjs|jsdelivr|unpkg|googleapis|gstatic|googletagmanager|google-analytics/;
const BLOCKED_EXTERNAL_HOSTS = /^https?:\/\/[^/]*(?:googletagmanager\.com|google-analytics\.com|fonts\.googleapis\.com|fonts\.gstatic\.com)(?:\/|$)/i;
const ignoredRequest = (value) => {
  try {
    return IGNORED_REQUEST_HOSTS.test(new URL(value).hostname);
  } catch {
    return false;
  }
};

// Keep every Playwright test deterministic and offline from Google Analytics
// and Google Fonts: a stalled third-party request otherwise holds `load` past
// the 30s test budget. Local assets stay live.
const test = baseTest.extend({
  page: async ({ page }, use) => {
    await page.route(BLOCKED_EXTERNAL_HOSTS, (route) => route.abort());
    await use(page);
  },
});

// Attaches console-error / pageerror / failed-request collectors to a page.
function collectProblems(page, pageName) {
  const consoleErrors = [];
  const pageErrors = [];
  const failedRequests = [];
  const pendingRequests = new Set();
  page.on("request", (request) => {
    if (!ignoredRequest(request.url())) pendingRequests.add(request);
  });
  const settled = (request) => pendingRequests.delete(request);
  page.on("requestfinished", settled);
  page.on("requestfailed", settled);
  page.on("console", (m) => {
    // A third-party script's own failure is logged as a console error with its URL.
    const ours = !ignoredRequest(m.location().url ?? "");
    if (m.type() === "error" && ours && !isKnown(pageName, m.text())) consoleErrors.push(m.text());
  });
  page.on("pageerror", (e) => {
    if (!isKnown(pageName, String(e))) pageErrors.push(String(e));
  });
  page.on("requestfailed", (r) => {
    // A video with preload="metadata" reads its header and the browser cancels
    // the rest of the download: that abort is the browser working, not a defect.
    const mediaAbort = r.resourceType() === "media" && r.failure()?.errorText === "net::ERR_ABORTED";
    if (!mediaAbort && !ignoredRequest(r.url())) failedRequests.push(`${r.url()} (${r.failure()?.errorText})`);
  });
  page.on("response", (r) => {
    if (r.status() >= 400 && !ignoredRequest(r.url())) failedRequests.push(`${r.status()} ${r.url()}`);
  });
  return { consoleErrors, pageErrors, failedRequests, pendingRequests };
}

// Mermaid renders diagrams in two async stages (`mermaid.esm.min.mjs`, then
// per-diagram chunks on `mermaid.render()`). Wait for every `pre.mermaid` to
// replace its source with an `<svg>` before declaring site requests settled,
// or a fast navigation aborts the second-stage chunks (`net::ERR_ABORTED`).
async function waitForSiteRequests(page, problems, label) {
  await expect.poll(
    () => page.evaluate(() => [...document.querySelectorAll("pre.mermaid")].filter((el) => !el.querySelector("svg")).length),
    { message: `${label} mermaid diagrams` },
  ).toBe(0);
  await expect.poll(() => problems.pendingRequests.size, { message: `${label} site requests` }).toBe(0);
}

// Plain text paints one colour, so highlighted code is any code surface whose
// text carriers paint more than one.
const paintedColours = (carriers) =>
  carriers.evaluateAll((nodes) => new Set(nodes.map((node) => getComputedStyle(node).color)).size);

function isKnown(pageName, text) {
  return KNOWN_ERRORS.some((k) => k.page === pageName && k.pattern.test(text));
}

function deadlineScale() {
  const raw = process.env.OSPREY_TEST_DEADLINE_SCALE;
  if (raw !== undefined) {
    const parsed = Number(raw);
    if (Number.isFinite(parsed) && parsed >= 1) return parsed;
  }
  return process.env.CI ? 2 : 1;
}

function scaledTimeout(ms) {
  return Math.round(ms * deadlineScale());
}

function runOsprey(args, { cwd, timeoutMs = 20_000 } = {}) {
  const timeout = scaledTimeout(timeoutMs);
  try {
    return execFileSync(path.resolve(__dirname, "../../../../target/release/osprey"), args, {
      cwd,
      encoding: "utf8",
      timeout,
    });
  } catch (error) {
    if (error && error.code === "ETIMEDOUT") {
      throw new Error(`osprey timed out after ${timeout}ms: osprey ${args.join(" ")}`);
    }
    throw error;
  }
}

async function expectVideoPlays(player, { minAdvance = 0.2, label = "video playback" } = {}) {
  const timeout = scaledTimeout(10_000);
  const start = await player.evaluate((video) => video.currentTime);
  await player.evaluate((video) => video.play());
  await expect.poll(() => player.evaluate((video) => video.readyState), { timeout, message: `${label} readyState` }).toBeGreaterThanOrEqual(2);
  await expect.poll(() => player.evaluate((video, s) => video.currentTime - s, start), { timeout, message: `${label} time progress` }).toBeGreaterThan(minAdvance);
}

async function executeExample(source, file) {
  await mkdir(path.dirname(file), { recursive: true });
  await writeFile(file, source);
  return runOsprey([file, "--run", "--quiet"], { cwd: path.dirname(file), timeoutMs: 20_000 });
}

// stdout of a program that runs, or the compiler's diagnostic for one it rejects.
async function exampleResult(source, file) {
  try {
    return await executeExample(source, file);
  } catch (error) {
    return error.stderr.replace(`${file}:`, "");
  }
}

// Follow the hero's "Install Osprey" action to the installation guide.
async function openInstallation(page) {
  const action = page.locator(".hero-actions").getByRole("link", { name: "Install Osprey", exact: true });
  await action.click();
  await expect(page).toHaveURL(/\/docs\/installation\/$/);
  await expect(page.getByRole("heading", { level: 1 }).first()).toBeInViewport();
}

// A moved page serves only a redirect to `to` ([WEBSITE-REDIRECTS]); returns its HTML.
async function expectRedirect(request, from, to) {
  const response = await request.get(from);
  expect(response.status(), from).toBe(200);
  const html = await response.text();
  expect(html, from).toContain(`<meta http-equiv="refresh" content="0; url=${to}">`);
  expect(html, from).not.toContain("docs-nav");
  return html;
}

// Navigate to a docs page at desktop viewport and locate a desktop sidebar section.
async function openDesktopSection(page, url, sectionName) {
  await page.setViewportSize({ width: 1440, height: 900 });
  await page.goto(url);
  return page.locator(".docs-nav-desktop .docs-nav-section", { hasText: sectionName });
}

// The playground's Monaco editor: its source, and a change made as the reader's own edit.
const editorValue = (page) => page.evaluate(() => window.monaco?.editor.getEditors()[0]?.getValue());
const expectSource = (page, expected) => {
  const source = expect.poll(() => editorValue(page), { timeout: scaledTimeout(10_000) });
  return expected instanceof RegExp ? source.toMatch(expected) : source.toBe(expected);
};
async function typeSource(page, source) {
  const code = page.getByRole("tab", { name: "Code", exact: true });
  if (await code.isVisible()) await code.click();
  await page.locator("#editor .monaco-editor").first().waitFor();
  await page.evaluate((text) => window.monaco.editor.getEditors()[0].setValue(text), source);
}

const expectLinks = async (page, hrefs) => {
  for (const href of hrefs) await expect(page.locator(`.prose a[href="${href}"]`).first(), href).toBeAttached();
};
const expectHeadings = async (page, level, names) => {
  const shown = (await page.locator(`.prose ${level}`).allTextContents()).map((heading) => heading.replace(/\s*#$/, "").trim());
  for (const name of names) expect(shown, name).toContain(name);
  return shown;
};
/** Each film plays once on the page, embedded, from a file the site serves. */
async function expectEmbeddedFilms(page, films) {
  for (const film of films) {
    const player = page.locator(`.prose figure.video-embedded[data-video="${film}"] video`);
    await expect(player, film).toHaveCount(1);
    const src = await player.locator("source").first().getAttribute("src");
    expect((await page.request.get(src)).status(), src).toBe(200);
  }
}
async function expectNoSidewaysScroll(page) {
  for (const width of [390, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), `no sideways scroll at ${width}px`).toBe(true);
  }
}

/** The split products' old pages redirect to their own websites, and no link here still uses them. */
async function expectMovedProducts(page) {
  await expect(page.locator('script[type="application/ld+json"]:has-text("VideoObject")')).toHaveCount(0);
  for (const [old, home] of [["/docs/osprey-native/", "https://ospreynative.dev/"], ["/docs/perception/", "https://perceptionsynth.studio/"],
    ["/docs/osprey-native/agent/", "https://ospreynative.dev/docs/"], ["/docs/web-apps/", "https://ospreynative.dev/docs/host-web/"],
    ["/docs/mobile-apps/", "https://ospreynative.dev/docs/hosts/"], ["/docs/mac-and-iphone-apps/", "https://ospreynative.dev/docs/host-swiftui/"],
    ["/docs/tutorials/swift-interop/", "https://ospreynative.dev/docs/host-swiftui/"], ["/docs/audio-synthesis/", "https://perceptionsynth.studio/"]]) {
    await expect(page.locator(`a[href="${old}"]`)).toHaveCount(0);
    await expectRedirect(page.request, old, home);
  }
}

module.exports = { expectMovedProducts, expectLinks, expectHeadings, expectEmbeddedFilms, expectNoSidewaysScroll, editorValue, expectSource, typeSource, test, expect, BLOCKED_EXTERNAL_HOSTS, SITE, expectRedirect, DOCS_FIXTURE_PREFIX, builtPages, PAGES, VIEWPORTS, collectProblems, waitForSiteRequests, paintedColours, deadlineScale, scaledTimeout, runOsprey, expectVideoPlays, executeExample, exampleResult, openInstallation, openDesktopSection };
