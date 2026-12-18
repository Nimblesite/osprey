// [CI-EDITOR-PARITY] Regression tests for #583: empty must-reject sets fail
// loudly without reading known gaps as closed, and a narrowed git index
// (such as osprey-native's overlay) sweeps its tracked files cleanly.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { pathToFileURL } from 'node:url';
import {
  assertRejectParity,
  assertSweepClean,
  knownGaps,
  parseCliArgs,
  runParity,
} from './test-editor-parity.mjs';

const GAP = 'src/osprey/examples/failscompilation/any_open_generic_record.ospo';
const OTHER_GAP = 'src/osprey/examples/failscompilation/equality_undecided.ospo';
const REGULAR = 'src/osprey/examples/failscompilation/bad_type.ospo';
const GOLDEN = {
  [GAP]: ['1:0: gap error'],
  [OTHER_GAP]: ['1:0: other gap'],
  [REGULAR]: ['2:4: type mismatch'],
};

const uri = (root, rel) => pathToFileURL(path.join(root, rel)).href;
const readGolden = (file) => GOLDEN[file] ?? ['1:0: expected'];

function makeTempRepo(files, trackedFiles = Object.keys(files)) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), 'osprey-editor-parity-'));
  for (const [rel, body] of Object.entries(files)) {
    const full = path.join(root, rel);
    fs.mkdirSync(path.dirname(full), { recursive: true });
    fs.writeFileSync(full, body);
  }
  const git = (...args) => execFileSync('git', args, { cwd: root, stdio: 'pipe' });
  git('init', '-q');
  if (trackedFiles.length > 0) git('add', '-f', '--', ...trackedFiles);
  return root;
}

test('#583: empty must-reject set fails loudly and never reads known gaps as closed', () => {
  const root = '/tmp/fake-osprey';
  assert.throws(
    () => assertRejectParity([], new Map(), { root, gaps: [GAP, OTHER_GAP], readGolden }),
    (err) => {
      assert.match(err.message, /no must-reject programs were found|only 0 must-reject/);
      assert.doesNotMatch(err.message, /match their goldens/);
      return true;
    },
  );
  // Even with minFiles: 0, an empty must-reject list must fail loudly, not mark gaps closed.
  assert.throws(
    () => assertRejectParity([], new Map(), { root, gaps: [GAP], readGolden, minFiles: 0 }),
    (err) => {
      assert.match(err.message, /no must-reject programs were found/);
      assert.doesNotMatch(err.message, /match their goldens/);
      return true;
    },
  );
});

test('#583: unopened known gaps never count as closed; only an opened matching gap does', () => {
  const root = '/tmp/fake-osprey';
  // Only REGULAR is opened; GAP and OTHER_GAP are NOT opened -> must NOT report them closed.
  const published = new Map([[uri(root, REGULAR), GOLDEN[REGULAR]]]);
  assert.equal(
    assertRejectParity([REGULAR], published, { root, gaps: [GAP, OTHER_GAP], readGolden, minFiles: 1 }),
    1,
  );
  // GAP is opened and still differs -> passes; OTHER_GAP is unopened -> never closed.
  const stillOpen = new Map([
    [uri(root, REGULAR), GOLDEN[REGULAR]],
    [uri(root, GAP), []],
  ]);
  assert.equal(
    assertRejectParity([REGULAR, GAP], stillOpen, { root, gaps: [GAP, OTHER_GAP], readGolden, minFiles: 1 }),
    1,
  );
  // GAP is opened AND matches its golden -> flagged as closed (and OTHER_GAP is NOT).
  const gapFixed = new Map([
    [uri(root, REGULAR), GOLDEN[REGULAR]],
    [uri(root, GAP), GOLDEN[GAP]],
  ]);
  assert.throws(
    () => assertRejectParity([REGULAR, GAP], gapFixed, { root, gaps: [GAP, OTHER_GAP], readGolden, minFiles: 1 }),
    (err) => {
      assert.match(err.message, /match their goldens/);
      assert.match(err.message, /any_open_generic_record\.ospo/);
      assert.doesNotMatch(err.message, /equality_undecided\.ospo/);
      return true;
    },
  );
  // A non-gap must-reject file that differs still fails.
  const brokenRegular = new Map([[uri(root, REGULAR), ['9:0: wrong']]]);
  assert.throws(
    () => assertRejectParity([REGULAR], brokenRegular, { root, gaps: [GAP], readGolden, minFiles: 1 }),
    /every must-reject program shows exactly its golden errors/,
  );
});

