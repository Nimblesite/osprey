// [CI-SPEC-LINKS] Every link from one specification to another names a file that exists and a heading
// that file has. The website's own test clicks the same links after a 30-minute build; this reads them
// in a second: node scripts/ci/spec-links.mjs [folder].
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const LINK = /\]\((?![a-z][\w+.-]*:|\/)([^)\s]*)\)/gi;
const HEADING = /^#{1,6}\s+(.+?)\s*#*$/;
const HTML_ID = /<[a-z]+\s[^>]*\b(?:id|name)="([^"]+)"/gi;

/** The anchor that GitHub and the website give a heading. */
export const anchorOf = (heading) =>
  heading.replace(/\]\([^)]*\)/g, "]").toLowerCase().replace(/[^\p{L}\p{M}\p{N}\p{Pc}\- ]/gu, "").replace(/ /g, "-");

/** The text without its fenced code, line for line. */
function prose(text) {
  let fence = "";
  return text.split("\n").map((line) => {
    const mark = line.match(/^\s*(`{3,}|~{3,})/)?.[1] ?? "";
    if (fence) {
      if (mark.startsWith(fence)) fence = "";
      return "";
    }
    fence = mark;
    return mark ? "" : line;
  });
}

/** Every anchor of one page: a heading written twice gets `-1` the second time. */
export function anchorsOf(text) {
  const seen = new Map();
  const lines = prose(text);
  const headings = lines.flatMap((line) => line.match(HEADING)?.[1] ?? []).map((heading) => {
    const anchor = anchorOf(heading);
    const times = seen.get(anchor) ?? 0;
    seen.set(anchor, times + 1);
    return times ? `${anchor}-${times}` : anchor;
  });
  return new Set([...headings, ...[...lines.join("\n").matchAll(HTML_ID)].map((found) => found[1])]);
}

const pagesIn = (folder) =>
  fs.readdirSync(folder, { recursive: true }).map((name) => path.join(folder, name)).filter((name) => name.endsWith(".md")).sort();

/** One line for each link that goes nowhere. */
export function brokenLinks(folder) {
  const anchors = new Map();
  const known = (file) => anchors.get(file) ?? anchors.set(file, anchorsOf(fs.readFileSync(file, "utf8"))).get(file);
  return pagesIn(folder).flatMap((page) => prose(fs.readFileSync(page, "utf8")).flatMap((line, index) =>
    [...line.replace(/`[^`]*`/g, (code) => " ".repeat(code.length)).matchAll(LINK)].flatMap(([, link]) => {
      const [local, anchor = ""] = link.split("#");
      const target = local ? path.resolve(path.dirname(page), decodeURIComponent(local)) : path.resolve(page);
      const where = `${page}:${index + 1}: ${link}`;
      if (!fs.existsSync(target)) return [`${where}: no such file`];
      return anchor && target.endsWith(".md") && !known(target).has(decodeURIComponent(anchor)) ? [`${where}: no such heading`] : [];
    })));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const folder = process.argv[2] ?? "docs/specs";
  const broken = brokenLinks(folder);
  for (const line of broken) console.log(line);
  console.log(`${pagesIn(folder).length} pages, ${broken.length} broken links`);
  process.exitCode = broken.length ? 1 : 0;
}
