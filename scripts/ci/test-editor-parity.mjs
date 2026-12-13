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
const QUIET_SECONDS = 10;
const REJECTS = ['docs/book/examples/**/failscompilation/*.osp', 'src/osprey/examples/failscompilation/*.ospo'];

const tracked = (...globs) => execFileSync('git', ['ls-files', '--', ...globs], { cwd: repo, encoding: 'utf8' }).split('\n').filter(Boolean);
const uriOf = (relative) => pathToFileURL(path.join(repo, relative)).href;
const relativeOf = (uri) => path.relative(repo, fileURLToPath(uri));

/** The diagnostics section VS Code sends from this workspace's settings. */
function editorDiagnostics() {
  const settings = JSON.parse(fs.readFileSync(path.join(repo, '.vscode/settings.json'), 'utf8'));
  return { scope: 'repository', exclude: settings['osprey.diagnostics.exclude'] ?? [] };
}

/** Programs the sweep must reach: the book's accepted examples and the corpus. */
function mustSweep() {
  const book = tracked('docs/book/examples/*.osp').filter((file) => !file.includes('/failscompilation/'));
  return [...book, ...tracked('src/osprey/tests/*.osp', 'src/osprey/tests/*.ospml')];
}

async function sweepRepository(compiler) {
  const session = new LspSession(compiler, repo, editorDiagnostics());
  try {
    await session.until(() => session.settled(QUIET_SECONDS), SWEEP_SECONDS);
  } finally {
    session.close();
  }
  return session.published;
}

function assertSweepClean(published) {
  const red = [...published].filter(([, errors]) => errors.length > 0);
  const report = red.map(([uri, errors]) => `${relativeOf(uri)}\n    ${errors.slice(0, 3).join('\n    ')}`).join('\n');
  assert.equal(red.length, 0, `The editor shows errors the compiler does not in ${red.length} files:\n${report}`);
  assert.ok(published.size >= MIN_SWEPT_FILES, `the sweep published ${published.size} files, below ${MIN_SWEPT_FILES}`);
  const missed = mustSweep().filter((file) => !published.has(uriOf(file)));
  assert.deepEqual(missed, [], 'the sweep reaches every book example and corpus test');
  return published.size;
}

/** The errors a must-reject program's golden records, as `line:col: message`. */
function goldenErrors(file) {
  const golden = file.endsWith('.ospo') ? `${file}.expectedoutput` : file.replace(/\.osp$/, '.expectederror');
  const text = fs.readFileSync(path.join(repo, golden), 'utf8');
  return text.split('\n').filter(Boolean).map((line) => line.replace(/^[^:]*\.osp:(?=\d+:\d+: )/, '')).sort();
}

async function openRejects(compiler, files) {
  const session = new LspSession(compiler, repo, { scope: 'openFiles', exclude: [] });
  try {
    for (const file of files) session.open(path.join(repo, file), fs.readFileSync(path.join(repo, file), 'utf8'));
    await session.until(() => files.every((file) => session.published.has(uriOf(file))), OPEN_SECONDS);
  } finally {
    session.close();
  }
  return session.published;
}

/** Whether the editor shows exactly the golden's errors for `file`. */
function matchesGolden(file, published) {
  const shown = published.get(uriOf(file)).toSorted();
  return shown.length > 0 && JSON.stringify(shown) === JSON.stringify(goldenErrors(file));
}

/** The programs #574 tracks: the editor cannot show their errors yet. */
function knownGaps() {
  return JSON.parse(fs.readFileSync(path.join(repo, 'scripts/ci/editor-parity-known-gaps.json'), 'utf8')).programs;
}

function assertRejectParity(files, published) {
  const gaps = knownGaps();
  const differing = files.filter((file) => !matchesGolden(file, published));
  const report = differing.filter((file) => !gaps.includes(file))
    .map((file) => `${file}\n    editor: ${published.get(uriOf(file)).join(' | ')}\n    golden: ${goldenErrors(file).join(' | ')}`);
  assert.deepEqual(report, [], 'every must-reject program shows exactly its golden errors in the editor');
  const closed = gaps.filter((file) => !differing.includes(file));
  assert.deepEqual(closed, [], 'these now match their goldens: delete them from scripts/ci/editor-parity-known-gaps.json');
  assert.ok(files.length >= 300, `only ${files.length} must-reject programs were found`);
  return files.length - differing.length;
}

const { values } = parseArgs({ options: { compiler: { type: 'string' } } });
assert(values.compiler, 'Pass --compiler <osprey>');
const compiler = path.resolve(values.compiler);
const swept = assertSweepClean(await sweepRepository(compiler));
const rejects = tracked(...REJECTS);
const exact = assertRejectParity(rejects, await openRejects(compiler, rejects));
console.log(`editor parity: ${swept} swept files show no error the compiler does not; ${exact} of ${rejects.length} must-reject programs show exactly their golden errors (${knownGaps().length} known gaps, #574)`);
