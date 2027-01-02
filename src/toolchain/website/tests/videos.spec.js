// Video tutorials follow Google's video indexing guidance
// (https://developers.google.com/search/docs/appearance/video): the watch page
// embeds the video in a <video> element, carries VideoObject markup with a Clip
// per key moment, uses one thumbnail URL everywhere, is listed in the video
// sitemap, and honours the ?t= deep links its key moments point at.
const fs = require("node:fs");
const path = require("node:path");
const { test, expect, expectRedirect, SITE, builtPages, expectVideoPlays } = require("./helpers");
const ORIGIN = "https://www.ospreylang.dev";
const WATCH = "/docs/tutorials/chromecast-from-mac/";
/** Every watch page, each with its own video. */
const proofVideos = require("../src/_data/proofVideos.js");
const proofWatch = (id) => `/docs/proofs/videos/${id}/`;
const WATCH_PAGES = [WATCH, "/docs/my-first-app/", "/docs/error-handling/", "/docs/profiling/", "/docs/testing/", "/docs/tutorials/static-typing-python/", "/docs/tutorials/express-typescript/", ...proofVideos.map(({ id }) => proofWatch(id))];
const read = (file) => fs.readFileSync(path.join(SITE, file), "utf8");
const jsonLd = (html) =>
  [...html.matchAll(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/g)].map(([, json]) => JSON.parse(json));
const meta = (html, key) => html.match(new RegExp(`<meta (?:property|name)="${key}" content="([^"]*)">`))?.[1];

test("the native chapter track loads its WebVTT file", async () => {
  const { videoPlayer, cues } = await import("../lib/videos.mjs");
  const player = videoPlayer("chromecast-from-mac");
  const source = player.match(/<track kind="chapters"[^>]*src="([^"]+)"/)[1];
  expect(source).toBe("/assets/videos/osprey-chromecast-from-mac.chapters.vtt");
  expect(cues(source).length).toBeGreaterThan(3);
});

for (const watch of WATCH_PAGES) test(`${watch} describes its video with VideoObject and key moments`, async ({ page }) => {
  const html = read(`${watch.slice(1)}index.html`);
  const video = jsonLd(html).find((data) => data["@type"] === "VideoObject");
  expect(video, "VideoObject").toBeTruthy();
  for (const key of ["name", "description", "thumbnailUrl", "uploadDate", "duration", "contentUrl"]) expect(video[key], key).toBeTruthy();
  expect(video.uploadDate).toMatch(/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d[+-]\d\d:\d\d$/);
  expect(video.duration).toMatch(/^PT(\d+H)?(\d+M)?(\d+(?:\.\d+)?S)?$/);
  const title = await page.evaluate(source => new DOMParser().parseFromString(source, "text/html").title, html);
  expect(video.name).toBe(title);
  expect(fs.existsSync(path.join(SITE, new URL(video.contentUrl).pathname))).toBe(true);

  const starts = video.hasPart.map((clip) => clip.startOffset);
  expect(video.hasPart.length).toBeGreaterThan(3);
  expect(new Set(starts).size, "no two clips share a start").toBe(starts.length);
  expect(starts).toEqual([...starts].sort((a, b) => a - b));
  for (const clip of video.hasPart) {
    expect(clip.name).toBeTruthy();
    expect(clip.endOffset).toBeGreaterThan(clip.startOffset);
    expect(clip.url).toBe(`${ORIGIN}${watch}?t=${clip.startOffset}`);
  }
});

test("one thumbnail URL serves the poster, Open Graph, the markup and the sitemap", () => {
  const html = read(`${WATCH.slice(1)}index.html`);
  const video = jsonLd(html).find((data) => data["@type"] === "VideoObject");
  const poster = html.match(/<video [^>]*poster="([^"]+)"/)[1];
  const thumbnail = `${ORIGIN}${poster}`;
  expect(video.thumbnailUrl).toEqual([thumbnail]);
  expect(video.thumbnail).toMatchObject({ "@type": "ImageObject", url: thumbnail, contentUrl: thumbnail });
  expect(video.thumbnail.width).toBeGreaterThan(0);
  expect(video.thumbnail.height).toBeGreaterThan(0);
  expect(meta(html, "og:image")).toBe(thumbnail);
  expect(meta(html, "twitter:image")).toBe(thumbnail);
  expect(meta(html, "og:video")).toBe(video.contentUrl);
  expect(meta(html, "robots")).toContain("max-video-preview:-1");
  expect(fs.existsSync(path.join(SITE, poster))).toBe(true);

  const sitemap = read("video-sitemap.xml");
  expect(sitemap).toContain(`<loc>${ORIGIN}${WATCH}</loc>`);
  expect(sitemap).toContain(`<video:thumbnail_loc>${thumbnail}</video:thumbnail_loc>`);
  expect(sitemap).toContain(`<video:content_loc>${video.contentUrl}</video:content_loc>`);
  expect(sitemap).toContain(`<video:title>${video.name}</video:title>`);
  expect(read("robots.txt")).toContain(`Sitemap: ${ORIGIN}/video-sitemap.xml`);
  expect(read("robots.txt")).not.toContain("Disallow: /assets/");
});

