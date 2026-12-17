// A package publishes exactly when its live release is not this checkout's source
// [PACKAGE-PUBLISH-ON-CHANGE]. v0.42.1 tried to publish six packages the registry
// already served unchanged, because one failed run hid every earlier publish in it.
import assert from 'node:assert/strict';
import { execFile, execFileSync } from 'node:child_process';
import fs from 'node:fs';
import http from 'node:http';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { promisify } from 'node:util';

import { difference, packageKey } from './package-source.mjs';

const SCRIPT = fileURLToPath(new URL('./package-source.mjs', import.meta.url));
const MATH = fileURLToPath(new URL('../../src/osprey/packages/math/', import.meta.url));
const PUBLISHED = execFileSync('git', ['ls-files', '-z', 'src', 'osprey.toml', 'LICENSE', 'NOTICE.md', 'README.md'], { cwd: MATH, encoding: 'utf8' })
  .split('\0').filter(Boolean).map((path) => ({ path, text: fs.readFileSync(`${MATH}${path}`, 'utf8') }));

/** The verdict on `math` against a registry serving `releases`, newest source `files`. */
async function verdict({ releases = [{ epoch: 1, ordinal: 2, digest: 'old' }, { epoch: 1, ordinal: 10, digest: 'new' }], files = PUBLISHED, status = 200, failFirst = 0 } = {}) {
  const asked = [];
  let transientLeft = failFirst;
  const server = http.createServer((request, reply) => {
    asked.push(request.url);
    if (transientLeft > 0) {
      transientLeft -= 1;
      reply.writeHead(503).end('service unavailable');
      return;
    }
    const body = { '/packages/@osprey/math': { releases }, '/releases/new/source': { files } }[request.url];
    reply.writeHead(body ? status : 404).end(JSON.stringify(body ?? {}));
  });
  await new Promise((ready) => server.listen(0, '127.0.0.1', ready));
  const env = { ...process.env, OSPREY_REGISTRY_API: `http://127.0.0.1:${server.address().port}`, OSPREY_REGISTRY_RETRY_MS: '10' };
  try {
    const { stdout } = await promisify(execFile)(process.execPath, [SCRIPT, 'math'], { env });
    return { out: stdout.trim(), asked };
  } catch (error) {
    return { out: error.stdout.trim(), failed: error.stderr, asked };
  } finally {
    server.close();
  }
}

test('a package whose newest live release is this source is live, whatever run published it', async () => {
  assert.ok(PUBLISHED.length > 3);
  const { out, asked } = await verdict();
  assert.equal(out, 'live e1.r10', 'ordinals compare as numbers');
  assert.deepEqual(asked, ['/packages/@osprey/math', '/releases/new/source']);
});

test('a changed, missing or added published file publishes, and so does a package never released', async () => {
  const [first, ...rest] = PUBLISHED;
  assert.equal((await verdict({ files: [{ ...first, text: `${first.text} ` }, ...rest] })).out, `changed ${first.path} changed`);
  assert.equal((await verdict({ files: rest })).out, `changed ${first.path} is new`);
  assert.equal((await verdict({ files: [...PUBLISHED, { path: 'src/gone.osp', text: '' }] })).out, 'changed src/gone.osp was removed');
  assert.equal((await verdict({ releases: [] })).out, 'changed no release is live');
});

test('a transient 503 recovers on retry without failing the release plan', async () => {
  const { out, asked } = await verdict({ failFirst: 2 });
  assert.equal(out, 'live e1.r10');
  assert.deepEqual(asked, ['/packages/@osprey/math', '/packages/@osprey/math', '/packages/@osprey/math', '/releases/new/source']);
});

test('a registry that cannot answer fails the plan instead of guessing', async () => {
  for (const broken of [{ status: 500 }, { releases: [{ epoch: 2, ordinal: 1, digest: 'unserved' }] }]) {
    const { out, failed } = await verdict(broken);
    assert.equal(out, '');
    assert.match(failed, /answered 500|does not serve its source/);
  }
});

test('tests and tools the registry never receives do not count; new sources and licences do', () => {
  const local = (names) => new Map(names.map((name) => [name, Buffer.from(name)]));
  const released = ['osprey.toml', 'src/a.osp'].map((path) => ({ path, text: path }));
  const base = ['osprey.toml', 'src/a.osp'];
  for (const name of ['tests/main.osp', 'oracle/a.cpython', '.gitignore']) assert.equal(difference(local([...base, name]), released), undefined, name);
  for (const name of ['src/b.osp', 'src/deep/c.osp', 'NOTICE.md', 'LICENSE', 'README.md']) assert.equal(difference(local([...base, name]), released), `${name} is new`);
  assert.equal(difference(new Map([['a.bin', Buffer.from([0, 255])]]), [{ path: 'a.bin', base64: 'AP8=' }]), undefined);
});

test('the key is the [package] name, not the [project] one', () => {
  assert.equal(packageKey('[project]\nname = "math"\n\n[package]\nlicense = "MIT"\nname = "@osprey/math"\n'), '@osprey/math');
  assert.equal(packageKey('[project]\nname = "math"\n'), undefined);
});
