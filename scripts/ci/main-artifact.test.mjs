// An artifact is taken only from a run of the repository's own main [CI-PAGES-ARTIFACT].
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { job } from './ci-workflow-text.mjs';

const SCRIPT = fileURLToPath(new URL('./main-artifact.sh', import.meta.url));

/** One listed artifact: a live one of main's unless `change` says otherwise. */
const artifact = (id, change = {}) => ({
  id,
  expired: false,
  created_at: `2026-12-0${id}T00:00:00Z`,
  ...change,
  workflow_run: { head_branch: 'main', repository_id: 7, head_repository_id: 7, ...change.workflow_run },
});

/** Runs the script against a `gh` that lists `artifacts` and serves each one's id as its zip. */
function fetched(artifacts, { listing = 0, download = 0 } = {}) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), 'osprey-main-artifact-'));
  try {
    const stub = (name, body) => fs.writeFileSync(path.join(dir, name), `#!/usr/bin/env bash\n${body}\n`, { mode: 0o755 });
    fs.writeFileSync(path.join(dir, 'list.json'), JSON.stringify({ artifacts }));
    stub('gh', `echo "$2" >> "${dir}/asked"
case "$2" in
  */zip) [ ${download} = 0 ] || exit 1; basename "$(dirname "$2")" ;;
  *) [ ${listing} = 0 ] || exit 1; cat "${dir}/list.json" ;;
esac`);
    stub('unzip', 'mkdir -p "$4" && cp "$2" "$4/library.txt"');
    const env = { ...process.env, PATH: `${dir}:${process.env.PATH}`, GITHUB_REPOSITORY: 'o/r' };
    const run = spawnSync('bash', [SCRIPT, 'lib-abc', path.join(dir, 'out')], { env, encoding: 'utf8', timeout: 30_000 });
    const unpacked = path.join(dir, 'out/library.txt');
    return {
      ...run,
      took: fs.existsSync(unpacked) ? fs.readFileSync(unpacked, 'utf8').trim() : null,
      asked: fs.readFileSync(path.join(dir, 'asked'), 'utf8').trim().split('\n'),
    };
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

test('the newest live artifact of main is unpacked, whatever order the listing has', () => {
  for (const order of [[1, 3, 2], [3, 2, 1], [2, 1, 3]]) {
    const { status, stdout, stderr, took, asked } = fetched(order.map((id) => artifact(id)));
    assert.deepEqual([status, stdout, took], [0, 'found=true\n', '3'], stderr);
    assert.deepEqual(asked, ['repos/o/r/actions/artifacts?per_page=100&name=lib-abc', 'repos/o/r/actions/artifacts/3/zip']);
  }
});

test('an expired artifact, another branch and a fork are never taken', () => {
  const refused = [
    artifact(4, { expired: true }),
    artifact(5, { workflow_run: { head_branch: 'feature' } }),
    artifact(6, { workflow_run: { head_repository_id: 8 } }),
  ];
  for (const listed of [[], ...refused.map((one) => [one]), refused]) {
    const { status, stdout, took, asked } = fetched(listed);
    assert.deepEqual([status, stdout, took, asked.length], [0, 'found=false\n', null, 1]);
  }
  assert.equal(fetched([...refused, artifact(2)]).took, '2');
});

test('a failed listing or download fails instead of passing for a missing artifact', () => {
  for (const failure of [{ listing: 1 }, { download: 1 }]) {
    const { status, stdout, took } = fetched([artifact(1)], failure);
    assert.notEqual(status, 0);
    assert.doesNotMatch(stdout, /found=/);
    assert.equal(took, null);
  }
});

// v0.52.1's website failed: its job built the Wasm runtime as 0.0.0-dev beside the released compiler, which refuses
// a runtime of another version. make takes the version of every runtime it builds from OSPREY_VERSION.
test('the website job builds its runtimes at the version of the released compiler', () => {
  const deploy = job('build-and-deploy', '.github/workflows/deploy-pages.yml');
  const [download, builds] = deploy.split('- name: Cache apt packages and WASI sysroot');
  assert.match(download, /^ +osprey-release scripts\/ci\/take-release\.py --run --quiet /m);
  const take = fs.readFileSync('scripts/ci/take-release.py', 'utf8');
  assert.match(take, /^printf 'OSPREY_VERSION=%s\\\\nOSPREY_PREBUILT=1\\\\n' "\$ver" >> "\$\{GITHUB_ENV:-\/dev\/null\}"$/m);
  assert.match(builds, /make -C src\/toolchain\/website wasm-site/);
  assert.doesNotMatch(builds, /OSPREY_VERSION/);
});

// v0.52.3's website failed: a new FerroUI left the lock of its browser host behind, and only the deploy built that host.
test('a pull request builds the FerroUI browser host with the steps of the website job', () => {
  const uses = /^ +uses: \.\/\.github\/actions\/ferroui-browser$/m;
  const deploy = job('build-and-deploy', '.github/workflows/deploy-pages.yml');
  assert.match(deploy, uses);
  // It checks out the tag, and an older one has no such action.
  const taken = deploy.search(/^ +run: git checkout "\$GITHUB_SHA" -- \.github\/actions scripts\/ci\/main-artifact\.sh$/m);
  assert.ok(taken > deploy.indexOf('uses: actions/checkout@') && taken < deploy.search(/^ +(- )?uses: \.\//m));
  const host = job('test-ferroui-browser', '.github/workflows/ci.yml');
  assert.match(host, uses);
  assert.match(host, /^ +if: \$\{\{ needs\.changes\.outputs\.code == 'true' \}\}$/m);
  assert.match(job('ci', '.github/workflows/ci.yml'), /^ +- test-ferroui-browser$/m);
  const action = fs.readFileSync('.github/actions/ferroui-browser/action.yml', 'utf8');
  const key = /hashFiles\((.*)\)/.exec(action)?.[1] ?? '';
  for (const input of ['scripts/ferroui-capi-version', 'scripts/make/ferroui-browser.mk', 'src/toolchain/ferroui-browser/**']) {
    assert.ok(key.includes(`'${input}'`), `a change of ${input} builds the host again`);
  }
  assert.match(action, /\|\| make ferroui-browser$/m);
});
