// Build-time release list. Eleventy awaits this default-exported async function
// and exposes the result as the global `releases` data. It pulls published
// releases from the GitHub Releases API so the status page always reflects the
// real, shipped versions without anyone hand-editing markdown.
//
// A local offline build still renders with an empty list and a warning. In CI
// (`CI` set) a failed fetch fails the build: a deployed releases page must never
// be silently empty. CI passes GITHUB_TOKEN for the API's higher rate limit.

const REPO = "Nimblesite/osprey";
const API = `https://api.github.com/repos/${REPO}/releases?per_page=100`;

const headers = {
  "User-Agent": "osprey-website-build",
  Accept: "application/vnd.github+json",
};
if (process.env.GITHUB_TOKEN) {
  headers.Authorization = `Bearer ${process.env.GITHUB_TOKEN}`;
}

// One line of GitHub's generated notes, `* <title> by @<login> in <pull url>`, as the
// change it names: its title without spec IDs or a leading version, and its pull request.
const CHANGE = /^\* (.+?) by @\S+ in (https:\/\/\S+)$/;
const SPEC_IDS = /\s*\[[A-Z0-9-]+\]/g;
const VERSION_LEAD = /^(Release )?v\d+\.\d+\.\d+( batch)?: /;

const toChange = (line) => {
  const match = CHANGE.exec(line.trim());
  if (!match) return null;
  const title = match[1].replace(SPEC_IDS, "").replace(VERSION_LEAD, "");
  return { title: title.charAt(0).toUpperCase() + title.slice(1), url: match[2] };
};

// Every change a release's notes list, in their order ([WEBSITE-RELEASES]).
const changes = (body) => (body || "").split("\n").map(toChange).filter(Boolean);

const toDate = (iso) =>
  new Date(iso).toLocaleDateString("en-US", {
    year: "numeric",
    month: "short",
    day: "numeric",
    timeZone: "UTC",
  });

export default async function () {
  try {
    const res = await fetch(API, { headers });
    if (!res.ok) throw new Error(`GitHub API ${res.status} ${res.statusText}`);
    const raw = await res.json();

    const list = raw
      .filter((r) => !r.draft)
      .sort((a, b) => new Date(b.published_at) - new Date(a.published_at))
      .map((r) => ({
        tag: r.tag_name,
        name: r.name || r.tag_name,
        date: toDate(r.published_at),
        prerelease: r.prerelease,
        url: r.html_url,
        changes: changes(r.body),
      }));

    console.log(`[releases] fetched ${list.length} releases from ${REPO}`);
    return { latest: list[0] || null, list };
  } catch (err) {
    if (process.env.CI) throw new Error(`[releases] could not fetch releases: ${err.message}`);
    console.warn(`[releases] could not fetch releases: ${err.message}`);
    return { latest: null, list: [] };
  }
}