test("the watch page's breadcrumb follows the docs sections", () => {
  const graph = jsonLd(read(`${WATCH.slice(1)}index.html`))[0]["@graph"];
  const trail = graph.find((item) => item["@type"] === "BreadcrumbList").itemListElement;
  expect(trail.map((item) => [item.position, item.item])).toEqual([
    [1, `${ORIGIN}/`],
    [2, `${ORIGIN}/docs/`],
    [3, `${ORIGIN}/docs/tutorials/`],
    [4, `${ORIGIN}${WATCH}`],
  ]);
});

test("only the watch page carries the video's markup", () => {
  const pages = builtPages();
  const watchPages = pages.filter((file) => read(file).includes('"@type": "VideoObject"'));
  expect(watchPages.sort()).toEqual(WATCH_PAGES.map((watch) => `${watch.slice(1)}index.html`).sort());
});

test("a ?t= link starts the video there and a chapter seeks in place", async ({ page }) => {
  await page.goto(`${WATCH}?t=50`);
  const video = page.locator("figure.video video");
  await expect.poll(() => video.evaluate((element) => element.currentTime)).toBeGreaterThanOrEqual(49.5);
  expect(await video.evaluate((element) => element.currentTime)).toBeLessThan(55);
  await page.locator('.video-chapters a[data-seek="88"]').click();
  await expect.poll(() => video.evaluate((element) => element.currentTime)).toBeGreaterThanOrEqual(88);
  expect(new URL(page.url()).search).toBe("?t=88");
  await expect(page.locator(".video-transcript li").first()).toContainText("@osprey/chromecast");
});

test("the tutorials section lists each watch page", async ({ page }) => {
  await page.goto("/docs/tutorials/");
  await expect(page.locator(`a.video-card[href="${WATCH}"]`)).toBeVisible();
  await expect(page.locator(`.docs-nav-desktop a[href="/docs/tutorials/"]`)).toBeVisible();
});

// Implements [DOC-TUTORIAL-VIDEO-KIND] and [DOC-TUTORIAL-VIDEO-LENGTH]: every film is a tutorial or an
// introduction, and a tutorial runs four to ten minutes and is listed on the tutorials index.
test("every film is a tutorial or an introduction, and every tutorial runs four to ten minutes", async ({ page }) => {
  const videos = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../src/_data/videos.json"), "utf8"));
  const films = Object.entries(videos).filter(([id]) => !id.startsWith("_"));
  for (const [id, v] of films) expect(["tutorial", "intro"], id).toContain(v.kind);
  const tutorials = films.filter(([, v]) => v.kind === "tutorial");
  // [REPO-SPLIT] The Swift interop and GPUI films moved to Osprey Native; five tutorials teach Osprey here.
  expect(tutorials.length).toBeGreaterThanOrEqual(5);
  await page.goto("/docs/tutorials/");
  for (const [id, v] of tutorials) {
    expect(v.durationSeconds, id).toBeGreaterThanOrEqual(240);
    expect(v.durationSeconds, id).toBeLessThanOrEqual(600);
    await expect(page.locator(`[data-video="${id}"], a.video-card[href*="${id}"]`).first(), id).toBeAttached();
  }
});

// No page there: an address that was live before only sends its readers on ([WEBSITE-REDIRECTS]).
async function expectNoTutorialPage(request, id) {
  const redirects = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../src/_data/redirects.json"), "utf8"));
  const moved = redirects.find(({ from }) => from === `/docs/tutorials/${id}/`);
  if (moved) expect(await expectRedirect(request, moved.from, moved.to), id).not.toMatch(/data-video|<video/);
  else expect(fs.existsSync(path.join(SITE, "docs/tutorials", id)), id).toBe(false);
}

