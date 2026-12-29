// [PROOF-KERNEL-ATTACK] kernel-change.mjs lets a change to the trusted kernel through only with new tests.
// Usage: OSPREY=<compiler> node --test scripts/proof/test-kernel-change.mjs
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { test } from 'node:test'

const COMPILER = resolve(process.env.OSPREY ?? 'target/osprey')
const reduce = (step, name = 'Reduce') => `namespace proof\n\nmodule ${name}\n    export step (n) = ${step}\n    export other (n) = n\n`
const tests = cases => `namespace prooftests\n\nimport proof::Reduce\n\nmodule Cases\n    export run () =\n${cases.map(([name, claim]) =>
  `        test ("${name}", \\() => ${claim})\n`).join('')}`
const one = ['one', 'expect (Reduce::step (1), 1)']
const two = ['two', 'expect (Reduce::other (2), 2)']
const beside = ['beside it', 'expect (Reduce::other (3), 3)']
const attack = ['a step past two is refused', 'expect (Reduce::step (3), 2)']
const project = `[project]\nname = "tests"\nsource_roots = [".", "../src/reduce.ospml"]\ndefault_namespace = "prooftests"\nentry = "main.ospml"\n`
const kernel = {
  'src/reduce.ospml': reduce('n'), 'src/spare.ospml': reduce('n', 'Spare'), 'src/fixtures.ospml': reduce('1', 'Fixtures'), 'tests/cases.ospml': tests([one, two]),
  'tests/main.ospml': 'namespace prooftests\n\nmain () =\n    Cases::run ()\n', 'tests/osprey.toml': project,
}
const capped = reduce('match n > 2\n        true => 2\n        false => n')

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
  refused({ ...kernel, 'src/reduce.ospml': capped }, 'reduce.ospml')
  refused({ ...kernel, 'src/strings.ospml': reduce('1', 'Strings') }, 'strings.ospml')
  const { 'src/spare.ospml': _, ...without } = kernel
  refused(without, 'spare.ospml')
})

test('fewer or renamed tests do not count as new ones', () => {
  refused({ ...kernel, 'src/reduce.ospml': capped, 'tests/cases.ospml': tests([one]) }, 'reduce.ospml')
  refused({ ...kernel, 'src/reduce.ospml': capped, 'tests/cases.ospml': tests([one, ['other', one[1]]]) }, 'reduce.ospml')
})

test('tests that pass on the kernel as it was say nothing about the change, however many there are', () => {
  for (const cases of [[one, two, beside], [one, two, ['more', 'expect (1, 1)'], beside]]) {
    refused({ ...kernel, 'src/reduce.ospml': capped, 'tests/cases.ospml': tests(cases) }, 'reduce.ospml')
  }
})

test('one of two changes without its attack is refused by name', () => {
  const both = capped.replace('other (n) = n', 'other (n) = match n > 9\n        true => 9\n        false => n')
  const run = verdict({ ...kernel, 'src/reduce.ospml': both, 'tests/cases.ospml': tests([one, two, attack]) })
  assert.equal(run.status, 1)
  assert.match(run.stderr, /no test fails with reduce\.ospml: other as it was/)
})

test('a change of what a function takes is held to the kernel as it was, and a test must compile there', () => {
  const wider = kernel['src/reduce.ospml'].replace('step (n) = n', 'step (n, m) = m')
  refused({ ...kernel, 'src/reduce.ospml': wider, 'tests/cases.ospml': tests([two, ['wider', 'expect (Reduce::step (1, 2), 2)']]) }, 'reduce.ospml')
})

test('the same change passes with a new test', () => {
  accepted({ ...kernel, 'src/reduce.ospml': capped, 'tests/cases.ospml': tests([one, two, attack]) })
})

test('comments, layout and recorded exports are no change to the trusted code', () => {
  accepted(kernel)
  accepted({ ...kernel, 'src/reduce.ospml': `// Another comment.\n${reduce('n')}\n\n` })
  accepted({ ...kernel, 'src/fixtures.ospml': reduce('2', 'Fixtures') })
})
