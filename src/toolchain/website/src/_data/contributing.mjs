// The /docs/contributing/ page is the repository's CONTRIBUTING.md, read at build time so the
// site never holds a second copy. Links to site docs become site URLs; every other relative
// link points at the file or folder on GitHub. A missing guide fails the build.
import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const GUIDE = fileURLToPath(new URL("../../../../../CONTRIBUTING.md", import.meta.url));
const BLOB = "https://github.com/Nimblesite/osprey/blob/main/";
const TREE = "https://github.com/Nimblesite/osprey/tree/main/";
const SITE_DOCS = /^src\/toolchain\/website\/src\/docs\/(.+)\.md$/;

const resolve = (target) => {
  if (/^(?:[a-z][\w+.-]*:|\/|#)/i.test(target)) return target;
  const page = target.match(SITE_DOCS);
  if (page) return `/docs/${page[1]}/`;
  return `${target.endsWith("/") ? TREE : BLOB}${target}`;
};

// Fenced blocks and inline code are kept verbatim; the title is the page's own.
export default () =>
  readFileSync(GUIDE, "utf8")
    .replace(/^# .+\n+/, "")
    .replace(/(```[\s\S]*?```|`[^`\n]*`)|\]\(([^)\s]+)\)/g, (match, code, target) => code ?? `](${resolve(target)})`);
