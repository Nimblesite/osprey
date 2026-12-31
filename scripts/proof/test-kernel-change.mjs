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

function laid(root, files) {
  for (const [name, text] of Object.entries(files)) {
    mkdirSync(dirname(join(root, name)), { recursive: true })
    writeFileSync(join(root, name), text)
  }
}

function verdict(after, before = kernel) {
  const root = mkdtempSync(join(tmpdir(), 'osprey-kernel-change-'))
  try {
    laid(join(root, 'before'), before)
    laid(join(root, 'after'), after)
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

// A guard with two conditions and a refusal, and tests that hold only one of them.
const guard = (condition, more = '') => reduce(`match ${condition}\n        true => n\n        false => 0`).replace('    export other', `${more}    export small (n) = n < 9\n    export even (n) = n != 7\n    export other`)
const guarded = { ...kernel, 'src/reduce.ospml': guard('small n && even n'), 'tests/cases.ospml': tests([one, ['nine is refused', 'expect (Reduce::step (9), 0)']]) }
const audit = ['eight is refused', 'expect (Reduce::step (8), 0)']
const with_ = (source, cases) => ({ ...guarded, 'src/reduce.ospml': source, 'tests/cases.ospml': tests([one, ['nine is refused', 'expect (Reduce::step (9), 0)'], ...cases]) })

test('a condition that went is refused by name, whatever tested change stands beside it', () => {
  for (const [condition, left] of [['small n && n != 8', 'even n'], ['n != 8 && small n', 'even n'], ['n != 8 && n != 9', 'small n|even n'], ['n < 8', 'even n']]) {
    const run = verdict(with_(guard(condition), [audit]), guarded)
    assert.equal(run.status, 1, condition)
    assert.match(run.stderr, new RegExp(`no test fails with .*with \\\`(${left})\\\``), condition)
  }
  const run = verdict(with_(guard('small n && n != 8'), [audit, ['seven passes', 'expect (Reduce::step (7), 7)']]), guarded)
  assert.equal(run.status, 0, run.stderr)
})

test('a condition that came needs a test of its own', () => {
  const run = verdict(with_(guard('small n && n != 8 && even n && n != 6'), [audit]), guarded)
  assert.equal(run.status, 1)
  assert.match(run.stderr, /without `n != 6`/)
  assert.doesNotMatch(run.stderr, /without `n != 8`/)
})

test('the order of conditions and a piece moved into a function of its own are no change', () => {
  for (const source of [guard('even n && small n'), guard('both n', '    both n = small n && even n\n'), guard('both n', '    both m = even m && small m\n')]) {
    const run = verdict(with_(source, []), guarded)
    assert.equal(run.status, 0, run.stderr)
    assert.match(run.stdout, /the trusted modules say what they said/)
  }
  for (const source of [guard('both n', '    both m = even m && small n\n'), guard('both n', '    both m = small m\n'), guard('both n', '    both m = small m && even k\n').replace('step (n)', 'step (n, k)'), guard('both n', '    both m = small m || even m\n')]) {
    assert.equal(verdict(with_(source, []), guarded).status, 1, source)
  }
})

test('each check taken out of a kernel that no test misses is named', () => {
  const root = mkdtempSync(join(tmpdir(), 'osprey-kernel-each-'))
  try {
    const source = guard('small n && even n').replace('false => 0', 'false => 0\n    export positive (n) = match n > 0\n        true => Success(value = n)\n        false => Error(message = "not positive")')
    laid(root, { ...guarded, 'src/reduce.ospml': source })
    const run = spawnSync('node', ['scripts/proof/kernel-change.mjs', COMPILER, '--each', root], { encoding: 'utf8' })
    assert.equal(run.status, 1, run.stderr)
    assert.match(run.stdout, /no test fails: reduce\.ospml: step without `even n`/)
    assert.match(run.stdout, /no test fails: reduce\.ospml: positive without the refusal unless `n > 0` is true/)
    assert.doesNotMatch(run.stdout, /without `small n`/)
    assert.match(run.stdout, /3 checks taken out, 2 not missed, 0 don't compile/)
  } finally { rmSync(root, { recursive: true, force: true }) }
})

test('a change of what a function takes is held to the kernel as it was, and a test must compile there', () => {
  const wider = kernel['src/reduce.ospml'].replace('step (n) = n', 'step (n, m) = m')
  refused({ ...kernel, 'src/reduce.ospml': wider, 'tests/cases.ospml': tests([two, ['wider', 'expect (Reduce::step (1, 2), 2)']]) }, 'reduce.ospml')
})

// A function that refuses what it doesn't know, and one beside it whose change has a test.
const known = (name, answer, other = 'n') => `namespace proof\n\nmodule Reduce\n    export step (n) = ${name} n\n\n    ${name} n = match n\n        1 => Success(value = n)\n        2 => Success(value = 2)\n        _ => ${answer}\n\n    export other (n) = ${other}\n`
const REFUSAL = 'Error(message = "${toString n} is not known")'
const knows = ['one is known', 'expect (Reduce::step (1) ?: 0, 1)']
const strict = { ...kernel, 'src/reduce.ospml': known('ordinary', REFUSAL), 'tests/cases.ospml': tests([knows, two]) }
const capped_ = 'match n > 9\n        true => 9\n        false => n'
const ten = ['ten is nine', 'expect (Reduce::other (10), 9)']
const nine = ['nine is not known', 'expect (Reduce::step (9) ?: 0, 0)']
const changed = (source, cases) => ({ ...strict, 'src/reduce.ospml': source, 'tests/cases.ospml': tests([knows, two, ...cases]) })

test('a function that changes under another name is judged by itself, whatever tested change stands beside it', () => {
  for (const name of ['plain', 'ordinary']) {
    const run = verdict(changed(known(name, 'Success(value = 0)', capped_), [ten]), strict)
    assert.equal(run.status, 1, name)
    assert.match(run.stderr, new RegExp(`no test fails with reduce\\.ospml: ${name} as it was`))
  }
  const run = verdict(changed(known('plain', 'Success(value = 0)', capped_), [ten, ['nine is zero', 'expect (Reduce::step (9) ?: 7, 0)']]), strict)
  assert.equal(run.status, 0, run.stderr)
})

test('another name alone is no change', () => {
  const run = verdict(changed(known('plain', REFUSAL), []), strict)
  assert.equal(run.status, 0, run.stderr)
  assert.match(run.stdout, /the trusted modules say what they said/)
})

test('a new function needs a test for each branch in which it refuses', () => {
  const source = known('ordinary', REFUSAL, 'fresh n ?: 0\n\n    fresh n = match n\n        7 => Error(message = "seven")\n        _ => Success(value = n)')
  const alone = verdict(changed(source, [ten, nine].slice(1)), strict)
  assert.equal(alone.status, 1)
  assert.match(alone.stderr, /fresh without the refusal in `7 => Error/)
  const run = verdict(changed(source, [['seven is refused', 'expect (Reduce::other (7), 0)']]), strict)
  assert.equal(run.status, 0, run.stderr)
})

test('a branch that refuses is taken out of the kernel as every other check is', () => {
  const each = cases => {
    const root = mkdtempSync(join(tmpdir(), 'osprey-kernel-each-'))
    try {
      laid(root, changed(known('ordinary', REFUSAL), cases))
      return spawnSync('node', ['scripts/proof/kernel-change.mjs', COMPILER, '--each', root], { encoding: 'utf8' })
    } finally { rmSync(root, { recursive: true, force: true }) }
  }
  const missing = each([])
  assert.equal(missing.status, 1, missing.stderr)
  assert.match(missing.stdout, /no test fails: reduce\.ospml: ordinary without the refusal in `_ => Error/)
  assert.match(each([nine]).stdout, /1 checks taken out, 0 not missed, 0 don't compile/)
  assert.match(each([['red', 'expect (Reduce::step (9) ?: 0, 1)']]).stderr, /own tests must compile and pass/)
})

test('the same change passes with a new test', () => {
  accepted({ ...kernel, 'src/reduce.ospml': capped, 'tests/cases.ospml': tests([one, two, attack]) })
})

test('comments, layout and recorded exports are no change to the trusted code', () => {
  accepted(kernel)
  accepted({ ...kernel, 'src/reduce.ospml': `// Another comment.\n${reduce('n')}\n\n` })
  accepted({ ...kernel, 'src/fixtures.ospml': reduce('2', 'Fixtures') })
})
