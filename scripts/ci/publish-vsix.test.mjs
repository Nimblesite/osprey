// Every platform VSIX reaches its store, and one store timeout does not fail the
// release: v0.42.1's Marketplace job died on a single `Request timeout`.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const SCRIPT = fileURLToPath(new URL('./publish-vsix.sh', import.meta.url));
const PLATFORMS = ['darwin-arm64', 'linux-x64', 'win32-x64'];

/** Publishes `platforms` through a store whose first `failures` uploads time out. */
function publish({ failures = 0, tag = 'v9.8.7', platforms = PLATFORMS } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'osprey-publish-vsix-'));
  try {
    for (const platform of platforms) {
      fs.mkdirSync(path.join(dir, 'artifacts', `osprey-vsix-${platform}`), { recursive: true });
      fs.writeFileSync(path.join(dir, 'artifacts', `osprey-vsix-${platform}`, `osprey ${platform}.vsix`), '');
    }
    const calls = path.join(dir, 'calls');
    fs.writeFileSync(calls, '');
    const store = path.join(dir, 'store');
    fs.writeFileSync(store, `#!/usr/bin/env bash
echo "$*" >> "${calls}"
[ "$(wc -l < "${calls}")" -gt ${failures} ] || { echo "Request timeout" >&2; exit 1; }
`, { mode: 0o755 });
    const env = { ...process.env, GITHUB_REF_NAME: tag, PUBLISH_RETRY_SECONDS: '0' };
    const run = spawnSync('bash', [SCRIPT, 'The Store', store], { cwd: dir, env, encoding: 'utf8', timeout: 30_000 });
    return { status: run.status, out: run.stdout + run.stderr, calls: fs.readFileSync(calls, 'utf8').trim().split('\n').filter(Boolean) };
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

const upload = (platform, flag = '') => `publish --skip-duplicate ${flag}--packagePath artifacts/osprey-vsix-${platform}/osprey ${platform}.vsix`;

test('each platform is uploaded once, and only a prerelease tag is flagged', () => {
  for (const [tag, flag] of [['v9.8.7', ''], ['v9.8.7-rc.1', '--pre-release ']]) {
    const { status, out, calls } = publish({ tag });
    assert.equal(status, 0, out);
    assert.deepEqual(calls, PLATFORMS.map((platform) => upload(platform, flag)));
    assert.match(out, /Published 3 VSIX\(es\) to The Store/);
  }
});

test('a timed-out upload is retried, then the other platforms still go out', () => {
  for (const failures of [1, 2]) {
    const { status, out, calls } = publish({ failures });
    assert.equal(status, 0, out);
    assert.deepEqual(calls, [...Array(failures).fill(upload('darwin-arm64')), ...PLATFORMS.map((platform) => upload(platform))]);
    assert.equal(out.match(/::warning/g).length, failures, out);
  }
});

test('a store that keeps refusing, or no VSIX at all, fails the job', () => {
  const refused = publish({ failures: 99 });
  assert.equal(refused.status, 1, refused.out);
  assert.equal(refused.calls.length, 3, 'three attempts, and no later platform hides the failure');
  assert.match(refused.out, /::error.*The Store refused .*darwin-arm64/);
  const empty = publish({ platforms: [] });
  assert.equal(empty.status, 1, empty.out);
  assert.match(empty.out, /::error.*no VSIX/);
});
