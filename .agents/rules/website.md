---
trigger: glob
description: "Website docs and blog"
globs: "src/toolchain/website/**"
paths:
  - "src/toolchain/website/**"
---

# Website

Read [docs.md](docs.md) too. ❌ = never, do not. 🗑 = delete. → = then.

🎯 Facts match the latest release: check against code and `osprey --help`, ❌ memory. Unshipped → mark `🚧 not released yet`  
🧪 Examples use current syntax, run on the released compiler in each flavor shown, and print the output shown  
🚪 Every playground example has its entry point (`main`, Clojure `-main`) in the code on show, in every flavor, ❌ in a hidden file ([PLAYGROUND-ENTRY-POINT])  
✂ Keep docs tight: 🗑 fluff, repetition, hedges, stale pages on sight  
🔍 Before writing a page, use Playwright on [Google Trends](https://trends.google.com/trends/explore) to compare its topic's terms. Put the winners people really search for in title, H1, description, first paragraph and URL of new pages. ❌ Keyword stuffing  
🤐 ❌ Mention Google Trends, search volume, keywords or SEO in any page or post  
🖼 Blog: ≥ 1 image or video per 400 words, each beside the text it shows, with `alt` and caption (Google sets no number; `blog-seo.spec.js` holds ours). Real, current screenshots, ❌ filler  
↪ Page deleted, moved or renamed → same commit adds its old URL to [`redirects.json`](../../src/toolchain/website/src/_data/redirects.json), straight to the closest live page, ❌ chains, and fixes links to it ([WEBSITE-REDIRECTS])  
🕰 Find missing redirects in full git history. ❌ In a shallow clone (`git rev-parse --is-shallow-repository`), which shows none: use `git clone --bare --filter=blob:limit=30k`. There, `git log --no-renames --diff-filter=D --name-only --format= -- '*website/src/*.md' '*website/src/*.njk' '*website/src/*.html' | sort -u`, with each page's old `permalink`. Generated pages: compare the live `sitemap.xml` with the new build. Each URL that was live must still load or redirect  
🔗 Claims, benchmarks and comparisons link to their source. ❌ Invented numbers or quotes  
🏷 Every page: unique title and description, canonical URL, social image. Posts: author, real publish date; update date only after a real change  
📱 Works on phone and desktop, light and dark, by keyboard: ❌ console errors, broken links, sideways scroll  
🏭 ❌ Commit generated pages (`website/src/spec/*.md`, `assets/vendor/`): edit `docs/specs/`  
🎨 CSS ≤ 1.8k LOC, `prose` classes, ❌ Tailwind. Content hash in local CSS/JS URLs ([WEBSITE-ASSET-VERSIONS])  
🔁 Run [`/website-audit`](../skills/website-audit/SKILL.md) after each batch of website work and before each release. Fix what it finds