test('#583: full corpus mode enforces sweep minimum, required files, and rejects >= 300', async () => {
  const root = makeTempRepo({
    'src/osprey/tests/sample.osp': 'print("ok")\n',
    'scripts/ci/editor-parity-known-gaps.json': JSON.stringify({ programs: [GAP] }),
  });
  try {
    // Full corpus (tests/ tracked) with empty must-reject set fails loudly, never claiming gaps closed.
    const swept = new Map([[uri(root, 'src/osprey/tests/sample.osp'), []]]);
    for (let i = 0; i < 950; i += 1) swept.set(uri(root, `extra_${i}.osp`), []);
    await assert.rejects(
      () => runParity({
        root,
        sweep: async () => swept,
        open: async () => new Map(),
      }),
      (err) => {
        assert.match(err.message, /no must-reject programs were found|only 0 must-reject/);
        assert.doesNotMatch(err.message, /match their goldens/);
        return true;
      },
    );
    // Below MIN_SWEPT_FILES fails when corpus is in the index.
    assert.throws(
      () => assertSweepClean(new Map([[uri(root, 'src/osprey/tests/sample.osp'), []]]), {
        root,
        required: ['src/osprey/tests/sample.osp'],
      }),
      /below 780/,
    );
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('#583: narrowed git index sweeps tracked files cleanly and skips untracked corpus minimums', async () => {
  // Mirrors osprey-native's overlay: Osprey files stay on disk, but the git index
  // is narrowed to the overlay's own paths and apps (no failscompilation, no tests).
  const root = makeTempRepo(
    {
      'src/osprey/examples/app/main.ospml': 'main () = 0\n',
      'src/osprey/packages/native/lib.ospml': 'ok () = 1\n',
      'src/osprey/tests/untracked.osp': 'broken\n',
      [GAP]: 'bad\n',
      [`${GAP}.expectedoutput`]: '1:0: gap error\n',
      'scripts/ci/editor-parity-known-gaps.json': JSON.stringify({ programs: [GAP, OTHER_GAP] }),
    },
    ['src/osprey/examples/app/main.ospml', 'src/osprey/packages/native/lib.ospml'],
  );
  try {
    let openCalled = false;
    const result = await runParity({
      root,
      sweep: async () => new Map([
        [uri(root, 'src/osprey/examples/app/main.ospml'), []],
        [uri(root, 'src/osprey/packages/native/lib.ospml'), []],
        // An untracked file outside the narrowed index must not pollute the narrowed sweep.
        [uri(root, 'src/osprey/tests/untracked.osp'), ['1:0: untracked error']],
      ]),
      open: async () => {
        openCalled = true;
        return new Map();
      },
    });
    assert.equal(openCalled, false, 'narrowed index with no tracked rejects does not open rejects');
    assert.equal(result.narrowed, true);
    assert.equal(result.swept, 2);
    assert.equal(result.rejects, 0);

    // An editor error on a tracked file STILL fails in narrowed mode.
    await assert.rejects(
      () => runParity({
        root,
        sweep: async () => new Map([
          [uri(root, 'src/osprey/examples/app/main.ospml'), ['1:0: real error']],
          [uri(root, 'src/osprey/packages/native/lib.ospml'), []],
        ]),
        open: async () => new Map(),
      }),
      /The editor shows errors the compiler does not/,
    );

    // A silent LSP that publishes zero tracked files fails in narrowed mode.
    await assert.rejects(
      () => runParity({
        root,
        sweep: async () => new Map(),
        open: async () => new Map(),
      }),
      /swept 0 tracked files|below 1/,
    );
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('#583: narrowed git index that tracks a subset of rejects checks them without closing unopened gaps', async () => {
  const root = makeTempRepo(
    {
      'src/osprey/examples/app/main.ospml': 'main () = 0\n',
      [REGULAR]: 'bad\n',
      [`${REGULAR}.expectedoutput`]: '2:4: type mismatch\n',
      'scripts/ci/editor-parity-known-gaps.json': JSON.stringify({ programs: [GAP, OTHER_GAP] }),
    },
    ['src/osprey/examples/app/main.ospml', REGULAR],
  );
  try {
    const result = await runParity({
      root,
      sweep: async () => new Map([[uri(root, 'src/osprey/examples/app/main.ospml'), []]]),
      open: async (files) => {
        assert.deepEqual(files, [REGULAR]);
        return new Map([[uri(root, REGULAR), ['2:4: type mismatch']]]);
      },
    });
    assert.equal(result.exact, 1);
    assert.equal(result.rejects, 1);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('#583: completely empty git index fails loudly', async () => {
  const root = makeTempRepo({ 'src/app.osp': 'print("ok")\n' }, []);
  try {
    await assert.rejects(
      () => runParity({ root, sweep: async () => new Map(), open: async () => new Map() }),
      /git index tracks no files/,
    );
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('the main checkout never narrows: a corpus missing from its index fails instead of dropping the floors', async () => {
  const root = makeTempRepo({ 'src/osprey/examples/app/main.ospml': 'main () = 0\n' });
  try {
    for (const home of [root, `${root}${path.sep}`]) {
      const run = () => runParity({
        root,
        home,
        sweep: async () => new Map([[uri(root, 'src/osprey/examples/app/main.ospml'), []]]),
        open: async () => new Map(),
      });
      await assert.rejects(run, /book examples and corpus tests are not in this checkout's git index/);
    }
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('#591: overlaid workspace with .split/paths (file or symlink) narrows even when root === home', async () => {
  const realOverlay = makeTempRepo(
    {
      'src/osprey/examples/app/main.ospml': 'main () = 0\n',
      'src/osprey/tests/untracked.osp': 'broken\n',
      '.split/paths': 'src/osprey/examples/app\n',
    },
    ['src/osprey/examples/app/main.ospml'],
  );
  const splitTarget = fs.mkdtempSync(path.join(os.tmpdir(), 'osprey-split-target-'));
  fs.writeFileSync(path.join(splitTarget, 'paths'), 'src/osprey/packages/native\n');
  const symlinkOverlay = makeTempRepo(
    { 'src/osprey/packages/native/lib.ospml': 'ok () = 1\n' },
    ['src/osprey/packages/native/lib.ospml'],
  );
  fs.symlinkSync(splitTarget, path.join(symlinkOverlay, '.split'));
  try {
    for (const [root, trackedFile] of [
      [realOverlay, 'src/osprey/examples/app/main.ospml'],
      [symlinkOverlay, 'src/osprey/packages/native/lib.ospml'],
    ]) {
      let openCalled = false;
      const result = await runParity({
        root,
        home: `${root}${path.sep}`,
        sweep: async () => new Map([
          [uri(root, trackedFile), []],
          [uri(root, 'src/osprey/tests/untracked.osp'), ['1:0: untracked error']],
        ]),
        open: async () => {
          openCalled = true;
          return new Map();
        },
      });
      assert.equal(openCalled, false, root);
      assert.equal(result.narrowed, true, root);
      assert.equal(result.swept, 1, root);
      assert.equal(result.rejects, 0, root);

      await assert.rejects(
        () => runParity({
          root,
          home: root,
          sweep: async () => new Map([[uri(root, trackedFile), ['1:0: real error']]]),
          open: async () => new Map(),
        }),
        /The editor shows errors the compiler does not/,
      );
    }
  } finally {
    fs.rmSync(realOverlay, { recursive: true, force: true });
    fs.rmSync(symlinkOverlay, { recursive: true, force: true });
    fs.rmSync(splitTarget, { recursive: true, force: true });
  }
});

test('#591: empty, directory, or broken .split/paths never bypasses the main-checkout floor guard', async () => {
  const emptyPaths = makeTempRepo(
    { 'src/osprey/examples/app/main.ospml': 'main () = 0\n', '.split/paths': '   \n' },
    ['src/osprey/examples/app/main.ospml'],
  );
  const dirPaths = makeTempRepo(
    { 'src/osprey/examples/app/main.ospml': 'main () = 0\n' },
    ['src/osprey/examples/app/main.ospml'],
  );
  fs.mkdirSync(path.join(dirPaths, '.split/paths'), { recursive: true });
  const brokenLink = makeTempRepo(
    { 'src/osprey/examples/app/main.ospml': 'main () = 0\n' },
    ['src/osprey/examples/app/main.ospml'],
  );
  fs.symlinkSync(path.join(brokenLink, 'does-not-exist'), path.join(brokenLink, '.split'));
  try {
    for (const root of [emptyPaths, dirPaths, brokenLink]) {
      await assert.rejects(
        () => runParity({
          root,
          home: root,
          sweep: async () => new Map([[uri(root, 'src/osprey/examples/app/main.ospml'), []]]),
          open: async () => new Map(),
        }),
        /book examples and corpus tests are not in this checkout's git index/,
        root,
      );
    }
  } finally {
    fs.rmSync(emptyPaths, { recursive: true, force: true });
    fs.rmSync(dirPaths, { recursive: true, force: true });
    fs.rmSync(brokenLink, { recursive: true, force: true });
  }
});

test('#591: allowNarrowed opt-in and --allow-narrowed CLI flag permit narrowing when root === home', async () => {
  const root = makeTempRepo({ 'src/osprey/examples/app/main.ospml': 'main () = 0\n' });
  try {
    const parsedDefault = parseCliArgs(['--compiler', '/tmp/osprey', '--root', root]);
    assert.equal(parsedDefault.allowNarrowed, false);
    assert.equal(parsedDefault.root, fs.realpathSync(root));

    const parsedOptIn = parseCliArgs(['--compiler', '/tmp/osprey', '--root', root, '--allow-narrowed']);
    assert.equal(parsedOptIn.allowNarrowed, true);

    await assert.rejects(
      () => runParity({
        root,
        home: root,
        allowNarrowed: false,
        sweep: async () => new Map([[uri(root, 'src/osprey/examples/app/main.ospml'), []]]),
        open: async () => new Map(),
      }),
      /book examples and corpus tests are not in this checkout's git index/,
    );

    const result = await runParity({
      root,
      home: root,
      allowNarrowed: true,
      sweep: async () => new Map([[uri(root, 'src/osprey/examples/app/main.ospml'), []]]),
      open: async () => new Map(),
    });
    assert.equal(result.narrowed, true);
    assert.equal(result.swept, 1);
    assert.equal(result.rejects, 0);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('#591: CLI process enforces the guard on root === home (even with --root .) and lets .split/paths or --allow-narrowed reach the compiler', () => {
  const scriptSrc = fs.readFileSync(path.resolve('scripts/ci/test-editor-parity.mjs'), 'utf8');
  const sessionSrc = fs.readFileSync(path.resolve('scripts/ci/lsp-session.mjs'), 'utf8');
  const root = makeTempRepo(
    {
      'src/osprey/examples/app/main.ospml': 'main () = 0\n',
      'scripts/ci/test-editor-parity.mjs': scriptSrc,
      'scripts/ci/lsp-session.mjs': sessionSrc,
    },
    ['src/osprey/examples/app/main.ospml'],
  );
  const script = path.join(root, 'scripts/ci/test-editor-parity.mjs');
  const missingCompiler = path.join(root, 'no-such-osprey-binary');
  const runCli = (args) => execFileSync(process.execPath, [script, '--compiler', missingCompiler, ...args], {
    cwd: root,
    encoding: 'utf8',
    stdio: 'pipe',
  });
  try {
    for (const extraArgs of [[], ['--root', root], ['--root', '.']]) {
      assert.throws(
        () => runCli(extraArgs),
        (err) => {
          assert.match(err.stderr, /book examples and corpus tests are not in this checkout's git index/);
          return true;
        },
      );
    }
    assert.throws(
      () => runCli(['--allow-narrowed']),
      (err) => {
        assert.match(err.stderr, /ENOENT/);
        assert.doesNotMatch(err.stderr, /cannot narrow here/);
        return true;
      },
    );
    fs.mkdirSync(path.join(root, '.split'), { recursive: true });
    fs.writeFileSync(path.join(root, '.split/paths'), 'src/osprey/examples/app\n');
    assert.throws(
      () => runCli([]),
      (err) => {
        assert.match(err.stderr, /ENOENT/);
        assert.doesNotMatch(err.stderr, /cannot narrow here/);
        return true;
      },
    );
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('on the full corpus a known gap that names no tracked must-reject program fails as stale', async () => {
  const rejects = Array.from({ length: 300 }, (_, i) => `src/osprey/examples/failscompilation/r_${i}.ospo`);
  const files = { 'src/osprey/tests/sample.osp': 'print("ok")\n' };
  for (const file of rejects) Object.assign(files, { [file]: 'bad\n', [`${file}.expectedoutput`]: '1:0: expected\n' });
  const root = makeTempRepo(files);
  const gapsAre = (programs) => fs.writeFileSync(path.join(root, 'scripts/ci/editor-parity-known-gaps.json'), JSON.stringify({ programs }));
  const run = () => runParity({
    root,
    sweep: async () => new Map([uri(root, 'src/osprey/tests/sample.osp'), ...Array.from({ length: 950 }, (_, i) => uri(root, `extra_${i}.osp`))].map((u) => [u, []])),
    open: async (opened) => new Map(opened.map((file) => [uri(root, file), file === rejects[0] ? ['9:9: differs'] : ['1:0: expected']])),
  });
  try {
    fs.mkdirSync(path.join(root, 'scripts/ci'), { recursive: true });
    gapsAre([rejects[0], GAP]);
    await assert.rejects(run, (err) => {
      assert.match(err.message, /name no tracked must-reject program/);
      assert.match(err.message, /any_open_generic_record\.ospo/);
      assert.doesNotMatch(err.message, /r_0\.ospo/);
      return true;
    });
    gapsAre([rejects[0]]);
    const result = await run();
    assert.equal(result.exact, 299);
    assert.equal(result.rejects, 300);
    assert.equal(result.narrowed, false);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test('committed known-gaps list is readable and non-empty', () => {
  const gaps = knownGaps();
  assert.ok(Array.isArray(gaps) && gaps.length > 0);
});