// Implements [DOC-TUTORIAL-VIDEO-KIND]: an introduction film is not a tutorial.
test("the tutorials section lists no introduction film", async ({ page, request }) => {
  const videos = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../src/_data/videos.json"), "utf8"));
  const intros = Object.entries(videos).filter(([id, v]) => !id.startsWith("_") && v.kind === "intro").map(([id]) => id);
  expect(intros).toContain("agent-native");
  await page.goto("/docs/tutorials/");
  for (const id of intros) {
    await expect(page.locator(`a.video-card[href="/docs/tutorials/${id}/"]`)).toHaveCount(0);
    await expect(page.locator(`[data-video="${id}"]`)).toHaveCount(0);
    await expectNoTutorialPage(request, id);
  }
  // Osprey Native's film plays on the examples page, embedded, with no watch page here ([REPO-SPLIT]).
  expect(read("docs/examples/index.html")).toContain('data-video="agent-native"');
  expect(read("docs/osprey-native/agent/index.html")).toContain('<meta http-equiv="refresh" content="0; url=https://ospreynative.dev/docs/">');
  expect(read("docs/osprey-native/agent/index.html")).not.toContain("data-video");
  // [DOC-TUTORIAL-VIDEO-FINISHED]: an unfinished feature's film stays on its own feature page.
  for (const page of ["docs/index.html", "docs/installation/index.html"]) {
    for (const id of intros) expect(read(page), `${page} plays ${id}`).not.toContain(`data-video="${id}"`);
  }
});

// [REPO-SPLIT] Every catalogued film and every film file this site ships plays on at least one page:
// the split products' films are labelled on their own pages, never orphaned.
test("no film is orphaned", () => {
  const videos = JSON.parse(fs.readFileSync(path.resolve(__dirname, "../src/_data/videos.json"), "utf8"));
  const ids = Object.keys(videos).filter((id) => !id.startsWith("_"));
  const html = builtPages().map(read).join("\n");
  for (const id of ids) expect(html, `${id} plays nowhere`).toContain(`data-video="${id}"`);
  const files = fs.readdirSync(path.resolve(__dirname, "../src/assets/videos")).filter((file) => file.endsWith(".mp4"));
  for (const file of files) expect(html, `${file} plays nowhere`).toContain(`/assets/videos/${file}`);
  for (const [film, page] of [["agent-native", "docs/examples/index.html"], ["prism-daw", "blog/2026-11-24-synth-prism-proven-dsp/index.html"], ["light-orchestra", "docs/examples/index.html"], ["package-manager", "docs/package-manager/index.html"], ["prism-daw-editing", "docs/proofs/formal-verification/index.html"]]) {
    expect(read(page), `${film} on ${page}`).toContain(`data-video="${film}"`);
  }
});

test("WebVTT cues and durations parse the way the markup needs them", async () => {
  const { clock, isoDuration } = await import("../lib/videos.mjs");
  expect(clock(0)).toBe("0:00");
  expect(clock(194.537)).toBe("3:14");
  expect(clock(3725)).toBe("1:02:05");
  expect(isoDuration(194.537)).toBe("PT3M14S");
  expect(isoDuration(3600)).toBe("PT1H");
  expect(isoDuration(0)).toBe("PT0S");
});

async function captureHomepage(page, width) {
  await page.locator('.mobile-gallery').scrollIntoViewIfNeeded();
  for (const image of await page.locator('.mobile-gallery img').all()) {
    await image.evaluate((element) => element.decode());
  }
  await page.evaluate(() => window.scrollTo({ top: 0, behavior: "instant" }));
  await page.screenshot({ path: `/tmp/osprey-home-${width}.png`, fullPage: true });
  await page.screenshot({ path: `/tmp/osprey-hero-${width}.png` });
}

