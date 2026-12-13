// Eleventy config — Osprey website built on the eleventy-plugin-techdoc theme.
// The theme (a structural-only "virtual theme") provides the HTML shell, head
// SEO/JSON-LD, nav/footer, dark mode, and auto-generates sitemap/robots/feed/
// llms.txt. It also registers syntaxhighlight, rss, navigation, markdown and a
// `year` shortcode — so this config must NOT re-register those. We add only
// what is Osprey-specific: the Prism grammar for `.osp`, a transform that
// highlights raw `language-osprey` blocks, and the playground shortcodes.
import techdoc from "eleventy-plugin-techdoc";
import Prism from "prismjs";
import "prismjs/components/prism-python.js";
import { DateTime } from "luxon";
import { renderToString as renderTypeDiagram } from "typediagram-core";
// Shared by the syntaxhighlight plugin, the transform below, and the browser
// studio page — one grammar, one colour scheme for the language.
import { ospreyGrammar } from "./src/js/osprey-grammar.mjs";
import videos from "./lib/videos.mjs";
import { currentDoc, navIcon, renderNavigation } from "./lib/navigation.mjs";
import { versionAssets } from "./lib/asset-versions.mjs";

const SITE_URL = "https://www.ospreylang.dev";
const AUTHOR_URL = "https://www.christianfindlay.com/";

function copyBrowserLibraries(config) {
  config.addPassthroughCopy({
    "node_modules/prismjs/components/prism-core.min.js": "assets/vendor/prism/prism-core.min.js",
    "node_modules/prismjs/components/prism-sql.min.js": "assets/vendor/prism/prism-sql.min.js",
    "node_modules/prismjs/LICENSE": "assets/vendor/prism/LICENSE",
    "node_modules/sql.js/dist/sql-wasm.js": "assets/vendor/sqlite/sql-wasm.js",
    "node_modules/sql.js/dist/sql-wasm.wasm": "assets/vendor/sqlite/sql-wasm.wasm",
    "node_modules/sql.js/LICENSE": "assets/vendor/sqlite/LICENSE",
  });
}

