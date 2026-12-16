// The wait for published packages outlives a catalog that fails for a moment
// [PACKAGE-HOSTED-PUBLISH-CI]: the packages are already submitted by then.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const SCRIPT = fileURLToPath(new URL('./package-live.sh', import.meta.url));
const ROOT = fileURLToPath(new URL('../..', import.meta.url));
const KEYS = Array.from({ length: 9 }, (_, index) => `@osprey/p${index}`);
const BASE = JSON.stringify(Object.fromEntries(KEYS.map((key) => [key, 1_000_004])));

/** Runs the script against a catalog whose first `failures` reads of each package fail, then serve `ordinal`. */
function live(args, { failures = 0, ordinal = 5, minutes = '5' } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'osprey-package-live-'));
  try {
    fs.writeFileSync(path.join(dir, 'curl'), `#!/usr/bin/env bash
seen="${dir}/reads-$(basename "\${!#}")"
echo read >> "$seen"
[ "$(wc -l < "$seen")" -gt ${failures} ] || exit 22
echo '{"releases":[{"epoch":1,"ordinal":${ordinal}}]}'
`, { mode: 0o755 });
    const env = { ...process.env, PATH: `${dir}:${process.env.PATH}`, PACKAGE_LIVE_POLL_SECONDS: '0', PACKAGE_LIVE_MINUTES: minutes };
    const run = spawnSync('bash', [SCRIPT, ...args], { cwd: ROOT, env, encoding: 'utf8', timeout: 60_000 });
    const reads = fs.readdirSync(dir).filter((name) => name.startsWith('reads-'))
      .map((name) => fs.readFileSync(path.join(dir, name), 'utf8').trim().split('\n').length);
    return { ...run, reads };
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

test('a failed catalog read is asked again until every package is live', () => {
  for (const failures of [0, 1, 3]) {
    const { status, stdout, stderr, reads } = live(['wait', BASE], { failures });
    assert.equal(status, 0, stdout + stderr);
    assert.match(stdout, /^Every package is live: @osprey\/p0 .*@osprey\/p8$/m);
    assert.deepEqual([reads.length, Math.min(...reads)], [KEYS.length, failures + 1]);
    assert.equal(/asking again/.test(stdout), failures > 0, stdout);
  }
});

test('a package that never goes live fails by name, whether the catalog answers or not', () => {
  for (const options of [{ ordinal: 4 }, { failures: 1000 }]) {
    const { status, stdout, stderr } = live(['wait', BASE], { ...options, minutes: '0' });
    assert.equal(status, 1, stdout + stderr);
    assert.match(stdout, /::error title=Packages not deployed::/);
    for (const key of KEYS) assert.ok(stdout.includes(key), key);
  }
});

test('empty and exact-batch-size sets never hit set -u empty-array errors', () => {
  const empty = live(['wait', '{}']);
  assert.equal(empty.status, 0, empty.stdout + empty.stderr);
  const eightKeys = KEYS.slice(0, 8);
  const eightBase = JSON.stringify(Object.fromEntries(eightKeys.map((key) => [key, 1_000_004])));
  const batch = live(['wait', eightBase]);
  assert.equal(batch.status, 0, batch.stdout + batch.stderr);
  assert.equal(batch.reads.length, 8);
});

test('the baseline records each newest release and refuses to guess when the catalog fails', () => {
  const answered = live(['baseline', 'math']);
  assert.equal(answered.status, 0, answered.stderr);
  assert.deepEqual(JSON.parse(answered.stdout), { '@osprey/math': 1_000_005 });
  const failed = live(['baseline', 'math'], { failures: 1000 });
  assert.notEqual(failed.status, 0);
  assert.equal(failed.stdout, '');
});