for (const width of [390, 1440]) {
  test(`homepage overview plays with captions and sound at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/");
    await captureHomepage(page, width);
    await page.getByRole("link", { name: "Typed algebraic effects", exact: true }).click();
    await expect(page).toHaveURL(/\/docs\/effects\/$/);
    const player = page.locator("#overview-video");
    await player.scrollIntoViewIfNeeded();
    await expect(player).toBeVisible();
    await expect(player.locator('track[kind="captions"]')).toHaveAttribute("src", /overview\.en\.vtt$/);
    await expectVideoPlays(player, { minAdvance: 0.25, label: `homepage video (${width}px)` });
    expect(await player.evaluate((video) => video.muted)).toBe(false);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    await expect(page.locator("article")).toContainText("Files.write");
  });
}

for (const width of [390, 1440]) {
  test(`homepage showcase film plays directly under the hero at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/");
    await expect(page.locator(".home > section").nth(1)).toHaveId("showcase");
    await page.goto("/#showcase");
    const player = page.locator("#showcase #showcase-video");
    await expect(player).toBeInViewport();
    await player.scrollIntoViewIfNeeded();
    await expect(player).toBeVisible();
    await expect(player).toHaveAttribute("poster", "/assets/videos/osprey-showcase-poster.jpg");
    await expect(player.locator("source")).toHaveAttribute("src", "/assets/videos/osprey-showcase.mp4");
    await expect(player).toHaveAttribute("aria-label", /web, Android, iPhone, macOS, Windows/);
    await expectVideoPlays(player, { minAdvance: 0.25, label: `homepage video (${width}px)` });
    expect(await player.evaluate((video) => video.videoWidth)).toBe(1920);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  });
}

test("homepage build panel shows a real Proof Workbench frame with a kernel-checked theorem", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#build code.language-python")).toHaveCount(0);
  await page.locator("footer").getByRole("link", { name: "Proofs and Mathematics" }).click();
  await page.locator('article a[href^="/docs/proofs/formal-verification/"]').first().click();
  await expect(page).toHaveURL(/\/docs\/proofs\/formal-verification\//);
  const shot = page.locator('article img[src="/assets/images/guides/proof-workbench-commutativity.png"]');
  await shot.scrollIntoViewIfNeeded();
  await expect(shot).toBeVisible();
  await expect(shot).toHaveAttribute("alt", /Proof Workbench.*p ∧ q → q ∧ p.*Osprey kernel/);
  expect(await shot.evaluate(async (img) => { await img.decode(); return img.naturalWidth; })).toBe(1356);
});


test("proof learning paths pair all six topics and keep current port evidence separate", async ({ page }) => {
  const topics = Object.keys(require("../src/_data/proofTopics.json"));
  expect(topics).toHaveLength(6);
  expect(proofVideos).toHaveLength(12);
  await page.goto("/docs/proofs/");
  for (const id of topics) {
    await expect(page.locator(`h2[id="${id}"]`)).toBeVisible();
    for (const suffix of ["", "-math"]) await expect(page.locator(`table a[href="${proofWatch(id + suffix)}"]`)).toHaveCount(1);
  }
  await expect(page.locator('.docs-nav-desktop a[href="/docs/proofs/"]')).toBeVisible();
  await expect(page.locator('.docs-nav-desktop a[href="/docs/proofs/dependent-types/"]')).toBeVisible();
  await expect(page.locator("main")).toContainText("real imported proofs in the native and VS Code Workbench");
  await expect(page.locator("main")).toContainText("The dated corpus totals below describe the wider repository checkpoint");
  await expect(page.locator("main")).not.toContainText("The films show ten selected supporting lemmas");
  await expect(page.locator("main")).toContainText("525 successful root checks");
});

async function expectFocusRing(page, link) {
  const type = () => link.evaluate((el) => [getComputedStyle(el).fontFamily, getComputedStyle(el).fontSize, el.offsetWidth, el.offsetHeight]);
  const resting = await type();
  await link.focus();
  await page.keyboard.press("Shift+Tab");
  await page.keyboard.press("Tab");
  await expect(link).toBeFocused();
  await expect(link).toHaveCSS("outline-style", "solid");
  expect(await type(), "keyboard focus adds a ring and changes nothing else").toEqual(resting);
}

