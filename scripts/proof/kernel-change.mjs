// [PROOF-KERNEL-ATTACK] A change to the trusted code of the proof kernel comes with a test that attacks it.
// Compares two copies of kernel/ by the compiler's syntax trees, so comments and layout are no change. Then it puts
// each changed declaration back to what it was, compiles the kernel's own tests against that, and asks for one that
// fails: a test that can't tell the change from what it replaced says nothing about it, however many there are.
// Usage: node scripts/proof/kernel-change.mjs COMPILER BEFORE AFTER
import { execFile, execFileSync } from 'node:child_process'
import { cpSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { availableParallelism, tmpdir } from 'node:os'
import { join } from 'node:path'

// The example's entry and the recorded exports; every other module of kernel/src decides what is proved.
const UNTRUSTED = new Set(['main.ospml', 'fixtures.ospml'])
const NOT_CODE = new Set(['position', 'doc', 'inner_doc', 'comments'])
const TOO_LONG = 300_000
const HOW = 'Add a test that declares what a wrong version of this change would accept, and checks that the kernel refuses it, ' +
  'the way tests/strings_untrusted.ospml does. It must fail on the kernel as it was.'

const [compiler, before, after] = process.argv.slice(2)
if (!after) throw new Error('usage: kernel-change.mjs COMPILER BEFORE AFTER')

const sources = folder => existsSync(folder) ? readdirSync(folder).filter(name => name.endsWith('.ospml')).sort() : []
const code = (node, leftOut = () => false) => JSON.stringify(node, (key, value) => NOT_CODE.has(key) || leftOut(value) ? undefined : value)
const parsed = file => JSON.parse(execFileSync(compiler, ['--ast-json', file], { encoding: 'utf8', maxBuffer: 1 << 28 }))

/** The declarations of a module by name, each with the lines it stands on. */
function read(folder, name) {
  if (!sources(folder).includes(name)) return undefined
  const file = join(folder, name)
  const tree = parsed(file)
  const lines = readFileSync(file, 'utf8').split('\n')
  const all = declarations(tree.program).sort((a, b) => a.from - b.from)
  all.forEach((one, at) => { one.to = all[at + 1]?.from ?? lines.length })
  const named = Map.groupBy(all, one => one.name)
  return { code: code(tree), lines, named, rest: code(tree, declared) }
}

/** A function, a constant or a type of a module, by its name. */
const declared = node => {
  const own = node?.declaration ?? (node?.kind === 'Type' ? node : undefined)
  return typeof own?.name === 'string' && own.position ? own : undefined
}

function declarations(node) {
  if (!node || typeof node !== 'object') return []
  const own = declared(node)
  return own ? [{ name: own.name, from: own.position.line - 1, code: code(node) }] : Object.values(node).flatMap(declarations)
}

const text = (module, all) => all.map(one => module.lines.slice(one.from, one.to).join('\n')).join('\n')
const same = (a, b) => a?.map(one => one.code).join() === b?.map(one => one.code).join()

/** The new module with the declaration `name` as it was. */
function putBack(old, now, name) {
  const [first, ...others] = now.named.get(name)
  const gone = new Set(others.flatMap(one => span(one)))
  const lines = now.lines.map((line, at) => at === first.from ? text(old, old.named.get(name)) : span(first).includes(at) || gone.has(at) ? undefined : line)
  return lines.filter(line => line !== undefined).join('\n')
}
const span = one => Array.from({ length: one.to - one.from }, (_, at) => one.from + at)

const run = (command, args) => new Promise(done => execFile(command, args, { encoding: 'utf8', maxBuffer: 1 << 28, timeout: TOO_LONG },
  (error, stdout) => done({ failed: error !== null, stdout })))

/** Whether a test of the new kernel fails once `files` replace the new sources. Undefined when they don't compile together. */
async function noticed(files) {
  const root = mkdtempSync(join(tmpdir(), 'osprey-kernel-old-'))
  try {
    for (const folder of ['src', 'tests']) cpSync(join(after, folder), join(root, folder), { recursive: true })
    for (const [name, source] of files) writeFileSync(join(root, 'src', name), source)
    const built = await run(compiler, [join(root, 'tests'), '--compile', '-o', join(root, 'suite')])
    if (built.failed) return undefined
    return /^not ok /m.test((await run(join(root, 'suite'), [])).stdout)
  } finally { rmSync(root, { recursive: true, force: true }) }
}

/** What each declaration that stands in both kernels, and differs, was. */
function parts([name, old, now]) {
  if (!old || !now) return []
  const both = [...now.named.keys()].filter(key => old.named.has(key) && !same(old.named.get(key), now.named.get(key)))
  return both.map(key => ({ what: `${name}: ${key}`, files: [[name, putBack(old, now, key)]] }))
}

const modules = [...new Set([...sources(join(before, 'src')), ...sources(join(after, 'src'))])]
const changed = modules.filter(name => !UNTRUSTED.has(name))
  .map(name => [name, read(join(before, 'src'), name), read(join(after, 'src'), name)])
  .filter(([, old, now]) => old?.code !== now?.code)
const whole = { what: 'the kernel as it was', files: changed.filter(([, old]) => old).map(([name, old]) => [name, old.lines.join('\n')]) }

async function every(list) {
  const answers = new Map()
  const queue = [...list]
  const worker = async () => { for (let one = queue.shift(); one; one = queue.shift()) answers.set(one.what, await noticed(one.files)) }
  await Promise.all(Array.from({ length: Math.min(queue.length, Math.max(1, availableParallelism() >> 1)) }, worker))
  return answers
}

if (changed.length === 0) console.log('kernel change: no trusted module changed')
else {
  const answers = await every([...changed.flatMap(parts), whole])
  const missed = [...answers].filter(([what, answer]) => answer === false && what !== whole.what).map(([what]) => what)
  // A declaration that doesn't compile the way it was is left to the whole kernel's answer.
  const around = changed.some(([, old, now]) => old && now && old.rest !== now.rest)
  const undecided = around || [...answers.values()].includes(undefined) || answers.size === 1
  const held = missed.length === 0 && (!undecided || answers.get(whole.what) === true)
  const names = changed.map(([name]) => name).join(', ')
  if (held) console.log(`kernel change: ${names} changed, and the tests refuse what was there before`)
  else {
    const why = missed.length > 0 ? `no test fails with ${missed.join(' or ')} as it was` : 'no test that compiles against the kernel as it was fails on it'
    console.error(`FAIL: ${names} changed in the trusted kernel, and ${why}. ${HOW}`)
    process.exitCode = 1
  }
}
