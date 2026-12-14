// [CI-EDITOR-PARITY] The editor must agree with the compiler (#569). The real
// `osprey lsp` runs over this repository exactly as VS Code starts it, with the
// workspace's own .vscode/settings.json, and two passes hold it to the CLI:
//   1. The repository sweep: every program the compiler accepts shows no error
//      in Problems, and the sweep reaches every book example and corpus test.
//   2. The must-reject programs: each failscompilation program, opened alone,
//      shows exactly the errors (line, column and message) its golden records.
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { parseArgs } from 'node:util';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { LspSession } from './lsp-session.mjs';

const repo = fileURLToPath(new URL('../../', import.meta.url));
const SWEEP_SECONDS = 900;
const OPEN_SECONDS = 600;
// The sweep published 980 files on 2026-12-13 (the editor's excludes hide the
// rest); a server that silently skips most of the repository must not pass.
const MIN_SWEPT_FILES = 950;
const MIN_REJECT_FILES = 300;
const QUIET_SECONDS = 10;
const REJECTS = ['docs/book/examples/**/failscompilation/*.osp', 'src/osprey/examples/failscompilation/*.ospo'];

const tracked = (root = repo, ...globs) => execFileSync(
  'git',
  globs.length > 0 ? ['ls-files', '--', ...globs] : ['ls-files'],
  { cwd: root, encoding: 'utf8' },
).split('\n').filter(Boolean);
const uriOf = (relative, root = repo) => pathToFileURL(path.join(root, relative)).href;
const relativeOf = (uri, root = repo) => path.relative(root, fileURLToPath(uri));

/** The diagnostics section VS Code sends from this workspace's settings. */
function editorDiagnostics(root = repo) {
  const file = path.join(root, '.vscode/settings.json');
  const settings = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, 'utf8')) : {};
  return { scope: 'repository', exclude: settings['osprey.diagnostics.exclude'] ?? [] };
}

/** Programs the sweep must reach: the book's accepted examples and the corpus. */
function mustSweep(root = repo) {
  const book = tracked(root, 'docs/book/examples/*.osp').filter((file) => !file.includes('/failscompilation/'));
  return [...book, ...tracked(root, 'src/osprey/tests/*.osp', 'src/osprey/tests/*.ospml')];
}

async function sweepRepository(compiler, root = repo) {
  const session = new LspSession(compiler, root, editorDiagnostics(root));
  try {
    await session.until(() => session.settled(QUIET_SECONDS), SWEEP_SECONDS);
  } finally {
    session.close();
  }
  return session.published;
}

export function assertSweepClean(published, options = {}) {
  const root = options.root ?? repo;
  const required = options.required ?? mustSweep(root);
  const hasCorpus = required.length > 0;
  const trackedUris = !hasCorpus && options.trackedFiles
    ? new Set(options.trackedFiles.map((file) => uriOf(file, root)))
    : null;
  const entries = trackedUris ? [...published].filter(([uri]) => trackedUris.has(uri)) : [...published];
  const red = entries.filter(([, errors]) => errors.length > 0);
  const report = red.map(([uri, errors]) => `${relativeOf(uri, root)}\n    ${errors.slice(0, 3).join('\n    ')}`).join('\n');
  assert.equal(red.length, 0, `The editor shows errors the compiler does not in ${red.length} files:\n${report}`);
  const minFiles = options.minFiles ?? (hasCorpus ? MIN_SWEPT_FILES : 1);
  assert.ok(entries.length >= minFiles, `the sweep published ${entries.length} files, below ${minFiles}`);
  if (hasCorpus) {
    const missed = required.filter((file) => !published.has(uriOf(file, root)));
    assert.deepEqual(missed, [], 'the sweep reaches every book example and corpus test');
  }
  return entries.length;
}

/** The errors a must-reject program's golden records, as `line:col: message`. */
function goldenErrors(file, root = repo) {
  const golden = file.endsWith('.ospo') ? `${file}.expectedoutput` : file.replace(/\.osp$/, '.expectederror');
  const text = fs.readFileSync(path.join(root, golden), 'utf8');
  return text.split('\n').filter(Boolean).map((line) => line.replace(/^[^:]*\.osp:(?=\d+:\d+: )/, '')).sort();
}