for (const { id } of proofVideos) test(`proof film ${id} plays with real media, captions and chapters`, async ({ page }) => {
  await page.goto(proofWatch(id));
  const player = page.locator("figure.video video");
  await player.scrollIntoViewIfNeeded();
  await expectVideoPlays(player, { minAdvance: 0.2, label: `proof film ${id}` });
  expect(await player.evaluate(video => [video.videoWidth, video.videoHeight])).toEqual([1920, 1080]);
  expect(await player.evaluate(video => video.muted)).toBe(false);
  expect(await player.evaluate(video => video.duration)).toBeGreaterThanOrEqual(60);
  expect(await player.evaluate(video => video.duration)).toBeLessThanOrEqual(180);
  await expect.poll(() => player.evaluate(video => video.textTracks[0].cues?.length ?? 0)).toBeGreaterThan(0);
  await expect(page.locator(".video-chapters a").first()).toBeVisible();
  await expect(page.locator(".video-transcript li").first()).toBeVisible();
  // A playing video hides its controls after a while, and Tab then goes into it instead of past it.
  await player.evaluate(video => video.pause());
  for (const link of [page.locator(".video-chapters a").first(), page.locator(".video-transcript a").first()]) {
    await expectFocusRing(page, link);
  }
});

for (const width of [390, 1440]) test(`proof docs fit ${width}px and provide both audience routes`, async ({ page }) => {
  await page.setViewportSize({ width, height: 900 });
  for (const url of ["/docs/proofs/", proofWatch("proof-workbench"), "/docs/proofs/dependent-types/"]) {
    await page.goto(url);
    expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
    await page.screenshot({ path: `../../../target/film-review/proof-docs-${width}-${url.split("/").filter(Boolean).at(-1)}.png`, fullPage: true });
  }
});

test("the proofs guide embeds every captioned film directly", async ({ page }) => {
  await page.goto("/docs/proofs/");
  for (const { id } of proofVideos) {
    const player = page.locator(`#video-${id}`);
    await expect(player).toHaveCount(1);
    await expect(player).toHaveAttribute("controls", "");
    await expect(player.locator('track[kind="captions"]')).toHaveCount(1);
    await player.scrollIntoViewIfNeeded();
    await expectVideoPlays(player, { minAdvance: 0.2, label: `Inline playback: ${id}` });
    await player.evaluate(video => video.pause());
  }
});

function expectNavierSolution(text, label) {
  expect(text, label).toMatch(/Open\s?AI/i);
  expect(text, label).toMatch(/finite.time/i);
  expect(text, label).toMatch(/smooth forc/i);
  expect(text, label).toContain("Lean");
}

// The Workbench lesson's own prose is tested in osprey-native (scripts/proof/test-workbench-navier-lesson.py).
test("Navier docs credit the published OpenAI solution with its forcing hypothesis", () => {
  for (const file of ["proofs/index.md"]) {
    const text = fs.readFileSync(path.resolve(__dirname, "../src/docs", file), "utf8");
    expect(text, file).toContain("https://openai.com/index/navier-stokes-solution/");
    expectNavierSolution(text, file);
    expect(text, file).not.toMatch(/remains marked Active|evaluation process would continue/);
  }
});

test("both audience films narrate the solution and smooth forcing", () => {
  const captions = ["../src/assets/videos/osprey-navier-stokes-proof.en.vtt", "../src/assets/videos/osprey-navier-stokes-proof-math.en.vtt"];
  for (const file of captions) {
    const text = fs.readFileSync(path.resolve(__dirname, file), "utf8");
    expectNavierSolution(text, file);
    expect(text, file).not.toMatch(/evaluation process continues|marked Active/);
  }
});

test("proof watch titles and descriptions preserve punctuation once", async ({ page }) => {
  const entry = require("../src/_data/videos.json")["navier-stokes-proof"];
  await page.goto(proofWatch("navier-stokes-proof"));
  await expect(page).toHaveTitle(entry.name);
  await expect(page.locator('meta[name="description"]')).toHaveAttribute("content", entry.description);
  const graph = jsonLd(await page.content()).find(item => item["@graph"])["@graph"];
  const breadcrumb = graph.find(item => item["@type"] === "BreadcrumbList");
  expect(breadcrumb.itemListElement.at(-1).name).toBe(entry.name);
});

