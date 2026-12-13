// Google Search Central image & video SEO verification across ALL blog posts:
// https://developers.google.com/search/docs/appearance/google-images
// https://developers.google.com/search/docs/appearance/structured-data/article
const fs = require("node:fs");
const path = require("node:path");
const { test, expect } = require("@playwright/test");
const { SITE, builtPages, collectProblems } = require("./helpers");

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

async function readRenderedImage(img) {
  await img.scrollIntoViewIfNeeded();
  return img.evaluate(async (el) => {
    await el.decode();
    return {
      current: new URL(el.currentSrc).pathname,
      w: Number(el.getAttribute("width")),
      h: Number(el.getAttribute("height")),
      nw: el.naturalWidth,
      nh: el.naturalHeight,
      alt: el.getAttribute("alt") || "",
    };
  });
}

function assertGoodImage(info, label, minWidth) {
  expect(info.current, `${label} WebP`).toMatch(/\.webp$/);
  expect(info.nw, `${label} width`).toBeGreaterThanOrEqual(minWidth);
  expect([info.w, info.h], `${label} dims`).toEqual([info.nw, info.nh]);
  expect(info.alt.length, `${label} alt`).toBeGreaterThanOrEqual(15);
  expect(info.alt, `${label} alt filler`).not.toMatch(FILLER_ALT);
}

async function auditArticleImages(page, route) {
  const article = page.locator("article.prose");
  const hero = article.locator(".prose-hero");
  await expect(hero, `${route} hero`).toHaveCount(1);
  await expect(hero, `${route} hero eager`).toHaveAttribute("loading", "eager");
  await expect(hero, `${route} hero priority`).toHaveAttribute("fetchpriority", "high");
  assertGoodImage(await readRenderedImage(hero), `${route} hero`, 1200);

  const figures = article.locator("figure.prose-figure");
  const figCount = await figures.count();
  expect(figCount, `${route} body screenshots`).toBeGreaterThanOrEqual(1);
  for (const fig of await figures.all()) {
    const img = fig.locator("img");
    await expect(img, `${route} lazy body`).toHaveAttribute("loading", "lazy");
    await expect(img, `${route} async decoding`).toHaveAttribute("decoding", "async");
    assertGoodImage(await readRenderedImage(img), `${route} body`, 1);
    expect(((await fig.locator("figcaption").textContent()) || "").trim().length, `${route} caption`).toBeGreaterThanOrEqual(15);
  }
  return figCount;
}

async function auditArticleSeo(page, route, totalImages, videoCount) {
  const robots = await page.locator('meta[name="robots"]').getAttribute("content");
  expect(robots, `${route} max-image-preview`).toContain("max-image-preview:large");
  if (videoCount > 0) expect(robots, `${route} max-video-preview`).toContain("max-video-preview:-1");
  for (const selector of [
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
  ]) {
    expect((await page.locator(selector).getAttribute("content"))?.trim().length, `${route} ${selector}`).toBeGreaterThan(0);
  }

  const graph = JSON.parse(await page.locator('script[type="application/ld+json"]').textContent())["@graph"];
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

  for (const route of routes) {
    const problems = collectProblems(page, route);
    const resp = await page.goto(route, { waitUntil: "domcontentloaded" });
    expect(resp.status(), route).toBe(200);
    await page.waitForLoadState("load");
    const bodyImgCount = await auditArticleImages(page, route);
    const videos = page.locator("article.prose figure.video video");
    const videoCount = await videos.count();
    for (const vid of await videos.all()) {
      await expect(vid, `${route} lazy video`).toHaveAttribute("loading", "lazy");
      await expect(vid, `${route} preload none`).toHaveAttribute("preload", "none");
    }
    const proseWords = await page.locator("article.prose").evaluate((el) => {
      const clone = el.cloneNode(true);
      clone.querySelectorAll("pre, script, style, figcaption").forEach((n) => n.remove());
      return (clone.textContent || "").trim().split(/\s+/).filter(Boolean).length;
    });
    const visuals = bodyImgCount + videoCount;
    expect(visuals, `${route}: ${proseWords} words with ${visuals} visuals`).toBeGreaterThanOrEqual(Math.ceil(proseWords / 400));

    const post = await auditArticleSeo(page, route, bodyImgCount + 1, videoCount);
    for (const imgObj of post.image) {
      expect(imageXml, `${route} sitemap has ${imgObj.url}`).toContain(`<image:loc>${imgObj.url}</image:loc>`);
    }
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