async function openRejects(compiler, files, root = repo) {
  const session = new LspSession(compiler, root, { scope: 'openFiles', exclude: [] });
  try {
    for (const file of files) session.open(path.join(root, file), fs.readFileSync(path.join(root, file), 'utf8'));
    await session.until(() => files.every((file) => session.published.has(uriOf(file, root))), OPEN_SECONDS);
  } finally {
    session.close();
  }
  return session.published;
}

/** Whether the editor shows exactly the golden's errors for `file`. */
function matchesGolden(file, published, root, readGolden) {
  const shown = (published.get(uriOf(file, root)) ?? []).toSorted();
  return shown.length > 0 && JSON.stringify(shown) === JSON.stringify(readGolden(file));
}

/** The programs #574 tracks: the editor cannot show their errors yet. */
export function knownGaps(root = repo) {
  return JSON.parse(fs.readFileSync(path.join(root, 'scripts/ci/editor-parity-known-gaps.json'), 'utf8')).programs;
}

export function assertRejectParity(files, published, options = {}) {
  const root = options.root ?? repo;
  const gaps = options.gaps ?? knownGaps(root);
  const readGolden = options.readGolden ?? ((file) => goldenErrors(file, root));
  const minFiles = options.minFiles ?? MIN_REJECT_FILES;
  assert.ok(files.length > 0, 'no must-reject programs were found');
  assert.ok(files.length >= minFiles, `only ${files.length} must-reject programs were found`);
  const matched = new Set(files.filter((file) => matchesGolden(file, published, root, readGolden)));
  const differing = files.filter((file) => !matched.has(file));
  const report = differing.filter((file) => !gaps.includes(file))
    .map((file) => `${file}\n    editor: ${(published.get(uriOf(file, root)) ?? []).join(' | ')}\n    golden: ${readGolden(file).join(' | ')}`);
  assert.deepEqual(report, [], 'every must-reject program shows exactly its golden errors in the editor');
  const closed = gaps.filter((file) => matched.has(file));
  assert.deepEqual(closed, [], 'these now match their goldens: delete them from scripts/ci/editor-parity-known-gaps.json');
  const stale = options.everyGapTracked ? gaps.filter((file) => !files.includes(file)) : [];
  assert.deepEqual(stale, [], 'these known gaps name no tracked must-reject program: delete them from scripts/ci/editor-parity-known-gaps.json');
  return matched.size;
}

// `home` is the checkout this script ships in: only another root (osprey-native's
// overlay) may run with a narrowed index, so a corpus that leaves this repository's
// index fails here instead of silently dropping the floors.
export async function runParity({ compiler, root = repo, home = repo, sweep, open }) {
  const allTracked = tracked(root);
  assert.ok(allTracked.length > 0, 'git index tracks no files');
  const required = mustSweep(root);
  const hasCorpus = required.length > 0;
  assert.ok(hasCorpus || root !== home, "the book examples and corpus tests are not in this checkout's git index; the sweep cannot narrow here");
  const rejects = tracked(root, ...REJECTS);
  const sweepFn = sweep ?? (() => sweepRepository(compiler, root));
  const swept = assertSweepClean(await sweepFn(), { root, required, trackedFiles: hasCorpus ? null : allTracked });
  if (!hasCorpus && rejects.length === 0) return { swept, exact: 0, rejects: 0, narrowed: true };
  if (rejects.length === 0) assertRejectParity(rejects, new Map(), { root, minFiles: MIN_REJECT_FILES });
  const openFn = open ?? ((files) => openRejects(compiler, files, root));
  const exact = assertRejectParity(rejects, await openFn(rejects), { root, minFiles: hasCorpus ? MIN_REJECT_FILES : 1, everyGapTracked: hasCorpus });
  return { swept, exact, rejects: rejects.length, narrowed: !hasCorpus };
}

async function main() {
  const { values } = parseArgs({ options: { compiler: { type: 'string' }, root: { type: 'string' } } });
  assert(values.compiler, 'Pass --compiler <osprey>');
  const root = values.root ? fs.realpathSync(path.resolve(values.root)) : repo;
  const result = await runParity({ compiler: path.resolve(values.compiler), root });
  const suffix = result.narrowed && result.rejects === 0
    ? '(narrowed index: must-reject corpus not tracked)'
    : `${result.exact} of ${result.rejects} must-reject programs show exactly their golden errors (${knownGaps(root).length} known gaps, #574)`;
  console.log(`editor parity: ${result.swept} swept files show no error the compiler does not; ${suffix}`);
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await main();
}
