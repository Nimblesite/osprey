// [PROOF-KERNEL-NAMES] The name guard catches a kernel that goes by names. Each rule planted here
// once is one a reviewer could wave through: the first is the rule that let the kernel prove False.
// Usage: OSPREY=<compiler> node --test scripts/proof/test-kernel-names.mjs
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { test } from 'node:test'

const KERNEL = 'src/osprey/examples/proof/kernel'
const COMPILER = resolve(process.env.OSPREY ?? 'target/osprey')

const planted = [
  { what: 'a rule that rewrites an application of one name, and one whose name is put together',
    file: 'reduce.ospml',
    from: '        NoNumericRule => appliedSpine (env, term, Terms::spine term)\n',
    to: `        NoNumericRule => named (env, term, Terms::spine term)

    named (env, term, spine) = match spine.spineHead
        Const name _ => match name == "Bool.not" || name == "Nat.sub_" + "lt"
            true => Again (Const "Bool.false" [])
            false => appliedSpine (env, term, spine)
        _ => appliedSpine (env, term, spine)
` },
  { what: 'a constructor that never computes',
    file: 'reduce.ospml',
    from: '\\rule => rule.ruleCtor == name)',
    to: '\\rule => rule.ruleCtor == name && name != "And.intro")' },
  { what: 'every term headed by a name with one beginning is equal to anything',
    file: 'reduce.ospml',
    from: 'proofs) = structural (env, context, left, right, proofs) ||',
    to: 'proofs) = startsWith (headName left, "inst") || structural (env, context, left, right, proofs) ||' },
  { what: 'the name that equality rule reads',
    file: 'reduce.ospml',
    from: '    structural (env, context, left, right, proofs) = match left\n',
    to: `    headName (term) = match (Terms::spine term).spineHead
        Const name _ => name
        _ => ""

    structural (env, context, left, right, proofs) = match left\n` },
  { what: 'a theorem accepted without its proof',
    file: 'checked.ospml',
    from: '    proven (env, decl, value) = match Infer::check (env, [], value, decl.ty)\n        Success _ => Environment::add (env, decl)\n        Error message => Error(message = message)\n',
    to: `    proven (env, decl, value) = match Infer::check (env, [], value, decl.ty)
        Success _ => Environment::add (env, decl)
        Error message => match decl.name == "Decidable.decide"
            true => Environment::add (env, decl)
            false => Error(message = message)
` },
  { what: 'an axiom missing from the ledger',
    file: 'trust.ospml',
    from: '        Axiom => walk(trustAxioms = mapSet (walk.trustAxioms, decl.name, true))\n',
    to: `        Axiom => match decl.name == "sorryAx"
            true => walk
            false => walk(trustAxioms = mapSet (walk.trustAxioms, decl.name, true))
` },
]

// The kernel's folder with every rule above planted in it.
function plantedKernel(root) {
  const kernel = join(root, 'kernel')
  for (const part of ['src', 'names']) cpSync(join(KERNEL, part), join(kernel, part), { recursive: true })
  mkdirSync(join(kernel, 'exports'))
  cpSync(join(KERNEL, 'exports/string_cases.ndjson'), join(kernel, 'exports/string_cases.ndjson'))
  for (const { what, file, from, to } of planted) {
    const path = join(kernel, 'src', file)
    const source = readFileSync(path, 'utf8')
    assert.equal(source.split(from).length, 2, `${what}: ${file} holds the text it replaces once`)
    writeFileSync(path, source.replace(from, () => to))
  }
  return kernel
}

// What each rule of the guard found: its title, and the names it lists.
function findings(output) {
  const lines = output.split('\n')
  return Object.fromEntries(lines.flatMap((line, at) => line.startsWith('not ok') ?
    [[line.replace(/^not ok \d+ - /, ''), lines[at - 1].replace(/^# expect failed: expected , got /, '')]] : []))
}

test('the guard names every planted rule, under the part of the kernel it changes', () => {
  const root = mkdtempSync(join(tmpdir(), 'osprey-kernel-names-'))
  try {
    const run = spawnSync('bash', ['scripts/proof/kernel-names.sh', COMPILER, plantedKernel(root)], { encoding: 'utf8' })
    assert.notEqual(run.status, 0, run.stdout + run.stderr)
    const { 'terms are equal by what they compute, never by their names': equal = '', ...others } = findings(run.stdout)
    assert.deepEqual(others, {
      'the reducer computes what a name declares, never what the name says': 'Bool.not Nat.sub_lt',
      'a declaration is accepted for its proof, never for its name': 'Decidable.decide sorryAx',
      'a constructor counts by its place in its family, never by its name': 'And.intro Bool.not Nat.sub_lt',
      'an export is read by its content, never by its names': 'Decidable.decide',
    }, run.stderr)
    const names = equal.split(' ')
    assert.ok(names.includes('inst') && names.includes('instOfNatNat') && names.includes('instDecidableAnd'), equal)
    assert.deepEqual(names.filter(name => !name.startsWith('inst')), ['Bool.not', 'Nat.sub_lt'])
  } finally { rmSync(root, { recursive: true, force: true }) }
})