test("video duration metadata matches the delivered media", async ({ page }) => {
  await page.goto(WATCH);
  const { video, videoObject } = await import("../lib/videos.mjs");
  const entries = require("../src/_data/videos.json");
  for (const id of Object.keys(entries).filter(id => !id.startsWith("_"))) {
    const v = video(id);
    const seconds = await page.evaluate(src => new Promise((resolve, reject) => {
      const media = document.createElement("video");
      media.preload = "metadata";
      media.onloadedmetadata = () => resolve(media.duration);
      media.onerror = () => reject(new Error(`Cannot read delivered video: ${src}`));
      media.src = src;
    }), v.content);
    const markup = videoObject(id, `${ORIGIN}/watch/${id}/`, { url: ORIGIN });
    const time = markup.duration.match(/^PT(?:(\d+)H)?(?:(\d+)M)?(?:(\d+(?:\.\d+)?)S)?$/);
    expect(time, id).toBeTruthy();
    const encoded = Number(time[1] || 0) * 3600 + Number(time[2] || 0) * 60 + Number(time[3] || 0);
    expect(encoded, id).toBeCloseTo(seconds, 3);
    expect(v.durationSeconds, id).toBe(seconds);
  }
});

/** Installing Osprey and running a cloned example come before anything else. */
async function expectInstallFirst(article) {
  await expect(article.locator("h2").first()).toHaveText("Install Osprey, clone the examples, run one");
  const [install, clone, run] = [0, 1, 2].map((index) => article.locator("pre").nth(index));
  for (const command of ["code --install-extension nimblesite.osprey", "brew install nimblesite/tap/osprey", "scoop install osprey"]) await expect(install).toContainText(command);
  await expect(clone).toContainText("git clone https://github.com/Nimblesite/osprey-examples");
  await expect(clone).toContainText("make setup");
  await expect(run).toContainText("osprey src/osprey/examples/handlers/handlers.osp --run");
}

test("the documentation home plays no film and links every path to start", async ({ page }) => {
  await page.goto("/docs/");
  const article = page.locator("article");
  await expect(article.locator("h1")).toHaveText("Osprey documentation");
  await expect(article.locator("video, [data-video]")).toHaveCount(0);
  await expectInstallFirst(article);
  for (const [name, href] of [["Install Osprey", "/docs/installation/"], ["try the Playground", "/playground/"], ["Build your first app", "/docs/my-first-app/"], ["Examples", "/docs/examples/"], ["Tutorials", "/docs/tutorials/"], ["For AI agents", "/docs/for-ai/"], ["Flavors →", "/docs/flavors/"], ["See what runs on Osprey today →", "/docs/apps/"], ["Profiling", "/docs/profiling/"]]) {
    await expect(article.getByRole("link", { name, exact: true }), name).toHaveAttribute("href", href);
  }
  for (const phrase of ["safe, elegant and fast", "Default", "ML", "Python", "TypeScript", "Dart", "Osprey Native", "Vigil", "Perception"]) await expect(article).toContainText(phrase);
  // The tutorials index lists the Chromecast tutorial the home page no longer repeats.
  await page.goto("/docs/tutorials/");
  await expect(page.locator('a.video-card[href="/docs/tutorials/chromecast-from-mac/"]')).toBeVisible();
  await expect(page.locator('a.video-card[href="/docs/profiling/"][data-video="profiler"]')).toBeVisible();
  await expect(page.getByRole("link", { name: "Build your first app" })).toHaveAttribute("href", "/docs/my-first-app/");
});

