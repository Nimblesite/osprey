// Google Search Central image & video SEO verification across ALL blog posts:
// https://developers.google.com/search/docs/appearance/google-images
// https://developers.google.com/search/docs/appearance/structured-data/article
const fs = require("node:fs");
const path = require("node:path");
const { test, expect, BLOCKED_EXTERNAL_HOSTS, SITE, builtPages, collectProblems } = require("./helpers");

const ORIGIN = "https://www.ospreylang.dev";
const FILLER_ALT = /\b(?:screenshot|image|photo|picture)\s+of\b/i;

function listBlogPosts() {
  return builtPages()
    .filter((file) => /^blog\/[^/]+\/index\.html$/.test(file))
    .filter((file) => !fs.readFileSync(path.join(SITE, file), "utf8").includes('http-equiv="refresh"'))
    .map((file) => `/${file.replace(/index\.html$/, "")}`)
    .sort();
}

function checkImageObject(obj, label) {
  expect(obj["@type"], label).toBe("ImageObject");
  expect(obj.url, label).toMatch(/^https:\/\/www\.ospreylang\.dev\/assets\/images\//);
  expect(obj.contentUrl, label).toBe(obj.url);
  expect(obj.encodingFormat, label).toMatch(/^image\/(png|webp|jpeg)$/);
  expect(obj.width, label).toBeGreaterThan(0);
  expect(obj.height, label).toBeGreaterThan(0);
  expect(obj.caption?.trim().length, label).toBeGreaterThanOrEqual(10);
  expect(obj.creator?.name, label).toBeTruthy();
  expect(obj.copyrightNotice, label).toContain("Christian Findlay");
  expect(obj.creditText, label).toBeTruthy();
  expect(obj.license, label).toMatch(/^https:\/\//);
  expect(obj.acquireLicensePage, label).toMatch(/^https:\/\//);
}

const SEO_META_SELECTORS = [
  'meta[property="og:image"]',
  'meta[property="og:image:secure_url"]',
  'meta[property="og:image:type"]',
  'meta[property="og:image:width"]',
  'meta[property="og:image:height"]',
  'meta[property="og:image:alt"]',
  'meta[name="twitter:image"]',
  'meta[name="twitter:image:alt"]',
  'meta[property="article:published_time"]',
  'meta[property="article:modified_time"]',
];

function collectBlogMedia(page) {
  return page.evaluate(async () => {
    const decodeImg = async (el) => {
      el.scrollIntoView({ behavior: "instant" });
      await el.decode();
      return {
        current: new URL(el.currentSrc).pathname, w: Number(el.getAttribute("width")), h: Number(el.getAttribute("height")),
        nw: el.naturalWidth, nh: el.naturalHeight, alt: el.getAttribute("alt") || "",
        loading: el.getAttribute("loading"), decoding: el.getAttribute("decoding"), fetchpriority: el.getAttribute("fetchpriority"),
      };
    };
    const article = document.querySelector("article.prose");
    const heroInfos = [], figInfos = [];
    for (const el of article.querySelectorAll(".prose-hero")) heroInfos.push(await decodeImg(el));
    for (const fig of article.querySelectorAll("figure.prose-figure")) {
      figInfos.push({ img: await decodeImg(fig.querySelector("img")), caption: (fig.querySelector("figcaption")?.textContent || "").trim() });
    }
    const videos = [...article.querySelectorAll("figure.video video")].map((v) => ({ loading: v.getAttribute("loading"), preload: v.getAttribute("preload") }));
    return { heroInfos, figInfos, videos };
  });
}

function collectBlogMetadata(page) {
  return page.evaluate((metaSelectors) => {
    const clone = document.querySelector("article.prose").cloneNode(true);
    clone.querySelectorAll("pre, script, style, figcaption").forEach((n) => n.remove());
    const proseWords = (clone.textContent || "").trim().split(/\s+/).filter(Boolean).length;
    const robots = document.querySelector('meta[name="robots"]')?.getAttribute("content") ?? null;
    const metas = Object.fromEntries(metaSelectors.map((sel) => [sel, document.querySelector(sel)?.getAttribute("content") ?? ""]));
    const ldJson = document.querySelector('script[type="application/ld+json"]')?.textContent || "";
    return { proseWords, robots, metas, ldJson };
  }, SEO_META_SELECTORS);
}

async function collectBlogSnapshot(page) {
  const [media, meta] = await Promise.all([collectBlogMedia(page), collectBlogMetadata(page)]);
  return { ...media, ...meta };
}

function assertGoodImage(info, label, minWidth) {
  expect(info.current, `${label} WebP`).toMatch(/\.webp$/);
  expect(info.nw, `${label} width`).toBeGreaterThanOrEqual(minWidth);
  expect([info.w, info.h], `${label} dims`).toEqual([info.nw, info.nh]);
  expect(info.alt.length, `${label} alt`).toBeGreaterThanOrEqual(15);
  expect(info.alt, `${label} alt filler`).not.toMatch(FILLER_ALT);
}

function assertArticleImages(snapshot, route) {
  expect(snapshot.heroInfos.length, `${route} hero`).toBe(1);
  const hero = snapshot.heroInfos[0];
  expect(hero.loading, `${route} hero eager`).toBe("eager");
  expect(hero.fetchpriority, `${route} hero priority`).toBe("high");
  assertGoodImage(hero, `${route} hero`, 1200);

  expect(snapshot.figInfos.length, `${route} body screenshots`).toBeGreaterThanOrEqual(1);
  for (const { img, caption } of snapshot.figInfos) {
    expect(img.loading, `${route} lazy body`).toBe("lazy");
    expect(img.decoding, `${route} async decoding`).toBe("async");
    assertGoodImage(img, `${route} body`, 1);
    expect(caption.length, `${route} caption`).toBeGreaterThanOrEqual(15);
  }
  return snapshot.figInfos.length;
}

function assertArticleSeo(snapshot, route, totalImages, videoCount) {
  expect(snapshot.robots, `${route} max-image-preview`).toContain("max-image-preview:large");
  if (videoCount > 0) expect(snapshot.robots, `${route} max-video-preview`).toContain("max-video-preview:-1");
  for (const selector of SEO_META_SELECTORS) {
    expect(snapshot.metas[selector].trim().length, `${route} ${selector}`).toBeGreaterThan(0);
  }
  const graph = JSON.parse(snapshot.ldJson)["@graph"];
  const post = graph.find((item) => item["@type"] === "BlogPosting");
  expect(post, `${route} BlogPosting`).toBeTruthy();
  expect(post.wordCount, `${route} wordCount`).toBeGreaterThan(50);
  expect(Array.isArray(post.image), `${route} image array`).toBe(true);
  expect(post.image.length, `${route} image count`).toBe(totalImages);
  expect(post.image[0].representativeOfPage, `${route} hero representative`).toBe(true);
  for (const imgObj of post.image) checkImageObject(imgObj, `${route} ${imgObj.url}`);
  return post;
}

test("robots.txt advertises valid image-sitemap.xml and video-sitemap.xml covering all blog media", () => {
  const robots = fs.readFileSync(path.join(SITE, "robots.txt"), "utf8");
  for (const map of ["sitemap.xml", "image-sitemap.xml", "video-sitemap.xml"]) {
    expect(robots).toContain(`Sitemap: ${ORIGIN}/${map}`);
  }
  expect(robots).not.toContain("Disallow: /assets/");

  const imageXml = fs.readFileSync(path.join(SITE, "image-sitemap.xml"), "utf8");
  expect(imageXml).toContain('xmlns:image="http://www.google.com/schemas/sitemap-image/1.1"');
  expect(imageXml).not.toMatch(/<image:(?:caption|title|geo_location|license)>/);
  const locs = new Set([...imageXml.matchAll(/<image:loc>([^<]+)<\/image:loc>/g)].map((m) => m[1]));
  expect(locs.size).toBeGreaterThanOrEqual(80);
  for (const route of listBlogPosts()) {
    expect(imageXml, `image-sitemap includes ${route}`).toContain(`<loc>${ORIGIN}${route}</loc>`);
  }

  const videoXml = fs.readFileSync(path.join(SITE, "video-sitemap.xml"), "utf8");
  expect(videoXml).toContain('xmlns:video="http://www.google.com/schemas/sitemap-video/1.1"');
  expect(videoXml).not.toMatch(/&(?!amp;|lt;|gt;|quot;|apos;|#\d+;|#x[0-9a-fA-F]+;)/);
});

test("every blog post meets Google image/video metadata, WebP delivery, and visual cadence standards", async ({ page }) => {
  const routes = listBlogPosts();
  expect(routes.length).toBeGreaterThanOrEqual(22);
  const imageXml = fs.readFileSync(path.join(SITE, "image-sitemap.xml"), "utf8");
  const problems = collectProblems(page, "blog-seo");

  for (const route of routes) {
    problems.pageErrors.length = 0;
    problems.failedRequests.length = 0;
    const resp = await page.goto(route, { waitUntil: "load" });
    expect(resp.status(), route).toBe(200);
    const snapshot = await collectBlogSnapshot(page);
    const bodyImgCount = assertArticleImages(snapshot, route);
    for (const vid of snapshot.videos) {
      expect(vid.loading, `${route} lazy video`).toBe("lazy");
      expect(vid.preload, `${route} preload none`).toBe("none");
    }
    const visuals = bodyImgCount + snapshot.videos.length;
    expect(visuals, `${route}: ${snapshot.proseWords} words with ${visuals} visuals`).toBeGreaterThanOrEqual(Math.ceil(snapshot.proseWords / 400));

    const post = assertArticleSeo(snapshot, route, bodyImgCount + 1, snapshot.videos.length);
    for (const imgObj of post.image) {
      expect(imageXml, `${route} sitemap has ${imgObj.url}`).toContain(`<image:loc>${imgObj.url}</image:loc>`);
    }
    await expect.poll(() => problems.pendingRequests.size, `${route} site requests`).toBe(0);
    expect(problems.pageErrors, `${route} pageErrors`).toEqual([]);
    expect(problems.failedRequests, `${route} failedRequests`).toEqual([]);
  }
});

test("reframed error-model post highlights proofs, benchmarks, and adversarial review with zero overflow", async ({ page }) => {
  const route = "/blog/2026-12-13-designing-osprey-error-model-proofs-benchmarks-review/";
  for (const vp of [{ width: 1440, height: 900 }, { width: 390, height: 844 }]) {
    await page.setViewportSize(vp);
    await page.goto(route, { waitUntil: "load" });
    await page.evaluate(() => document.fonts.ready);
    await expect(page.locator("article.prose h1")).toContainText("Designing Osprey's Error Model");
    await expect(page.locator("article.prose figure.prose-figure")).toHaveCount(6);
    expect(await page.evaluate(() => document.documentElement.scrollWidth - window.innerWidth), `${vp.width}px`).toBeLessThanOrEqual(2);
  }
});

test("external analytics and font hosts are aborted so page load never stalls on third-party networks", async ({ page }) => {
  const finished = [];
  const aborted = [];
  page.on("requestfinished", (req) => { if (BLOCKED_EXTERNAL_HOSTS.test(req.url())) finished.push(req.url()); });
  page.on("requestfailed", (req) => { if (BLOCKED_EXTERNAL_HOSTS.test(req.url())) aborted.push(req.url()); });
  const resp = await page.goto("/blog/2026-12-13-designing-osprey-error-model-proofs-benchmarks-review/", { waitUntil: "load" });
  expect(resp.status()).toBe(200);
  expect(finished).toEqual([]);
  expect(aborted.length).toBeGreaterThanOrEqual(2);
});
