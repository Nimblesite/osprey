// The endpoint smoke passes when every channel serves the release and fails
// when one does not. v0.42.0 went red although the site listed it: `curl | grep -q`
// under pipefail fails once grep finds its match and stops reading.
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';

const SCRIPT = fileURLToPath(new URL('./release-smoke.sh', import.meta.url));
const COMMIT = '131deb21ada95321d610df79478af8ba919e62dc';
const VERSION = '9.8.7';
// Far past a pipe's 64 KiB, so a reader that stops early breaks the writer.
const PADDING = '<li>an older release</li>\n'.repeat(40_000);

const PLATFORMS = ['darwin-arm64', 'linux-x64', 'win32-x64'];

/** The Marketplace's answer for one version; only `validated` platforms can be installed. */
const marketplace = (validated = PLATFORMS, listed = PLATFORMS, version = VERSION) => JSON.stringify({ results: [{ extensions: [{
  versions: listed.map((targetPlatform) => ({ version, targetPlatform, flags: validated.includes(targetPlatform) ? 'validated' : 'none' })),
}] }] });

/** Runs the endpoint smoke against a `curl` that serves `channels` by URL. */
function smoke(channels) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'osprey-release-smoke-'));
  try {
    const serve = {
      marketplace: marketplace(),
      openvsx: '200',
      site: `<h2>v${VERSION}</h2>\n${PADDING}`,
      run: JSON.stringify({ programOutput: 'smoke 5\n' }),
      about: JSON.stringify({ compiler: `osprey ${VERSION}\ncommit ${COMMIT.slice(0, 8)}` }),
      ...channels,
    };
    for (const [name, body] of Object.entries(serve)) fs.writeFileSync(path.join(dir, name), body);
    fs.writeFileSync(path.join(dir, 'curl'), `#!/usr/bin/env bash
case "$*" in
  *marketplace.visualstudio.com*) exec cat "${dir}/marketplace" ;;
  *open-vsx.org*) exec cat "${dir}/openvsx" ;;
  *docs/releases/*) exec cat "${dir}/site" ;;
  *osprey.fly.dev/api/run*) exec cat "${dir}/run" ;;
  *osprey.fly.dev/api*) exec cat "${dir}/about" ;;
esac
exit 22
`, { mode: 0o755 });
    const env = { ...process.env, PATH: `${dir}:${process.env.PATH}`, SMOKE_PROPAGATION_MINUTES: '0' };
    const run = spawnSync('bash', [SCRIPT, 'endpoints', VERSION, COMMIT], { env, encoding: 'utf8', timeout: 60_000 });
    return { status: run.status, out: run.stdout + run.stderr };
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

test('a long releases page that lists the version passes, wherever the version stands', () => {
  for (const site of [`<h2>v${VERSION}</h2>\n${PADDING}`, `${PADDING}<h2>v${VERSION}</h2>\n`, `<h2>v${VERSION}</h2>`]) {
    const { status, out } = smoke({ site });
    assert.equal(status, 0, out);
    assert.equal(out.match(/^ok: /gm).length, 4, out);
    assert.match(out, /ok: https:\/\/www\.ospreylang\.dev\/docs\/releases\/ lists v9\.8\.7/);
  }
});

test('each channel that does not serve the release fails the smoke by name', () => {
  for (const [channels, named] of [
    [{ site: PADDING }, /::error.*docs\/releases\/ lists v9\.8\.7/],
    [{ site: `<h2>v${VERSION}1</h2>\n` }, /::error.*docs\/releases\/ lists v9\.8\.7/],
    [{ site: '<h2>v9x8x7</h2>\n' }, /::error.*docs\/releases\/ lists v9\.8\.7/],
    [{ site: '' }, /::error.*docs\/releases\/ lists v9\.8\.7/],
    [{ openvsx: '404' }, /::error.*Open VSX serves/],
    [{ marketplace: '{}' }, /::error.*Marketplace serves/],
    // v0.44.0 was listed for every platform and passed while only Windows could install it.
    [{ marketplace: marketplace(['win32-x64']) }, /::error.*Marketplace serves/],
    [{ marketplace: marketplace([]) }, /::error.*Marketplace serves/],
    [{ marketplace: marketplace(PLATFORMS, ['darwin-arm64', 'linux-x64']) }, /::error.*Marketplace serves/],
    [{ marketplace: marketplace(PLATFORMS, PLATFORMS, '9.8.6') }, /::error.*Marketplace serves/],
    [{ about: JSON.stringify({ compiler: 'osprey 9.8.6\ncommit 00000000' }) }, /::error.*fly\.dev runs osprey/],
    [{ run: JSON.stringify({ programOutput: 'smoke 4\n' }) }, /::error.*fly\.dev runs osprey/],
  ]) {
    const { status, out } = smoke(channels);
    assert.equal(status, 1, out);
    assert.match(out, named);
  }
});

test('endpoint checks run in parallel so independent channel waits overlap', () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'osprey-release-smoke-par-'));
  try {
    // Deterministic 4-way barrier: each channel marks itself started and waits
    // until all four channels have entered curl simultaneously. Serial execution
    // blocks on channel 1 and exits 99; parallel execution unblocks immediately.
    fs.writeFileSync(path.join(dir, 'curl'), `#!/usr/bin/env bash
barrier() {
  touch "${dir}/seen-$1"
  for _ in $(seq 1 200); do
    [ -f "${dir}/seen-marketplace" ] && [ -f "${dir}/seen-openvsx" ] && [ -f "${dir}/seen-site" ] && [ -f "${dir}/seen-fly" ] && return 0
    sleep 0.05
  done
  echo "barrier timeout waiting for all 4 channels (at $1)" >&2
  exit 99
}
case "$*" in
  *marketplace.visualstudio.com*) barrier marketplace && printf '%s' '${marketplace()}' ;;
  *open-vsx.org*) barrier openvsx && printf '200' ;;
  *docs/releases/*) barrier site && printf '<h2>v${VERSION}</h2>\\n' ;;
  *osprey.fly.dev/api/run*) printf '%s' '${JSON.stringify({ programOutput: 'smoke 5\n' })}' ;;
  *osprey.fly.dev/api*) barrier fly && printf '%s' '${JSON.stringify({ compiler: `osprey ${VERSION}\ncommit ${COMMIT.slice(0, 8)}` })}' ;;
  *) exit 22 ;;
esac
`, { mode: 0o755 });
    const env = { ...process.env, PATH: `${dir}:${process.env.PATH}`, SMOKE_PROPAGATION_MINUTES: '0', SMOKE_POLL_SECONDS: '1' };
    const run = spawnSync('bash', [SCRIPT, 'endpoints', VERSION, COMMIT], { env, encoding: 'utf8', timeout: 30_000 });
    assert.equal(run.status, 0, run.stdout + run.stderr);
    assert.equal((run.stdout + run.stderr).match(/^ok: /gm).length, 4);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
