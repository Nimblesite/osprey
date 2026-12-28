// [OVERWATCH-CI-GATE] Overwatch is broken and out of CI ([#958](https://github.com/Nimblesite/osprey/issues/958)). It
// stays out until that is fixed, nothing is on an allow-list, and its parts keep fitting together meanwhile. What the gate
// does with a finding is tested in overwatch-run.test.mjs, what the scanner finds in its own suites.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { basename, dirname } from 'node:path'
import { test } from 'node:test'

const CI_FILE = '.github/workflows/ci.yml'
const PACKAGE = 'src/osprey/packages/overwatch'
const EDITOR = 'src/toolchain/overwatch-vscode/src'
const MAKE = 'scripts/make/tests.mk'
const PINNED = /^[\w.-]+\/[\w./-]+@[0-9a-f]{40} # \S/
const read = (file) => readFileSync(file, 'utf8')
const tracked = (...patterns) => execFileSync('git', ['ls-files', '--', ...patterns], { encoding: 'utf8' }).split('\n').filter(Boolean)
const holding = (text) => {
  try {
    return execFileSync('git', ['grep', '-l', '--fixed-strings', text], { encoding: 'utf8' }).split('\n').filter(Boolean)
  } catch (error) {
    if (error.status === 1) return []
    throw error
  }
}

// Broken, so out of CI ([#958]): no job runs it, nobody reads its result as a pass, and what has to be true before it
// comes back stands in ci.yml.
test('no workflow runs Overwatch while it is broken, and its documents say so', () => {
  for (const file of tracked('.github/workflows/*.yml')) assert.doesNotMatch(read(file), /make [^\n]*\b_overwatch|packages\/overwatch|_test_overwatch_editor/, file)
  assert.match(read(CI_FILE), /Overwatch is excluded from CI because it is broken[^]*issues\/958[^]*come back\n  # when/)
  for (const file of [`${PACKAGE}/README.md`, 'docs/specs/tooling/Overwatch.md']) assert.match(read(file).split('\n').slice(0, 6).join('\n'), /BROKEN[^]*issues\/958/, file)
})

// [OVERWATCH-INDEX] What the gate trusts is no part of a checkout.
test('the gate keeps its vectors and verdicts outside of the checkout', () => {
  assert.doesNotMatch(read(`${PACKAGE}/scripts/ci-gate.sh`), /--keep "\$root/)
})

test('the action hands over every setting that the gate script reads, and no other', () => {
  const handed = [...read(`${PACKAGE}/action.yml`).matchAll(/^ {8}(OVERWATCH_[A-Z_]+):/gm)].map((match) => match[1])
  const reads = [...new Set([...read(`${PACKAGE}/scripts/ci-gate.sh`).matchAll(/\$\{(OVERWATCH_[A-Z_]+)/g)].map((match) => match[1]))]
  assert.deepEqual([...handed].sort(), [...reads].sort())
})

test('there is one action, and it runs the one gate script', () => {
  const actions = tracked('*action.yml', '*action.yaml').filter((file) => /overwatch/i.test(read(file)))
  assert.deepEqual(actions, [`${PACKAGE}/action.yml`])
  const action = read(actions[0])
  assert.match(action, /scripts\/ci-gate\.sh/)
  assert.doesNotMatch(action, /continue-on-error|\|\|\s*true\b/)
  assert.match(action, /fail-over:\n(?:\s+.*\n)*?\s+default: "0"/)
  const others = [...action.matchAll(/^\s*(?:- )?uses:\s+(.+?)\s*$/gm)].map((match) => match[1])
  others.forEach((used) => assert.match(used, PINNED))
})

test('every suite of the package runs, under both memory managers', () => {
  const make = read(MAKE)
  const suites = tracked(`${PACKAGE}/**/tests/osprey.toml`, `${PACKAGE}/tests/osprey.toml`)
    .map((file) => dirname(file).slice(PACKAGE.length + 1))
    .filter((folder) => !folder.includes('vendor/'))
  const listed = /^OVERWATCH_SUITES := (.+)$/m.exec(make)?.[1].split(' ')
  assert.deepEqual([...listed].sort(), [...new Set(suites)].sort())
  assert.match(make, /for suite in \$\(OVERWATCH_SUITES\); do for memory in gc arc; do/)
  assert.match(make, /^\tnode --test scripts\/ci\/overwatch-run\.test\.mjs$/m)
  assert.match(make, /^\tnpm --prefix \$\(OVERWATCH_EDITOR\) test$/m)
  assert.match(make, new RegExp(basename(import.meta.url).replaceAll('.', '\\.')), 'make _lint runs this file')
})

// A false alarm is a bug of the scanner. It is never hidden with a setting or a
// comment.
test('nothing in this repository is told to be left alone', () => {
  const about = [PACKAGE, 'docs/', 'src/toolchain/overwatch-vscode/', 'scripts/ci/overwatch-']
  assert.deepEqual(tracked('*.overwatch.toml', '.overwatch.toml'), [])
  assert.deepEqual(holding(['overwatch', 'ignore'].join(':')).filter((file) => !about.some((start) => file.startsWith(start))), [])
})

// [OVERWATCH-SIGNALS] [OVERWATCH-VSIX-SIGNALS] All state is in one store for each
// program, and TypeScript only talks to the editor.
test('only the module that owns the store reads a signal', () => {
  for (const program of ['ui', 'ext']) {
    const readers = tracked(`${PACKAGE}/${program}/src/*.ospml`).filter((file) => /perform\s+Signal</.test(read(file)))
    assert.deepEqual(readers, [`${PACKAGE}/${program}/src/signals.ospml`])
  }
  assert.deepEqual(tracked(`${EDITOR}/*`).map((file) => basename(file)), ['dashboard.ts', 'extension.ts', 'hostBridge.ts', 'wasmHost.ts'])
})
