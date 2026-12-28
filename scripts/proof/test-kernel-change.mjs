// [PROOF-KERNEL-ATTACK] kernel-change.mjs lets a change to the trusted kernel through only with new tests.
// Usage: OSPREY=<compiler> node --test scripts/proof/test-kernel-change.mjs
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { test } from 'node:test'

const COMPILER = resolve(process.env.OSPREY ?? 'target/osprey')
const reduce = answer => `namespace proof\n\nmodule Reduce\n    export step (term) = ${answer}\n`
const tests = cases => `namespace prooftests\n\nmodule Cases\n    export run () =\n${cases.map(name =>
  `        test ("${name}", \\() => expect (1, 1))\n`).join('')}`
const kernel = { 'src/reduce.ospml': reduce('term'), 'src/fixtures.ospml': reduce('1'), 'tests/cases.ospml': tests(['one', 'two']) }

function verdict(after) {
  const root = mkdtempSync(join(tmpdir(), 'osprey-kernel-change-'))
  try {
    for (const [side, files] of [['before', kernel], ['after', after]]) {
      for (const [name, text] of Object.entries(files)) {
        mkdirSync(dirname(join(root, side, name)), { recursive: true })
        writeFileSync(join(root, side, name), text)
      }
    }
    return spawnSync('node', ['scripts/proof/kernel-change.mjs', COMPILER, join(root, 'before'), join(root, 'after')], { encoding: 'utf8' })
  } finally { rmSync(root, { recursive: true, force: true }) }
}

const refused = (after, module) => {
  const run = verdict(after)
  assert.equal(run.status, 1, run.stdout + run.stderr)
  assert.match(run.stderr, new RegExp(`^FAIL: ${module} changed in the trusted kernel`))
}
const accepted = after => {
  const run = verdict(after)
  assert.equal(run.status, 0, run.stderr)
}

test('a changed, a new and a deleted trusted module are refused without a new test', () => {
  refused({ ...kernel, 'src/reduce.ospml': reduce('1') }, 'reduce.ospml')
  refused({ ...kernel, 'src/strings.ospml': reduce('1') }, 'strings.ospml')
  const { 'src/reduce.ospml': _, ...without } = kernel
  refused(without, 'reduce.ospml')
})

test('fewer or renamed tests do not count as new ones', () => {
  refused({ ...kernel, 'src/reduce.ospml': reduce('1'), 'tests/cases.ospml': tests(['one']) }, 'reduce.ospml')
  refused({ ...kernel, 'src/reduce.ospml': reduce('1'), 'tests/cases.ospml': tests(['one', 'other']) }, 'reduce.ospml')
})

test('the same change passes with a new test', () => {
  accepted({ ...kernel, 'src/reduce.ospml': reduce('1'), 'tests/cases.ospml': tests(['one', 'two', 'three']) })
})

test('comments, layout and recorded exports are no change to the trusted code', () => {
  accepted(kernel)
  accepted({ ...kernel, 'src/reduce.ospml': `// Another comment.\n${reduce('term')}\n\n` })
  accepted({ ...kernel, 'src/fixtures.ospml': reduce('2') })
})