// [ERR-MATCH] [MULTI-DECL-ABORT-RESULT] [EFFECTS-RESUME] [DOC-TUTORIAL-VIDEO-KIND]
test("find the error handling film on a phone and run all three badge policies", async ({ page }, testInfo) => {
  const { exampleResult, executeExample } = require("./helpers");
  await page.setViewportSize({ width: 375, height: 667 });
  await page.goto("/");
  await page.locator("#mobile-menu-toggle").click();
  await page.locator("#site-navigation").getByRole("link", { name: "Docs", exact: true }).click();
  await expect(page).toHaveURL(/\/docs\/$/);
  const menu = page.locator(".docs-nav-mobile");
  await menu.getByText("Docs", { exact: true }).click();
  await menu.locator("summary", { hasText: /^Language$/ }).click();
  await menu.getByRole("link", { name: "Error handling", exact: true }).click();
  await expect(page).toHaveURL(/\/docs\/error-handling\/$/);
  const introduction = await page.locator("article").evaluate(article => {
    const range = document.createRange();
    range.setStart(article, 0);
    range.setEndBefore(article.querySelector("figure.video"));
    return range.toString();
  });
  const transcript = await page.locator(".video-transcript").textContent();
  await expect(page.locator("article h2").first()).toContainText("Return a Result");
  await expect(page.locator("article .language-python")).toHaveCount(0);
  expect(transcript).not.toMatch(/Python|exception/i);
  for (const term of ["andThen", "finally", "abort", "resume"]) expect(transcript).toContain(term);
  const example = /badge|conference/i;
  expect(introduction).not.toMatch(example);
  expect(transcript).toMatch(example);
  for (const concept of ["Result", "compiler", "handler", "continuation"]) {
    expect(introduction).toContain(concept);
    expect(transcript.split(example, 1)[0]).toContain(concept);
  }
  const film = page.locator('[data-video="error-handling"] video');
  await expectVideoPlays(film);
  await film.evaluate(video => video.pause());
  await expect(page.locator(".video-transcript")).toContainText("continuation");
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBeLessThanOrEqual(375);
  const code = (hasText) => page.locator("pre > code.language-osprey", { hasText }).textContent();
  const run = (source, name) => executeExample(source, testInfo.outputPath(name + ".osp"));
  const result = await code("fn checkName(");
  expect(await run(result, "check")).toBe("Hello, Ada!\nMissing name\n");
  const missing = result.replace(/^ +Error .*$/m, "");
  expect(await exampleResult(missing, testInfo.outputPath("missing.osp"))).toContain("no arm for Error");
  const sheets = await code("fn sheets(");
  expect(sheets).toContain("12 / size");
  expect(await run(sheets, "sheets")).toBe("Count finished\n3.0 sheets\nCount finished\nCheck sheet size\n");
  expect(await run(await code("fn prepare(ms)"), "deadline")).toBe("Ready\nTimed out\n");
  const desk = await code("effect Registration");
  expect(await run(desk, "desk")).toBe("Missing name\nHello, Ada!\n");
  const unhandled = desk.split("fn desk(")[0] + 'print(strict(""))';
  expect(await exampleResult(unhandled, testInfo.outputPath("unhandled.osp"))).toContain("Nothing handles `Registration.stop`");
  const preview = await code("effect Badge");
  expect(await run(preview, "preview")).toBe("Hello, Guest!\nHello, Ada!\n");
  expect(await run(preview.replace('resume("Guest")', 'resume("Visitor")'), "edit")).toBe("Hello, Visitor!\nHello, Ada!\n");
});

async function checkTestingScreens(page) {
  await expect(page.locator("article h1")).toHaveText("Testing in Osprey");
  const beforeVideo = await page.locator("article").evaluate((article) => {
    const range = document.createRange();
    range.setStart(article, 0);
    range.setEndBefore(article.querySelector("figure.video"));
    return range.toString();
  });
  for (const heading of ["Write your first tests", "Try tests in the Playground", "Test Explorer in VS Code", "When fakes are a necessary evil"]) {
    expect(beforeVideo, heading).toContain(heading);
  }
  const shots = page.locator('.prose figure img[src*="/guides/testing-vscode-"]');
  await expect(shots).toHaveCount(3);
  for (const shot of await shots.all()) {
    await shot.scrollIntoViewIfNeeded();
    await expect.poll(() => shot.evaluate((img) => img.naturalWidth)).toBe(1440);
  }
}

test("Testing guide runs the shipping tests in both flavors and the Playground before the checkout video", async ({ page }, testInfo) => {
  const { runOsprey } = require("./helpers");
  await page.goto("/docs/testing/");
  await checkTestingScreens(page);
  const blocks = (await page.locator(".prose pre code").allTextContents()).map(block => block.trim());
  for (const [index, extension] of ["osp", "ospml"].entries()) {
    const file = testInfo.outputPath("shipping.test." + extension);
    fs.writeFileSync(file, blocks[index] + "\n");
    const output = runOsprey(["test", file]).trim().split("\n");
    expect(output[0]).toContain("# file:");
    expect(blocks).toContain(output.slice(1).join("\n"));
  }
  const playgroundHref = await page.locator('article a[href^="/playground/#osp/"]').first().getAttribute("href");
  expect(playgroundHref).toContain("shippingCents");
  await page.goto(playgroundHref);
  await expect(page.locator("#banner")).toHaveText("Compiler ready in your browser. Press Run.", { timeout: 45_000 });
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("# tests=3 passed=3 failed=0 skipped=0", { timeout: 30_000 });
});
