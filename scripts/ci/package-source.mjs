// Is a package's newest live release already this checkout's source?
// [PACKAGE-PUBLISH-ON-CHANGE] The registry refuses a release whose source it already
// serves (`release.unchanged`), so the public catalog, not our own run history, says
// what needs publishing: a run that failed for one package says nothing about the rest.
//   node scripts/ci/package-source.mjs <dir>   prints `live <release>` or `changed <why>`
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('../../src/osprey/packages/', import.meta.url));
const API = process.env.OSPREY_REGISTRY_API ?? 'https://packages-api.ospreylang.dev/v1';
const TIMEOUT_MS = 30_000;
const RETRY_ATTEMPTS = 3;
const RETRY_DELAY_MS = Number(process.env.OSPREY_REGISTRY_RETRY_MS ?? 2000);
// Root files the registry always includes [PACKAGE-LICENSE-DISTRIBUTION].
const ALWAYS = /^(licen[cs]e|copying|notices?|authors|third_party_notices|readme)(\.(txt|md))?$/i;

/** The registry key: `name` in the manifest's [package] table. */
export function packageKey(manifest) {
  const table = manifest.split(/^(?=\[)/m).find((section) => /^\[package\]\s*$/m.test(section.split('\n', 1)[0]));
  return table?.match(/^name\s*=\s*"([^"]+)"/m)?.[1];
}

/** Why `local` (path → bytes) differs from the released `files`, or undefined when it does not. */
export function difference(local, files) {
  const released = new Map(files.map((file) => [file.path, Buffer.from(file.text ?? file.base64 ?? '', file.text === undefined ? 'base64' : 'utf8')]));
  for (const [name, bytes] of released) {
    if (!local.has(name)) return `${name} was removed`;
    if (!bytes.equals(local.get(name))) return `${name} changed`;
  }
  // A new file counts where the release already has files; a new asset changes osprey.toml too.
  const folders = new Set([...released.keys()].filter((name) => name.includes('/')).map((name) => name.split('/')[0]));
  for (const name of local.keys()) {
    const counts = name.includes('/') ? folders.has(name.split('/')[0]) : ALWAYS.test(name);
    if (counts && !released.has(name)) return `${name} is new`;
  }
  return undefined;
}

async function get(route) {
  let lastError;
  for (let attempt = 1; attempt <= RETRY_ATTEMPTS; attempt++) {
    try {
      const reply = await fetch(`${API}${route}`, { signal: AbortSignal.timeout(TIMEOUT_MS) });
      if (reply.status === 404) return undefined;
      if (reply.ok) return reply.json();
      lastError = new Error(`${API}${route} answered ${reply.status}`);
      if (reply.status < 500) throw lastError;
    } catch (error) {
      if (error === lastError) throw error;
      lastError = error;
    }
    if (attempt < RETRY_ATTEMPTS && RETRY_DELAY_MS > 0) {
      await new Promise((resolve) => setTimeout(resolve, RETRY_DELAY_MS * attempt));
    }
  }
  throw lastError;
}

async function verdict(dir) {
  const folder = path.join(ROOT, dir);
  const key = packageKey(fs.readFileSync(path.join(folder, 'osprey.toml'), 'utf8'));
  if (!key) throw new Error(`src/osprey/packages/${dir}/osprey.toml has no [package] name`);
  const releases = (await get(`/packages/${key}`))?.releases ?? [];
  if (releases.length === 0) return 'changed no release is live';
  const newest = releases.reduce((a, b) => (b.epoch - a.epoch || b.ordinal - a.ordinal) > 0 ? b : a);
  const source = await get(`/releases/${newest.digest}/source`);
  if (!source) throw new Error(`${key}: the catalog lists ${newest.digest} but does not serve its source`);
  const tracked = execFileSync('git', ['ls-files', '-z'], { cwd: folder, encoding: 'utf8' }).split('\0').filter(Boolean);
  const local = new Map(tracked.map((name) => [name, fs.readFileSync(path.join(folder, name))]));
  const why = difference(local, source.files);
  return why ? `changed ${why}` : `live e${newest.epoch}.r${newest.ordinal}`;
}

if (process.argv[1] === fileURLToPath(import.meta.url)) console.log(await verdict(process.argv[2]));
