// Image optimization, intrinsic dimension lookup, Google ImageObject/BlogPosting
// metadata, and XML image sitemap generation per https://developers.google.com/search/docs.
import { existsSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const SRC = new URL("../src/", import.meta.url);
const SIZE_CACHE = new Map();

const MIME = {
  png: "image/png",
  webp: "image/webp",
  jpg: "image/jpeg",
  jpeg: "image/jpeg",
  svg: "image/svg+xml",
  avif: "image/avif",
};

export const escapeHtml = (text) =>
  String(text).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

export const escapeXml = (text) => escapeHtml(text).replace(/'/g, "&apos;");

export const stripTags = (html) => html.replace(/<\/?[^>]+(>|$)/g, "");

export const decodeEntities = (html) =>
  html
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;|&apos;/g, "'")
    .replace(/&amp;/g, "&");

const escapeRegex = (value) => value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

export const mimeFor = (path) => {
  const clean = path.split(/[?#]/)[0].toLowerCase();
  const ext = clean.slice(clean.lastIndexOf(".") + 1);
  return MIME[ext] || "image/png";
};

function readPngSize(buf) {
  if (buf.length < 24 || buf[0] !== 0x89 || buf[1] !== 0x50) return null;
  return { width: buf.readUInt32BE(16), height: buf.readUInt32BE(20) };
}

function readWebpSize(buf) {
  if (buf.length < 30 || buf.toString("ascii", 0, 4) !== "RIFF" || buf.toString("ascii", 8, 12) !== "WEBP") return null;
  const tag = buf.toString("ascii", 12, 16);
  if (tag === "VP8X") {
    const width = 1 + (buf[24] | (buf[25] << 8) | (buf[26] << 16));
    const height = 1 + (buf[27] | (buf[28] << 8) | (buf[29] << 16));
    return { width, height };
  }
  if (tag === "VP8 ") return { width: buf.readUInt16LE(26) & 0x3fff, height: buf.readUInt16LE(28) & 0x3fff };
  if (tag === "VP8L") {
    const bits = buf.readUInt32LE(21);
    return { width: (bits & 0x3fff) + 1, height: ((bits >> 14) & 0x3fff) + 1 };
  }
  return null;
}

function readJpegSize(buf) {
  if (buf.length < 4 || buf[0] !== 0xff || buf[1] !== 0xd8) return null;
  let i = 2;
  while (i + 9 < buf.length) {
    while (i < buf.length && buf[i] !== 0xff) i += 1;
    while (i < buf.length && buf[i] === 0xff) i += 1;
    if (i >= buf.length) break;
    const m = buf[i];
    if (m === 0xd8 || m === 0xd9 || m === 0x01 || (m >= 0xd0 && m <= 0xd7)) { i += 1; continue; }
    const len = buf.readUInt16BE(i + 1);
    const isSof = m >= 0xc0 && m <= 0xcf && ![0xc4, 0xc8, 0xcc].includes(m);
    if (isSof) return { height: buf.readUInt16BE(i + 4), width: buf.readUInt16BE(i + 6) };
    if (len < 2) break;
    i += 1 + len;
  }
  return null;
}

export function readImageSize(srcPath) {
  const clean = srcPath.split(/[?#]/)[0];
  if (!clean.startsWith("/")) return null;
  if (SIZE_CACHE.has(clean)) return SIZE_CACHE.get(clean);
  const file = new URL(clean.replace(/^\//, ""), SRC);
  if (!existsSync(file)) { SIZE_CACHE.set(clean, null); return null; }
  const buf = readFileSync(file);
  const size = readPngSize(buf) || readWebpSize(buf) || readJpegSize(buf);
  SIZE_CACHE.set(clean, size);
  return size;
}

export function webpSibling(srcPath) {
  const clean = srcPath.split(/[?#]/)[0];
  if (!/\.(png|jpe?g)$/i.test(clean)) return null;
  const candidate = clean.replace(/\.(png|jpe?g)$/i, ".webp");
  return existsSync(new URL(candidate.replace(/^\//, ""), SRC)) ? candidate : null;
}

export function figureShortcode(src, alt, caption = "") {
  const size = readImageSize(src);
  const dims = size ? ` width="${size.width}" height="${size.height}"` : "";
  const webp = webpSibling(src);
  const img = `<img src="${escapeHtml(src)}" alt="${escapeHtml(alt)}"${dims} loading="lazy" decoding="async">`;
  const media = webp ? `<picture>\n    <source srcset="${escapeHtml(webp)}" type="image/webp">\n    ${img}\n  </picture>` : img;
  const cap = caption ? `\n  <figcaption>${escapeHtml(caption)}</figcaption>` : "";
  return `<figure class="prose-figure">\n  ${media}${cap}\n</figure>`;
}

function setAttr(attrs, name, value) {
  const rx = new RegExp(`\\s${name}="[^"]*"`, "i");
  const entry = ` ${name}="${value}"`;
  return rx.test(attrs) ? attrs.replace(rx, entry) : `${attrs}${entry}`;
}

function upgradeImgAttrs(attrs) {
  const src = attrs.match(/\bsrc="([^"]+)"/i)?.[1];
  if (!src || !src.startsWith("/assets/")) return attrs;
  let next = attrs;
  const size = readImageSize(src);
  if (size) {
    next = setAttr(next, "width", size.width);
    next = setAttr(next, "height", size.height);
  }
  const eager = /\bclass="[^"]*\bprose-hero\b/i.test(next) || /\bloading="eager"/i.test(next);
  if (!eager) {
    if (!/\bloading="/i.test(next)) next = `${next} loading="lazy"`;
    if (!/\bdecoding="/i.test(next)) next = `${next} decoding="async"`;
  }
  return next;
}

function wrapArticleImagesWithPicture(html) {
  return html.replace(/<article class="prose"[\s\S]*?<\/article>/, (article) =>
    article.replace(/<picture\b[\s\S]*?<\/picture>|<img\b([^>]*)>/gi, (match, attrs) => {
      if (match.toLowerCase().startsWith("<picture")) return match;
      const src = attrs.match(/\bsrc="([^"]+)"/i)?.[1];
      const webp = src ? webpSibling(src) : null;
      return webp ? `<picture><source srcset="${webp}" type="image/webp">${match}</picture>` : match;
    })
  );
}

export function enhancePageImages(html) {
  const sized = html.replace(/<img\b([^>]*)>/gi, (_m, attrs) => `<img${upgradeImgAttrs(attrs)}>`);
  return wrapArticleImagesWithPicture(sized);
}

export function ensureRobotsPreview(html) {
  const hasVideo = /<video\b/i.test(html);
  const target = hasVideo
    ? "index, follow, max-video-preview:-1, max-image-preview:large"
    : "index, follow, max-image-preview:large";
  return html.replace(/<meta name="robots" content="([^"]*)">/i, (tag, current) => {
    if (/noindex/i.test(current)) return tag;
    if (current.includes("max-image-preview:large") && (!hasVideo || current.includes("max-video-preview:-1"))) return tag;
    return `<meta name="robots" content="${target}">`;
  });
}

function replaceMeta(html, attribute, name, value) {
  const rx = new RegExp(`<meta ${attribute}="${escapeRegex(name)}" content="[^"]*">`);
  return html.replace(rx, `<meta ${attribute}="${name}" content="${escapeHtml(value)}">`);
}

function insertMetaAfter(html, attribute, anchor, name, value) {
  if (html.includes(`${attribute}="${name}"`)) return replaceMeta(html, attribute, name, value);
  const rx = new RegExp(`(<meta ${attribute}="${escapeRegex(anchor)}" content="[^"]*">)`);
  return html.replace(rx, `$1\n  <meta ${attribute}="${name}" content="${escapeHtml(value)}">`);
}

function parseImgEntry(attrs, caption = "") {
  const src = attrs.match(/\bsrc="([^"]+)"/i)?.[1];
  if (!src || !src.startsWith("/assets/")) return null;
  const alt = decodeEntities(attrs.match(/\balt="([^"]*)"/i)?.[1] || "").trim();
  const size = readImageSize(src);
  const width = size?.width || Number(attrs.match(/\bwidth="(\d+)"/i)?.[1] || 0);
  const height = size?.height || Number(attrs.match(/\bheight="(\d+)"/i)?.[1] || 0);
  const representative = /\bclass="[^"]*\bprose-hero\b/i.test(attrs);
  if (!alt && !representative) return null;
  return { src, alt, caption: caption.trim(), width, height, representative };
}

export function extractArticleImages(html) {
  const article = html.match(/<article class="prose"[^>]*>([\s\S]*?)<\/article>/)?.[1];
  if (!article) return [];
  const clean = article.replace(/<a class="video-card"[\s\S]*?<\/a>/g, "");
  const captions = new Map();
  for (const [, block] of clean.matchAll(/<figure\b[^>]*>([\s\S]*?)<\/figure>/gi)) {
    const src = block.match(/<img\b[^>]*\bsrc="([^"]+)"/i)?.[1];
    const cap = block.match(/<figcaption\b[^>]*>([\s\S]*?)<\/figcaption>/i)?.[1];
    if (src && cap) captions.set(src, decodeEntities(stripTags(cap)).trim());
  }
  const seen = new Set();
  const list = [];
  for (const [, attrs] of clean.matchAll(/<img\b([^>]*)>/gi)) {
    const entry = parseImgEntry(attrs, captions.get(attrs.match(/\bsrc="([^"]+)"/i)?.[1] || "") || "");
    if (entry && !seen.has(entry.src)) { seen.add(entry.src); list.push(entry); }
  }
  return list;
}

export function buildImageObject(img, site) {
  const url = new URL(img.src, site.url).href;
  const caption = img.caption || img.alt;
  return {
    "@type": "ImageObject",
    url,
    contentUrl: url,
    encodingFormat: mimeFor(img.src),
    ...(img.width ? { width: img.width } : {}),
    ...(img.height ? { height: img.height } : {}),
    ...(caption ? { caption } : {}),
    ...(img.alt ? { description: img.alt } : {}),
    creator: { "@type": "Person", name: site.author, url: site.authorUrl },
    copyrightNotice: "© Christian Findlay / Nimblesite",
    creditText: "Osprey Programming Language",
    license: "https://github.com/Nimblesite/osprey/blob/main/LICENSE",
    acquireLicensePage: `${site.url}/credits/`,
    ...(img.representative ? { representativeOfPage: true } : {}),
  };
}

function updateSocialCards(html, hero, modified, tags, site) {
  const url = new URL(hero.src, site.url).href;
  let out = [
    ["property", "og:image", url],
    ["property", "og:image:width", hero.width],
    ["property", "og:image:height", hero.height],
    ["name", "twitter:image", url],
  ].reduce((acc, item) => replaceMeta(acc, ...item), html);
  out = insertMetaAfter(out, "property", "og:image", "og:image:secure_url", url);
  out = insertMetaAfter(out, "property", "og:image:secure_url", "og:image:type", mimeFor(hero.src));
  out = insertMetaAfter(out, "property", "og:image:height", "og:image:alt", hero.alt);
  out = insertMetaAfter(out, "name", "twitter:image", "twitter:image:alt", hero.alt);
  const published = html.match(/"datePublished":\s*"([^"]+)"/)?.[1];
  if (published) {
    const lastModified = modified || published;
    out = insertMetaAfter(out, "property", "og:type", "article:published_time", published);
    out = insertMetaAfter(out, "property", "article:published_time", "article:author", site.authorUrl);
    out = insertMetaAfter(out, "property", "article:author", "article:modified_time", lastModified);
    out = insertMetaAfter(out, "property", "article:modified_time", "og:updated_time", lastModified);
    const tagMeta = tags.map((tag) => `  <meta property="article:tag" content="${escapeHtml(tag)}">`).join("\n");
    if (tagMeta && !out.includes('property="article:tag"')) {
      out = out.replace(/(<meta property="og:updated_time" content="[^"]*">)/, `$1\n${tagMeta}`);
    }
  }
  return out;
}

function countArticleWords(html) {
  const article = html.match(/<article class="prose"[^>]*>([\s\S]*?)<\/article>/)?.[1] || "";
  const text = stripTags(article.replace(/<pre\b[\s\S]*?<\/pre>|<script\b[\s\S]*?<\/script>/gi, " "));
  return (text.match(/\b[\w]+(?:['’-][\w]+)*\b/g) || []).length;
}

function enrichOrganization(graph) {
  const website = graph.find((item) => item["@type"] === "WebSite");
  const org = graph.find((item) => item["@type"] === "Organization");
  if (!org) return;
  org.alternateName = "Osprey";
  if (website?.description) org.description = website.description;
  if (website) website.publisher = { "@id": org["@id"] };
  if (org.logo?.url) {
    const path = new URL(org.logo.url).pathname;
    const size = readImageSize(path);
    if (size) { org.logo.width = size.width; org.logo.height = size.height; }
  }
}

export function enrichBlogMetadata(html, rewriteStructuredData, site) {
  if (!html.includes('"@type": "BlogPosting"')) return html;
  const images = extractArticleImages(html);
  const hero = images.find((img) => img.representative) || images[0];
  if (!hero) return html;
  const modified = html.match(/\bdata-date-modified="([^"]+)"/)?.[1];
  const rawTags = html.match(/\bdata-article-tags="([^"]*)"/)?.[1] || "";
  const tags = rawTags.split(",").map((t) => decodeEntities(t).trim()).filter((t) => t && t !== "blog");
  const wordCount = countArticleWords(html);
  const cleaned = html.replace(/\sdata-article-tags="[^"]*"/, "");
  const withCards = updateSocialCards(cleaned, hero, modified, tags, site);
  return rewriteStructuredData(withCards, (graph) => {
    const post = graph.find((item) => item["@type"] === "BlogPosting");
    if (!post) return false;
    post.headline = post.name;
    post.image = images.map((img) => buildImageObject(img, site));
    post.mainEntityOfPage = { "@type": "WebPage", "@id": post.url };
    post.publisher = { "@id": `${site.url}/#organization` };
    post.articleSection = "Blog";
    if (wordCount > 0) post.wordCount = wordCount;
    if (tags.length) post.keywords = tags.join(", ");
    if (post.author?.name === site.author) post.author.url = site.authorUrl;
    if (post.datePublished) post.dateModified = modified || post.datePublished;
    enrichOrganization(graph);
    return true;
  });
}

function collectHtmlFiles(dir, rel = "") {
  const entries = readdirSync(dir, { withFileTypes: true });
  return entries.flatMap((entry) => {
    if (!rel && entry.name.startsWith("docs-contract-")) return [];
    const nextRel = rel ? `${rel}/${entry.name}` : entry.name;
    const full = join(dir, entry.name);
    if (entry.isDirectory()) return collectHtmlFiles(full, nextRel);
    return entry.name.endsWith(".html") ? [nextRel] : [];
  });
}

function pageUrlFor(file, siteUrl) {
  if (file === "index.html") return `${siteUrl}/`;
  return `${siteUrl}/${file.replace(/index\.html$/, "")}`;
}

export function writeImageSitemap(outputDir, siteUrl) {
  const rows = [];
  for (const file of collectHtmlFiles(outputDir).sort()) {
    const html = readFileSync(join(outputDir, file), "utf8");
    if (html.includes('http-equiv="refresh"') || html.includes('content="noindex"')) continue;
    const main = html.match(/<main\b[^>]*>([\s\S]*?)<\/main>/i)?.[1] || "";
    const seen = new Set();
    for (const [, src] of main.matchAll(/<img\b[^>]*\bsrc="(\/assets\/images\/[^"]+)"/gi)) {
      const clean = src.split(/[?#]/)[0];
      seen.add(new URL(clean, siteUrl).href);
    }
    if (!seen.size) continue;
    const locs = [...seen].map((url) => `    <image:image>\n      <image:loc>${escapeXml(url)}</image:loc>\n    </image:image>`).join("\n");
    rows.push(`  <url>\n    <loc>${escapeXml(pageUrlFor(file, siteUrl))}</loc>\n${locs}\n  </url>`);
  }
  const xml = `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:image="http://www.google.com/schemas/sitemap-image/1.1">\n${rows.join("\n")}\n</urlset>\n`;
  writeFileSync(join(outputDir, "image-sitemap.xml"), xml, "utf8");
}
