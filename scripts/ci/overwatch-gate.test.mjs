// [OVERWATCH-CI-GATE] The gate stays wired up: every pull request that changes
// code has all of this repository scanned, any finding fails the required `ci`
// check, and nothing is on an allow-list. What the gate does with a finding is
// tested in overwatch-run.test.mjs, what the scanner finds in its own suites.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { basename, dirname } from 'node:path'
import { test } from 'node:test'
import { job } from './ci-workflow-text.mjs'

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

test('a function that is reported or undecided anywhere in the repository fails the required check', () => {
  const gate = job('overwatch-gate', CI_FILE)
  assert.match(gate, /^    if: \$\{\{ !cancelled\(\) && needs\.changes\.outputs\.code == 'true' && /m)
  assert.match(gate, /uses: \.\/src\/osprey\/packages\/overwatch$/m)
  assert.match(gate, /diff-only: "false"$/m)
  // The action's own default stands: it fails on what nobody could decide about too, and allows none.
  assert.doesNotMatch(gate, /fail-on|fail-over|continue-on-error|\|\|\s*true\b/)
  assert.match(read(`${PACKAGE}/action.yml`), /fail-on:\n(?:\s+.*\n)*?\s+default: "undecided"/)
  // The scanner passes its own tests in a job of its own, and the root job waits for both.
  assert.match(job('overwatch', CI_FILE), /^        run: make _overwatch$/m)
  for (const name of ['overwatch', 'overwatch-vectors', 'overwatch-gate']) assert.match(job('ci', CI_FILE), new RegExp(`^      - ${name}$`, 'm'))
})

// [OVERWATCH-INDEX] What the gate trusts is no part of a checkout: it comes from caches that only
// runs of this workflow write, and the key of each names the embedding model it was made with.
test('the gate keeps its vectors and verdicts outside of the checkout, in every job under one key', () => {
  const KEPT = /^ {10}path: ~\/\.cache\/overwatch\/kept\n {10}key: (overwatch-kept-\$\{\{ runner\.os \}\}-\$\{\{ hashFiles\('src\/osprey\/packages\/overwatch\/scripts\/embedder\.sh'\) \}\}-)none\n {10}restore-keys: (.+)$/m
  const keys = [job('changes', CI_FILE), job('overwatch-gate', CI_FILE), job('overwatch', '.github/workflows/cache-main.yml')].map((text) => KEPT.exec(text)?.slice(1))
  assert.deepEqual(keys, Array(3).fill([keys[0]?.[0], keys[0]?.[0]]))
  assert.match(job('changes', CI_FILE), /^ {10}lookup-only: true$/m)
  // Without kept vectors the work is shared, and the gate waits for all of its parts.
  const parts = job('overwatch-vectors', CI_FILE)
  assert.match(parts, /^    if: \$\{\{ needs\.changes\.outputs\.code == 'true' && needs\.changes\.outputs\.overwatch-kept == '' \}\}$/m)
  const count = /^ {8}part: \[(.+)\]$/m.exec(parts)[1].split(', ').length
  assert.match(parts, new RegExp(`index \\. --part \\$\\{\\{ matrix\\.part \\}\\}/${count} `))
  assert.match(job('overwatch-gate', CI_FILE), /^    needs: \[changes, build, overwatch-vectors\]$/m)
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
  assert.match(job('overwatch', CI_FILE), /^        run: xvfb-run -a make _test_overwatch_editor$/m)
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
