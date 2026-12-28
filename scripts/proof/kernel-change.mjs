// [PROOF-KERNEL-ATTACK] A change to the trusted code of the proof kernel comes with a test that
// attacks it. Compares two copies of kernel/ by the compiler's syntax trees, so comments and layout
// are no change, and fails when a trusted module changed and the tests hold nothing new.
// Usage: node scripts/proof/kernel-change.mjs COMPILER BEFORE AFTER
import { execFileSync } from 'node:child_process'
import { existsSync, readdirSync } from 'node:fs'
import { join } from 'node:path'

// The example's entry and the recorded exports; every other module of kernel/src decides what is proved.
const UNTRUSTED = new Set(['main.ospml', 'fixtures.ospml'])
const NOT_CODE = new Set(['position', 'doc', 'inner_doc', 'comments'])

const [compiler, before, after] = process.argv.slice(2)
if (!after) throw new Error('usage: kernel-change.mjs COMPILER BEFORE AFTER')

const sources = folder => existsSync(folder) ? readdirSync(folder).filter(name => name.endsWith('.ospml')).sort() : []
const tree = file => JSON.parse(execFileSync(compiler, ['--ast-json', file], { encoding: 'utf8', maxBuffer: 1 << 28 }),
  (key, value) => NOT_CODE.has(key) ? undefined : value)
const code = (folder, name) => sources(folder).includes(name) ? JSON.stringify(tree(join(folder, name))) : undefined
const calls = node => node && typeof node === 'object' ?
  Object.values(node).reduce((sum, child) => sum + calls(child), node.kind === 'Call' ? 1 : 0) : 0
const testCalls = kernel => sources(join(kernel, 'tests')).reduce((sum, name) => sum + calls(tree(join(kernel, 'tests', name))), 0)

const modules = new Set([...sources(join(before, 'src')), ...sources(join(after, 'src'))])
const changed = [...modules].filter(name => !UNTRUSTED.has(name) &&
  code(join(before, 'src'), name) !== code(join(after, 'src'), name))
if (changed.length === 0) console.log('kernel change: no trusted module changed')
else if (testCalls(after) > testCalls(before)) console.log(`kernel change: ${changed.join(', ')} changed, and the tests grew with it`)
else {
  console.error(`FAIL: ${changed.join(', ')} changed in the trusted kernel, and kernel/tests holds nothing new. ` +
    'Add a test that declares what a wrong version of this change would accept, and checks that the kernel refuses it, ' +
    'the way tests/strings_untrusted.ospml does.')
  process.exitCode = 1
}