// ML flavor (.ospml) — offside layout, curry-by-default, whitespace application,
// `\x => e` lambdas and `:=` mutation. Both flavors share effect keywords and
// the token palette; ML omits the Default `fn` keyword.
// See spec 0024 (ML Flavor Syntax) and 0023 (Language Flavors).
// ML adds `(* … *)` block comments (one nesting level) and whitespace
// application, so a call at the head of a line (`greet ()`, `jsonFree doc`)
// is a function like the Default flavor's `greet()`.
const ospreyMlGrammar = {
  ...ospreyGrammar,
  comment: [
    ...ospreyGrammar.comment,
    { pattern: /\(\*(?:[^(*]|\((?!\*)|\*(?!\))|\(\*[\s\S]*?\*\))*\*\)/, greedy: true },
  ],
  function: [
    ospreyGrammar.function,
    { pattern: /(^[ \t]*)[a-zA-Z_][a-zA-Z0-9_]*(?=[ \t]+[\w"(\[])/m, lookbehind: true },
  ],
  keyword:
    /\b(?:let|mut|match|type|effect|perform|handler|handle|static|control|abort|once|many|replayable|resume|return|use|try|finally|never|in|extern|spawn|await|yield|if|else|import|module|true|false|where|Unit|Result|Success|Failure|Error|Option|Some|None|Ok|Err|Handler)\b/,
};

function ensureOsprey() {
  if (!Prism.languages.osprey) Prism.languages.osprey = ospreyGrammar;
  if (!Prism.languages["osprey-ml"]) Prism.languages["osprey-ml"] = ospreyMlGrammar;
}

// Recover the original source text from already-rendered markup. Every
// transform below re-parses code the markdown pipeline has escaped (and
// sometimes tokenised), so both steps live here once. `&amp;` MUST decode last
// or `&amp;lt;` — a literal `&lt;` in the source — would decode twice into `<`.
const stripTags = (html) => html.replace(/<\/?[^>]+(>|$)/g, "");
const decodeEntities = (html) =>
  html
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&quot;/g, '"')
    .replace(/&#39;/g, "'")
    .replace(/&amp;/g, "&");

const escapeRegex = (value) => value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

function replaceMeta(html, attribute, name, value) {
  const pattern = new RegExp(
    `<meta ${attribute}="${escapeRegex(name)}" content="[^"]*">`
  );
  return html.replace(pattern, `<meta ${attribute}="${name}" content="${value}">`);
}

function insertMetaAfter(html, attribute, anchor, name, value) {
  if (html.includes(`${attribute}="${name}"`)) return replaceMeta(html, attribute, name, value);
  const pattern = new RegExp(
    `(<meta ${attribute}="${escapeRegex(anchor)}" content="[^"]*">)`
  );
  return html.replace(pattern, `$1\n  <meta ${attribute}="${name}" content="${value}">`);
}

function extractHeroMetadata(html) {
  const hero = html.match(
    /<img class="prose-hero" src="([^"]+)" alt="([^"]*)" width="(\d+)" height="(\d+)"/
  );
  if (!hero) return null;
  return {
    url: new URL(hero[1], SITE_URL).href,
    alt: hero[2],
    width: Number(hero[3]),
    height: Number(hero[4]),
  };
}

function updateBlogSocialCards(html, hero, modified) {
  const values = [
    ["property", "og:image", hero.url],
    ["property", "og:image:width", hero.width],
    ["property", "og:image:height", hero.height],
    ["name", "twitter:image", hero.url],
  ];
  let updated = values.reduce((result, item) => replaceMeta(result, ...item), html);
  updated = insertMetaAfter(updated, "property", "og:image:height", "og:image:alt", hero.alt);
  const published = html.match(/"datePublished":\s*"([^"]+)"/)?.[1];
  if (published) {
    updated = insertMetaAfter(updated, "property", "og:type", "article:published_time", published);
    updated = insertMetaAfter(updated, "property", "article:published_time", "article:author", AUTHOR_URL);
    const lastModified = modified || published;
    updated = insertMetaAfter(
      updated,
      "property",
      "article:author",
      "article:modified_time",
      lastModified
    );
    updated = insertMetaAfter(
      updated,
      "property",
      "article:modified_time",
      "og:updated_time",
      lastModified
    );
  }
  return insertMetaAfter(updated, "name", "twitter:image", "twitter:image:alt", hero.alt);
}

function enrichBlogPost(post, hero, modified) {
  post.headline = post.name;
  post.image = {
    "@type": "ImageObject",
    url: hero.url,
    width: hero.width,
    height: hero.height,
  };
  post.mainEntityOfPage = { "@type": "WebPage", "@id": post.url };
  post.publisher = { "@id": `${SITE_URL}/#organization` };
  if (post.author?.name === "Christian Findlay") post.author.url = AUTHOR_URL;
  if (post.datePublished) post.dateModified = modified || post.datePublished;
}

// The sections a page sits in, outermost first: the theme's breadcrumb knows
// only Home and the page, so every page below one of these gains its trail.
const SECTIONS = [
  ["/blog/", "Blog"],
  ["/docs/", "Documentation"],
  ["/docs/tutorials/", "Tutorials"],
  ["/spec/", "Specification"],
];

function enrichBreadcrumb(graph, url) {
  const items = graph.find((item) => item["@type"] === "BreadcrumbList")?.itemListElement;
  if (!items || items.length !== 2) return;
  const trail = SECTIONS.filter(([path]) => url !== path && url.startsWith(path)).map(([path, name]) => ({
    "@type": "ListItem",
    name,
    item: `${SITE_URL}${path}`,
  }));
  items.splice(1, 0, ...trail);
  items.forEach((item, index) => {
    item.position = index + 1;
  });
}

function enrichBlogOrganization(graph) {
  const website = graph.find((item) => item["@type"] === "WebSite");
  const organization = graph.find((item) => item["@type"] === "Organization");
  if (!organization) return;
  organization.alternateName = "Osprey";
  if (website?.description) organization.description = website.description;
  if (website) website.publisher = { "@id": organization["@id"] };
}

// Rewrites the theme's JSON-LD graph in place with `edit(graph)`; an edit that
// returns false leaves the page's markup untouched.
function rewriteStructuredData(html, edit) {
  const pattern = /<script type="application\/ld\+json">([\s\S]*?)<\/script>/;
  return html.replace(pattern, (element, rawJson) => {
    const data = JSON.parse(rawJson, (_key, value) =>
      typeof value === "string" ? decodeEntities(value) : value
    );
    if (!data["@graph"] || edit(data["@graph"]) === false) return element;
    const json = JSON.stringify(data, null, 2).replace(/</g, "\\u003c");
    return `<script type="application/ld+json">\n${json}\n  </script>`;
  });
}

function updateBlogStructuredData(html, hero, modified) {
  return rewriteStructuredData(html, (graph) => {
    const post = graph.find((item) => item["@type"] === "BlogPosting");
    if (!post) return false;
    enrichBlogPost(post, hero, modified);
    enrichBlogOrganization(graph);
    return true;
  });
}

export default function (eleventyConfig) {
  // Eleventy treats .gitignore entries as build ignores. That is wrong here:
  // the spec pages and the vendored mermaid runtime are GENERATED into src/
  // on every build and deliberately gitignored, and honouring .gitignore would
  // drop them from the site. Ignores come from .eleventyignore instead.
  eleventyConfig.setUseGitIgnore(false);

  eleventyConfig.addPlugin(techdoc, {
    site: {
      name: "Osprey",
      url: SITE_URL,
      description:
        "Uncompromising: safe, elegant and fast, with no trade between them. Osprey already runs real apps on Mac, Windows, iPhone and Android, and AI on the GPU.",
    },
    // Keep the existing blog index + docs pages; only adopt the theme's shell,
    // SEO and generated sitemap/robots/feed/llms.txt. (New designs land later.)
    features: { blog: false, docs: false, darkMode: true, i18n: false },
    i18n: { defaultLanguage: "en", languages: ["en"] },
  });

  // Keep the dependency's shell, but use one site-owned menu controller.
  eleventyConfig.addFilter("navIcon", navIcon);
  eleventyConfig.addFilter("currentDoc", currentDoc);
  eleventyConfig.addTransform("site-navigation", function (content, outputPath) {
    if (!outputPath?.endsWith(".html")) return content;
    return renderNavigation(content, this.page.url)
      .replace('aria-label="Toggle menu"', 'aria-label="Open menu" aria-expanded="false" aria-controls="site-navigation"')
      .replace('src="/techdoc/js/main.js"', 'src="/js/main.js"');
  });

  // Register the Osprey grammar so the theme's bundled syntaxhighlight (and the
  // transform below) can colour `.osp` snippets.
  ensureOsprey();

  // The syntaxhighlight plugin passes ```text fences through unescaped, so a
  // generic such as `List<T>` or a placeholder such as `<name>` became an HTML
  // tag and vanished. Its output is the raw source, so escaping it is exact.
  eleventyConfig.addTransform("text-fence-escape", function (content, outputPath) {
    if (!outputPath?.endsWith(".html")) return content;
    return content.replace(
      /(<pre class="language-text"><code class="language-text">)([\s\S]*?)(<\/code><\/pre>)/g,
      (_, open, code, close) => open + code.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;") + close
    );
  });

  // Highlight raw `<pre class="language-osprey">` / `language-osprey-ml` blocks
  // that ship as literal HTML in the marketing pages (not processed by the
  // markdown highlighter). Both flavors share the transform; the fence language
  // selects the grammar and the flavor badge (see FLAVOR_LABEL / addFlavorBadge).
  // An authored block keeps its own attributes (the hero's id, flavor and
  // `hidden`); one that already has `data-language` is highlighted already.
  eleventyConfig.addTransform("osprey-highlight", function (content, outputPath) {
    if (!outputPath || !outputPath.endsWith(".html")) return content;
    ensureOsprey();
    return content.replace(
      /(class="language-|data-language=")(ospml|osp)(?=")/g,
      (_, prefix, flavor) => prefix + (flavor === "ospml" ? "osprey-ml" : "osprey")
    ).replace(
      /<pre([^>]*)><code class="language-(osprey(?:-ml)?|python)">([\s\S]*?)<\/code><\/pre>/g,
      (block, attributes, lang, code) => {
        if (attributes.includes("data-language")) return block;
        // Strip Prism's token spans while `<` is still escaped as `&lt;`.
        // Decoding first makes generic types such as `Result<string, string>`
        // look like HTML tags and silently removes their opening type argument.
        const decoded = decodeEntities(stripTags(code)).trim();
        const html = Prism.highlight(decoded, Prism.languages[lang], lang);
        return `<pre${attributes} tabindex="0" data-language="${lang}"><code class="language-${lang}">${html}</code></pre>`;
      }
    );
  });

  // Flavor badge — the single place that makes "which flavor is this code?"
  // unambiguous on EVERY Osprey code block across docs, specs, blog, and
  // marketing pages. The theme's markdown highlighter and the transform above
  // both emit `data-language="osprey"` or `"osprey-ml"`; this rewrites that
  // attribute to a human-readable flavor label and adds `data-flavor` for CSS.
  // Default flavor (.osp) is the explicit label — never a silent, unmarked block.
  const FLAVOR_LABEL = { osprey: "Osprey · Default", "osprey-ml": "Osprey · ML" };
  const FLAVOR_KEY = { osprey: "default", "osprey-ml": "ml" };
  eleventyConfig.addTransform("osprey-flavor-badge", function (content, outputPath) {
    if (!outputPath || !outputPath.endsWith(".html")) return content;
    return content.replace(
      /<pre ((?:[^>]*?\s)?)data-language="(osprey(?:-ml)?)"/g,
      (_m, pre, lang) =>
        `<pre ${pre}data-language="${FLAVOR_LABEL[lang]}" data-flavor="${FLAVOR_KEY[lang]}"`
    );
  });

  // Diagrams. Prose across docs, specs and blog uses exactly two diagram
  // languages — never ASCII art, which is unreadable to screen readers, breaks
  // on reflow, and cannot be restyled for dark mode:
  //   ```mermaid      — flow, sequence, state, architecture (client-rendered)
  //   ```typediagram  — data types: records and tagged unions (SSR'd to SVG)
  // Prism knows neither language, so the markdown highlighter emits a plain
  // escaped <pre class="language-…"> for both, which these transforms claim.
  const DIAGRAM_FENCE = (lang) =>
    new RegExp(
      `<pre class="language-${lang}"[^>]*><code class="language-${lang}">([\\s\\S]*?)</code></pre>`,
      "gi"
    );

  // Mermaid keeps its source as text for the client to render. Prism DOES have
  // a mermaid grammar, so the highlighter wraps the source in `<span class=
  // "token …">`; those must go, or the diagram source mermaid reads is markup
  // rather than a diagram. Entities stay escaped — diagrams.js reads
  // `textContent`, which the browser has already decoded.
  const DIAGRAM_SCRIPT = `<script type="module" src="/js/diagrams.js"></script>`;
  eleventyConfig.addTransform("mermaid-render", function (content, outputPath) {
    if (!outputPath || !outputPath.endsWith(".html")) return content;
    if (!content.includes('class="language-mermaid"')) return content;
    const rendered = content.replace(
      DIAGRAM_FENCE("mermaid"),
      (_m, source) => `<figure class="diagram"><pre class="mermaid">${stripTags(source)}</pre></figure>`
    );
    return rendered.replace("</body>", `${DIAGRAM_SCRIPT}</body>`);
  });

  // typeDiagram renders at BUILD time to inline SVG — zero client JavaScript,
  // and a diagram that fails to parse fails the build rather than shipping an
  // empty box. Entities are decoded first because the DSL uses `<` and `>` for
  // generics (`List<Role>`), which the highlighter escaped. The `dark` theme is
  // fixed, not detected: this site renders dark-only (`.theme-toggle` is
  // hidden), and the SVG is baked at build time so it cannot follow a toggle.
  eleventyConfig.addTransform("typediagram-render", async function (content, outputPath) {
    if (!outputPath || !outputPath.endsWith(".html")) return content;
    if (!/class="language-typediagram"/i.test(content)) return content;

    const sources = [...content.matchAll(DIAGRAM_FENCE("typediagram"))];
    const svgs = [];
    for (const [, source] of sources) {
      const result = await renderTypeDiagram(decodeEntities(source), { theme: "dark" });
      if (!result.ok) {
        const detail = result.error.map((d) => d.message).join("; ");
        throw new Error(`typeDiagram block in ${outputPath} failed to render: ${detail}`);
      }
      svgs.push(result.value);
    }

    let index = 0;
    return content.replace(
      DIAGRAM_FENCE("typediagram"),
      () => `<figure class="diagram diagram-type">${svgs[index++]}</figure>`
    );
  });

  // The theme's virtual robots template blocks /assets/, which prevents search
  // crawlers from fetching page CSS, blog images and the tutorial videos. Keep
  // the generated file, but remove that one directive so crawlers can render
  // pages like users do, and list the video sitemap beside the main one.
  eleventyConfig.addTransform("robots-allow-rendering-assets", function (content, outputPath) {
    if (!outputPath || !outputPath.endsWith("robots.txt")) return content;
    const sitemap = `Sitemap: ${SITE_URL}/sitemap.xml\n`;
    return content
      .replace("Disallow: /assets/\n", "")
      .replace(sitemap, `${sitemap}Sitemap: ${SITE_URL}/video-sitemap.xml\n`);
  });

  // Video tutorials: player, transcript, VideoObject markup and social tags.
  videos(eleventyConfig, { url: SITE_URL, author: "Christian Findlay", authorUrl: AUTHOR_URL });

  // Blog posts use their own editorial artwork in search and social previews.
  // The virtual theme only knows the site-wide default image, so enrich its
  // rendered metadata here without copying or patching the dependency layout.
  eleventyConfig.addTransform("blog-metadata", function (content, outputPath) {
    if (!outputPath || !outputPath.endsWith(".html")) return content;
    if (!content.includes('"@type": "BlogPosting"')) return content;
    const hero = extractHeroMetadata(content);
    if (!hero) return content;
    const modified = content.match(/\bdata-date-modified="([^"]+)"/)?.[1];
    return updateBlogStructuredData(updateBlogSocialCards(content, hero, modified), hero, modified);
  });

  // Breadcrumbs that follow the site's sections (SECTIONS), on every page.
  eleventyConfig.addTransform("breadcrumbs", function (content, outputPath) {
    if (!outputPath || !outputPath.endsWith(".html")) return content;
    return rewriteStructuredData(content, (graph) => enrichBreadcrumb(graph, this.page.url));
  });

  // Google Analytics (gtag.js) — injected into every generated HTML page's
  // <head> so it loads site-wide regardless of which layout a page uses. The
  // theme's base.njk ships from node_modules, so a transform (not a template
  // edit) is the change that survives `npm install`. Guarded to inject once.
  const GA_MEASUREMENT_ID = "G-W13F2GMGB6";
  const GA_SNIPPET = `<!-- Google tag (gtag.js) -->
<script async src="https://www.googletagmanager.com/gtag/js?id=${GA_MEASUREMENT_ID}"></script>
<script>
  window.dataLayer = window.dataLayer || [];
  function gtag(){dataLayer.push(arguments);}
  gtag('js', new Date());
  gtag('config', '${GA_MEASUREMENT_ID}');
</script>
`;
  eleventyConfig.addTransform("google-analytics", function (content, outputPath) {
    if (!outputPath || !outputPath.endsWith(".html")) return content;
    if (content.includes(GA_MEASUREMENT_ID)) return content;
    return content.replace("</head>", `${GA_SNIPPET}</head>`);
  });

  // Playground embed shortcode (used by docs/blog markdown).
  eleventyConfig.addPairedShortcode("interactive", function (content, title = "") {
    const encoded = encodeURIComponent(content.trim());
    return `<div class="interactive-example">${
      title ? `<div class="example-title">${title}</div>` : ""
    }<div class="playground-embed"><iframe src="/playground/#${encoded}" loading="lazy" allow="clipboard-write" title="${
      title || "Interactive Osprey Example"
    }"></iframe></div></div>`;
  });

  // Osprey's own CSS, JS and the Monaco-based playground ship as static assets.
  eleventyConfig.addPassthroughCopy("src/assets");
  eleventyConfig.addPassthroughCopy("src/css");
  eleventyConfig.addPassthroughCopy("src/js");
  // Browsers ask for /favicon.ico whatever the page links.
  eleventyConfig.addPassthroughCopy("src/favicon.ico");
  eleventyConfig.addPassthroughCopy("src/playground");
  copyBrowserLibraries(eleventyConfig);
  // Publish WebAssembly demo assets for the native /wasm/ page. The deploy
  // pipeline runs `make -C src/toolchain/website wasm-site` first so generated binaries land here.
  eleventyConfig.addPassthroughCopy({
    "../../osprey/examples/wasm/build/studio.osp.wasm": "wasm/build/studio.osp.wasm",
  });
  eleventyConfig.addPassthroughCopy({
    "../../osprey/examples/wasm/build/studio.ospml.wasm": "wasm/build/studio.ospml.wasm",
  });
  eleventyConfig.addPassthroughCopy({ "../../osprey/examples/wasm/wasi-shim.mjs": "wasm/wasi-shim.mjs" });
  eleventyConfig.addPassthroughCopy({ "../../osprey/examples/wasm/studio.osp": "wasm/studio.osp" });
  eleventyConfig.addPassthroughCopy({ "../../osprey/examples/wasm/studio.ospml": "wasm/studio.ospml" });

  // [WEBSITE-ASSET-VERSIONS]: hash every local CSS/JS URL once the site is written.
  eleventyConfig.on("eleventy.after", ({ directories }) => versionAssets(directories.output));
  eleventyConfig.addWatchTarget("src/css/");
  eleventyConfig.addWatchTarget("src/js/");
  eleventyConfig.addWatchTarget("../../osprey/examples/wasm/");

  // Map the site's existing layout names onto the theme's base layout. Existing
  // pages declare `layout: page`, `layout: page.njk` or `layout: base.njk`; the
  // theme ships `layouts/base.njk`. Aliasing avoids touching every page.
  eleventyConfig.addLayoutAlias("base", "layouts/base.njk");
  eleventyConfig.addLayoutAlias("base.njk", "layouts/base.njk");
  // Long-form pages (docs, spec, blog posts, status) share ONE prose design.
  eleventyConfig.addLayoutAlias("page", "layouts/prose.njk");
  eleventyConfig.addLayoutAlias("page.njk", "layouts/prose.njk");

  // Keep the custom indexes while exposing the conventional collection names
  // consumed by the theme's feed and llms.txt templates.
  const posts = (api) =>
    api
      .getFilteredByGlob("src/blog/**/*.md")
      .filter((p) => !p.inputPath.includes("/index."))
      .sort((a, b) => b.date - a.date);
  eleventyConfig.addCollection("blog", posts);
  eleventyConfig.addCollection("posts", posts);
  eleventyConfig.addCollection("docs", (api) =>
    api.getFilteredByGlob("src/docs/**/*.md").filter((p) => p.data.title && p.url)
  );

  // Date filters the blog listing uses (the theme exposes dateFormat/isoDate).
  eleventyConfig.addFilter("readableDate", (d) =>
    DateTime.fromJSDate(d, { zone: "utc" }).toFormat("dd LLL yyyy")
  );
  eleventyConfig.addFilter("htmlDateString", (d) =>
    DateTime.fromJSDate(d, { zone: "utc" }).toFormat("yyyy-LL-dd")
  );

  return {
    dir: { input: "src", output: "_site", data: "_data" },
    markdownTemplateEngine: "njk",
    htmlTemplateEngine: "njk",
  };
}
