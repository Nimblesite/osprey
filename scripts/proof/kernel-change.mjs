// [PROOF-KERNEL-ATTACK] A change to the trusted code of the proof kernel comes with a test that attacks it.
// Compares two copies of kernel/ by the compiler's syntax trees, so comments, layout, the order of the conditions around
// one `&&` or `||`, another name for the same function, and a piece of a function that moved into a function of its own are
// no change. Then it puts each part of a changed declaration back by itself, every condition that went or came included,
// takes each check out of a new declaration, compiles the kernel's own tests against that, and asks for one that fails: a
// test that can't tell the part from what it replaced says nothing about it, however many there are. A part that doesn't
// compile alone goes back with the fewest others that it needs, never with all that changed.
// Usage: node scripts/proof/kernel-change.mjs COMPILER BEFORE AFTER
//        node scripts/proof/kernel-change.mjs COMPILER --each KERNEL [FILE...]
// The second form takes every condition and every refusal out of the kernel once, and names those that no test misses and
// those that it found no way to take out.
import { execFile, execFileSync, spawn } from 'node:child_process'
import { cpSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { availableParallelism, tmpdir } from 'node:os'
import { join } from 'node:path'
import { createInterface } from 'node:readline'

// The example's entry and the recorded exports; every other module of kernel/src decides what is proved.
const UNTRUSTED = new Set(['main.ospml', 'fixtures.ospml'])
const NOT_CODE = new Set(['position', 'doc', 'inner_doc', 'comments'])
const TOO_LONG = 300_000
const HOW = 'Add a test that declares what a wrong version of this change would accept, and checks that the kernel refuses it, ' +
  'the way tests/strings_untrusted.ospml does. It must fail on the kernel as it was.'

const [compiler, before, after, ...only] = process.argv.slice(2)
if (!after) throw new Error('usage: kernel-change.mjs COMPILER BEFORE AFTER, or COMPILER --each KERNEL [MODULE...]')

const sources = folder => existsSync(folder) ? readdirSync(folder).filter(name => name.endsWith('.ospml')).sort() : []
const code = node => JSON.stringify(node, (key, value) => NOT_CODE.has(key) ? undefined : value)
const parsed = file => JSON.parse(execFileSync(compiler, ['--ast-json', file], { encoding: 'utf8', maxBuffer: 1 << 28, stdio: 'pipe' }))

/** The declarations of a kernel by module and name, each with the lines it stands on. */
function read(folder) {
  const kernel = { files: new Map(), named: new Map(), rest: new Map() }
  for (const file of sources(join(folder, 'src')).filter(name => !UNTRUSTED.has(name))) {
    const tree = parsed(join(folder, 'src', file))
    const lines = readFileSync(join(folder, 'src', file), 'utf8').split('\n')
    kernel.files.set(file, lines)
    kernel.rest.set(file, code(around(tree)))
    const all = declarations(tree.program).sort((a, b) => a.from - b.from)
    all.forEach((one, at) => { one.to = all[at + 1]?.from ?? lines.length; one.file = file })
    for (const one of all.filter(one => one.name)) kernel.named.set(keyOf(one), [...kernel.named.get(keyOf(one)) ?? [], one])
  }
  return kernel
}
const keyOf = one => `${one.module}::${one.name}`
const nameOf = key => key.slice(key.lastIndexOf('::') + 2)
const moduleOf = key => key.slice(0, key.lastIndexOf('::'))

/** A function, a constant or a type of a module, by its name. */
const declared = node => {
  const own = node?.declaration ?? (node?.kind === 'Type' ? node : undefined)
  return typeof own?.name === 'string' && own.position ? own : undefined
}

/** A module without its declarations. */
const around = node => Array.isArray(node) ? node.filter(one => !declared(one)).map(around)
  : node && typeof node === 'object' ? Object.fromEntries(Object.entries(node).map(([key, value]) => [key, around(value)])) : node

/** The declarations of a tree, and without a name the line on which each module begins. */
function declarations(node, module = '') {
  if (!node || typeof node !== 'object') return []
  const own = declared(node)
  if (own) return [{ name: own.name, module, from: own.position.line - 1, node }]
  const within = node.kind === 'Module' ? node.path.segments.map(one => one._0 ?? one).join('::') : module
  return [...node.kind === 'Module' ? [{ module: within, from: node.position.line - 1 }] : [], ...Object.values(node).flatMap(one => declarations(one, within))]
}

const inside = node => node && typeof node === 'object' ? [node, ...Object.values(node).flatMap(inside)] : []
const isName = (node, names) => node?.kind === 'Identifier' && names.has(node._0)

// A piece that moved into a function of its own ----------------------------------------------------------------------

/** `tree` with each name of `values` replaced by what it stands for. */
const filled = (tree, values) => rebuilt(tree, node => isName(node, values) ? values.get(node._0) : undefined)

/** `tree` with every node for which `change` has an answer replaced by it, from the leaves up. */
function rebuilt(tree, change) {
  if (!tree || typeof tree !== 'object') return tree
  const own = Array.isArray(tree) ? tree.map(node => rebuilt(node, change))
    : Object.fromEntries(Object.entries(tree).map(([key, value]) => [key, rebuilt(value, change)]))
  return change(own) ?? own
}

const BINDS = new Set(['Lambda', 'Let', 'Binding', 'Constructor', 'List', 'Block', 'Type', 'Update', 'Or'])

/** The functions of `own` that `other` doesn't have and that a call can be replaced by: no recursion, and no name bound
 * inside that an argument could mean something else by. */
function movedOut(own, other, module) {
  const found = new Map()
  for (const [key, all] of [...own.named].filter(([key]) => moduleOf(key) === module)) {
    const [name, value] = [nameOf(key), all[0].node.declaration]
    if (all.length > 1 || other.named.has(key) || value?.kind !== 'Function' || !value.parameters.length) continue
    const nodes = inside(value.body)
    if (nodes.some(node => BINDS.has(node.kind) || isName(node, new Set([name])))) continue
    const parameters = value.parameters.map(one => one.name)
    const free = nodes.filter(node => node.kind === 'Identifier' && !parameters.includes(node._0)).map(node => node._0)
    found.set(name, { parameters, body: value.body, free })
  }
  return found
}

const calledIn = (node, moved) => node.kind === 'Call' && node.function?.kind === 'Identifier' && node.named_arguments.length === 0
  ? moved.get(node.function._0) : undefined

/** What a declaration says, whatever the order of its conditions and wherever its pieces stand. */
function meaning(node, moved) {
  const taken = new Set(inside(node).filter(one => one.kind !== 'Identifier').flatMap(one => [one.name, one._0]))
  const inlined = rebuilt(node, call => {
    const own = calledIn(call, moved)
    return own?.free.every(name => !taken.has(name)) && own.parameters.length === call.arguments?.length && own
      ? filled(own.body, new Map(own.parameters.map((name, at) => [name, call.arguments[at]]))) : undefined
  })
  return code(ordered(inlined))
}

const isChain = node => node?.kind === 'Binary' && (node.op === '&&' || node.op === '||')
/** The conditions that `op` connects. */
const chain = (node, op) => isChain(node) && node.op === op ? [...chain(node.left, op), ...chain(node.right, op)] : [node]
/** A tree whose conditions stand in one order. */
const ordered = node => isChain(node) ? { op: node.op, all: chain(node, node.op).map(part => code(ordered(part))).sort() }
  : Array.isArray(node) ? node.map(ordered)
    : node && typeof node === 'object' ? Object.fromEntries(Object.entries(node).map(([key, value]) => [key, ordered(value)])) : node

/** Whether both kernels say the same under `key`. */
function same(old, now, key) {
  const said = (all, own) => all.map(one => meaning(one.node, own)).join()
  const [a, b] = [old.named.get(key), now.named.get(key)]
  return said(a, NONE) === said(b, NONE) || said(a, movedOut(old, now, moduleOf(key))) === said(b, movedOut(now, old, moduleOf(key)))
}
const NONE = new Map()

// The same function under another name --------------------------------------------------------------------------------

const wordsOf = source => source.match(/\w+|[^\w\s]/g) ?? []
/** How much of two texts is the same words, from 0 to 1. */
function alike(a, b) {
  const left = Map.groupBy(wordsOf(b), word => word)
  const shared = wordsOf(a).filter(word => left.get(word)?.pop() !== undefined)
  return 2 * shared.length / (wordsOf(a).length + wordsOf(b).length)
}

/** The functions that went, each with the one of its module that came and says the most of what it said. */
function renamed(old, now) {
  const only = (own, other) => [...own.named.keys()].filter(key => !other.named.has(key))
  const pairs = only(old, now).flatMap(gone => only(now, old).filter(came => moduleOf(came) === moduleOf(gone))
    .map(came => ({ gone, came, share: alike(text(old, gone), text(now, came)) }))).filter(pair => pair.share > SAME_FUNCTION).sort((a, b) => b.share - a.share)
  const taken = new Set()
  return pairs.filter(({ gone, came }) => !taken.has(gone) && !taken.has(came) && taken.add(gone) && taken.add(came))
}
const SAME_FUNCTION = 0.5

/** The kernel in `folder` with the names that `now` has for the same functions. */
function underNewNames(folder, now) {
  const old = read(folder)
  const pairs = renamed(old, now)
  if (pairs.length === 0) return old
  const copy = join(trial, 'before')
  cpSync(join(folder, 'src'), join(copy, 'src'), { recursive: true })
  for (const [file, lines] of old.files) writeFileSync(join(copy, 'src', file), pairs.reduce((source, pair) => withName(source, old, file, pair), lines.join('\n')))
  return read(copy)
}

function withName(source, old, file, { gone, came }) {
  const elsewhere = source.replaceAll(new RegExp(`\\b${gone}\\b`, 'g'), came)
  return old.named.get(gone)[0].file === file ? elsewhere.replaceAll(new RegExp(`(?<!::)\\b${nameOf(gone)}\\b`, 'g'), nameOf(came)) : elsewhere
}

// Putting one part back -----------------------------------------------------------------------------------------------

const text = (kernel, key) => kernel.named.get(key).map(one => kernel.files.get(one.file).slice(one.from, one.to).join('\n')).join('\n')

/** The files of `now` with other text for the declarations that `changes` names. One that `now` lacks goes to the top of
 * its module, and its whole file comes back when no module of that name is left. */
function withTexts(now, changes, old) {
  const files = new Map([...now.files].map(([file, lines]) => [file, [...lines]]))
  for (const key of changes.keys()) for (const one of now.named.get(key) ?? []) files.get(one.file).fill(undefined, one.from, one.to)
  const order = [...changes].sort(([a], [b]) => now.named.has(b) - now.named.has(a))
  for (const [key, source] of order) {
    const at = (now.named.get(key) ?? topOf(now, moduleOf(key)))?.[0]
    if (!at) { files.set(`gone_${old.named.get(key)[0].file}`, old.files.get(old.named.get(key)[0].file)); continue }
    const lines = files.get(at.file)
    lines[at.from] = now.named.has(key) ? source : [source, lines[at.from]].filter(line => line !== undefined).join('\n')
    if (old?.named.has(key)) lines[0] = withImports(lines[0], now.files.get(at.file), old.files.get(old.named.get(key)[0].file))
  }
  return [...files].map(([file, lines]) => [file, lines.filter(line => line !== undefined).join('\n')])
}
const topOf = (kernel, module) => [...kernel.named].filter(([key]) => moduleOf(key) === module).map(([, all]) => all).sort(([a], [b]) => a.from - b.from)[0]

/** What a file imports, one name each. */
const imports = lines => lines.flatMap((line, at) => {
  const from = /^import (\S+)$/.exec(line)?.[1]
  const names = lines.slice(at + 1, lines.findIndex((next, to) => to > at && !/^\s+\S/.test(next))).join(' ').trim()
  return !from ? [] : names ? names.split(/\s+/).map(name => `import ${from}\n    ${name}`) : [`import ${from}`]
})
/** The first line of a file followed by the imports that it had and lost. */
const withImports = (line, now, old) => [line, ...imports(old).filter(one => !imports(now).includes(one) && !line.includes(one))].join('\n')

/** Reads modules that may not parse. */
const trial = mkdtempSync(join(tmpdir(), 'osprey-kernel-part-'))
process.on('exit', () => rmSync(trial, { recursive: true, force: true }))
/** The tree of a declaration with `source` for its text. */
function understood(kernel, key, source) {
  const file = join(trial, 'part.ospml')
  writeFileSync(file, new Map(withTexts(kernel, new Map([[key, source]]))).get(kernel.named.get(key)[0].file))
  try { return declarations(parsed(file).program).filter(one => one.name && keyOf(one) === key).map(one => code(one.node)).join() } catch { return undefined }
}

/** Where a word or a sign begins or ends in `source`. */
const edges = source => [...source.matchAll(/\w+|[^\w\s]/g)].flatMap(found => [found.index, found.index + found[0].length])

/** The first answer of `attempt` for one of `list`. */
const first = (list, attempt) => { for (const one of list) { const found = attempt(one); if (found) return found } }

/** The conditions of a declaration that stand beside another one: each with its text, and the declaration without it.
 * The parser says where a condition ends: the tree without that text lacks the condition and nothing else. */
function conditions(kernel, key) {
  const [one, ...others] = kernel.named.get(key)
  if (others.length > 0) return []
  const own = text(kernel, key)
  const line = own.split('\n').reduce((all, line) => [...all, all.at(-1) + line.length + 1], [0])
  return inside(one.node).filter(isChain).flatMap(node => {
    const sign = line[node.position.line - 1 - one.from] + node.position.column
    const without = side => code(rebuilt(one.node, own => code(own) === code(node) ? own[side] : undefined))
    const cut = (start, end, kept, value, condition) => {
      const source = own.slice(0, start) + own.slice(end)
      return understood(kernel, key, source) === without(kept) ? { op: node.op, code: code(condition), value: value.trim(), source } : undefined
    }
    return [first(edges(own).filter(end => end > sign + 2), end => cut(sign, end, 'left', own.slice(sign + 2, end), node.right)),
      first(edges(own).filter(start => start < sign).reverse(), start => cut(start, sign + 2, 'right', own.slice(start, sign), node.left))].filter(Boolean)
  }).filter(one => !isChain(JSON.parse(one.code)) || JSON.parse(one.code).op !== one.op)
}

const node = (tree, path) => path.reduce((at, key) => at?.[key], tree)
/** The keys that lead to the outermost chain that holds `condition`. */
function place(tree, condition, path = []) {
  if (!tree || typeof tree !== 'object') return undefined
  if (isChain(tree) && chain(tree, tree.op).some(part => code(part) === condition)) return path
  return first(Object.keys(tree), key => place(tree[key], condition, [...path, key]))
}
const putAt = (tree, [key, ...rest], value) => key === undefined ? value
  : Array.isArray(tree) ? tree.map((one, at) => String(at) === key ? putAt(one, rest, value) : one) : { ...tree, [key]: putAt(tree[key], rest, value) }

/** The declaration with a condition that it lost, beside the ones that took its place. */
function regained(old, now, key, lost) {
  const [one] = now.named.get(key)
  const path = place(old.named.get(key)[0].node, lost.code)
  const held = path && node(one.node, path)
  if (!held) return undefined
  const own = text(now, key)
  const wanted = code(putAt(one.node, path, { kind: 'Binary', op: lost.op, left: held, right: JSON.parse(lost.code) }))
  const marks = [...new Set(edges(own))]
  const ends = marks.filter(at => own[at] === '\n' || at === own.trimEnd().length)
  const pairs = [...ends, ...marks].flatMap(end => marks.filter(start => start < end).map(start => [start, end]))
  return first(pairs, ([start, end]) => {
    const source = `${own.slice(0, start)}(${own.slice(start, end)}) ${lost.op} (${lost.value})${own.slice(end)}`
    return understood(now, key, source) === wanted ? source : undefined
  })
}

/** What differs between two texts, word by word: each run of `now` with what `old` had in its place. */
function differences(old, now) {
  const words = source => source.match(/\s+|\w+|[^\w\s]/g) ?? []
  const [a, b] = [words(old), words(now)]
  const long = Array.from({ length: a.length + 1 }, () => new Uint16Array(b.length + 1))
  for (let i = a.length - 1; i >= 0; i--) for (let j = b.length - 1; j >= 0; j--) long[i][j] = a[i] === b[j] ? long[i + 1][j + 1] + 1 : Math.max(long[i + 1][j], long[i][j + 1])
  const runs = []
  for (let i = 0, j = 0, open = true; i < a.length || j < b.length;) {
    if (i < a.length && j < b.length && a[i] === b[j]) { runs.push([a[i], b[j]]); i++; j++; open = true; continue }
    if (open) { runs.push(['', '']); open = false }
    if (j >= b.length || (i < a.length && long[i + 1][j] >= long[i][j + 1])) runs.at(-1)[0] += a[i++]
    else runs.at(-1)[1] += b[j++]
  }
  return runs
}

const run = (command, args) => new Promise(done => execFile(command, args, { encoding: 'utf8', maxBuffer: 1 << 28, timeout: TOO_LONG },
  (error, stdout) => done({ failed: error !== null, stdout })))

/** What `ask` says about the new kernel and its tests with `files` for its sources. */
async function tried(files, ask) {
  const root = mkdtempSync(join(tmpdir(), 'osprey-kernel-old-'))
  try {
    for (const folder of ['src', 'tests']) cpSync(join(after, folder), join(root, folder), { recursive: true })
    for (const name of files.length > 0 ? sources(join(root, 'src')).filter(name => !UNTRUSTED.has(name)) : []) rmSync(join(root, 'src', name))
    for (const [name, source] of files) writeFileSync(join(root, 'src', name), source)
    return await ask(root)
  } finally { rmSync(root, { recursive: true, force: true }) }
}

/** Whether a test of the new kernel fails once `files` replace the new sources. Undefined when they don't compile together. */
const noticed = files => tried(files, async root => {
  const built = await run(compiler, [join(root, 'tests'), '--compile', ...QUICKLY, '-o', join(root, 'suite')])
  return built.failed ? undefined : fails(join(root, 'suite'))
})
// Most of a compilation is optimisation, and it doesn't pay for a program that runs once.
const QUICKLY = ['--debug', '--debug-info=none', '--debug-opt=none', '--debug-memory=off']

/** Whether a suite fails. The first failed test ends it. */
const fails = suite => new Promise(done => {
  const running = spawn(suite, [], { stdio: ['ignore', 'pipe', 'ignore'], timeout: TOO_LONG })
  createInterface({ input: running.stdout }).on('line', line => { if (line.startsWith('not ok ')) running.kill() })
  running.on('close', status => done(status !== 0))
})
const compiles = files => tried(files, async root => !(await run(compiler, [join(root, 'tests'), '--check'])).failed)

/** The declarations that went and that `source`, in the module of `key`, can't do without. */
function needed(old, now, key, source, found = new Map()) {
  for (const gone of [...old.named.keys()].filter(gone => !now.named.has(gone) && !found.has(gone) && speaksOf(source, moduleOf(key), gone))) {
    found.set(gone, text(old, gone))
    needed(old, now, gone, text(old, gone), found)
  }
  return found
}
const speaksOf = (source, module, key) => new RegExp(['', module].includes(moduleOf(key)) ? `\\b${nameOf(key)}\\b` : `\\b${key}\\b`).test(source)
const withPart = (old, now, key, source) => withTexts(now, new Map([[key, source], ...needed(old, now, key, source)]), old)

/** The parts of a changed declaration, each put back by itself. */
function pieces(old, now, key) {
  const what = shown(now, key)
  const put = (part, source) => ({ what: `${what}${part}`, key, files: withPart(old, now, key, source) })
  const [was, is] = [conditions(old, key), conditions(now, key)]
  const has = (all, one) => all.some(other => other.code === one.code)
  const standing = new Set(inside(now.named.get(key)[0].node).map(one => code(one)))
  const lost = was.filter(one => !has(is, one) && !standing.has(one.code)).map(one => [one, regained(old, now, key, one)])
  const gained = is.filter(one => !has(was, one)).map(one => put(` without \`${one.value}\``, one.source))
  return [{ ...put('', text(old, key)), whole: true }, ...lost.filter(([, source]) => source).map(([one, source]) => put(` with \`${one.value}\``, source)),
    ...gained, ...wordings(old, now, key, put)]
}

/** The places where the words of a changed declaration differ, each put back by itself. */
function wordings(old, now, key, put) {
  const runs = differences(text(old, key), text(now, key))
  const back = ats => runs.map(([a, b], at) => ats.includes(at) ? a : b).join('')
  const own = now.named.get(key).map(one => code(one.node)).join()
  const words = runs.map(([a, b], at) => a === b || understood(now, key, back([at])) === own ? -1 : at).filter(at => at >= 0)
  const each = words.map(at => ({ ...put(` with \`${runs[at][0].trim()}\` for \`${runs[at][1].trim()}\``, back([at])), at, back, put }))
  return words.length > 1 ? each : []
}

/** A declaration as its file and its name say, with its module where the file has several. */
function shown(kernel, key) {
  const [{ file }] = kernel.named.get(key)
  const modules = new Set([...kernel.named].filter(([, [one]]) => one.file === file).map(([key]) => moduleOf(key)).filter(Boolean))
  return `${file}: ${modules.size > 1 ? key : nameOf(key)}`
}

/** The parts of a declaration that don't compile by themselves, put back together. */
function together(list, answers) {
  const tried = [...Map.groupBy(list.filter(one => one.back), one => one.key).values()]
  const left = tried.map(all => [all, all.filter(one => answers.get(one.what) === undefined)])
  return left.filter(([all, some]) => some.length > 0 && some.length < all.length)
    .map(([, all]) => all[0].put(' with its parts that need each other', all[0].back(all.map(one => one.at))))
}

/** The answer for a declaration that doesn't compile as it was among the new ones: it goes back with the fewest of the
 * other changed ones that make it compile. */
async function withFewest(old, now, key, changed) {
  const back = keys => withTexts(now, new Map(keys.flatMap(one => [[one, text(old, one)], ...needed(old, now, one, text(old, one))])), old)
  if (!await compiles(back(changed))) return undefined
  let kept = changed
  for (const one of changed.filter(one => one !== key)) {
    const fewer = kept.filter(other => other !== one)
    if (await compiles(back(fewer))) kept = fewer
  }
  return noticed(back(kept))
}

/** The answer for the first way of taking a part out that compiles. */
async function answered({ files, ways = [files] }) {
  for (const way of ways) {
    const answer = await noticed(way)
    if (answer !== undefined) return answer
  }
}

async function every(list) {
  const answers = new Map()
  const queue = [...list]
  const told = one => before === '--each' && console.error(`${answers.size} of ${list.length}: ${answers.get(one.what)} ${one.what}`)
  const worker = async () => { for (let one = queue.shift(); one; one = queue.shift()) { answers.set(one.what, await answered(one)); told(one) } }
  await Promise.all(Array.from({ length: Math.min(queue.length, Math.max(1, before === '--each' ? availableParallelism() : availableParallelism() >> 1)) }, worker))
  return answers
}

/** The declarations that came and are not a piece of one that says what it said. */
function came(old, now, changed) {
  const fresh = [...now.named.keys()].filter(key => !old.named.has(key))
  const uses = (from, key) => from !== key && speaksOf(text(now, from), moduleOf(from), key)
  const callers = key => [...now.named.keys()].filter(from => uses(from, key))
  const piece = key => movedOut(now, old, moduleOf(key)).has(nameOf(key)) && !callers(key).some(from => changed.includes(from) || fresh.includes(from))
  const entry = existsSync(join(before, 'src/main.ospml')) ? readFileSync(join(before, 'src/main.ospml'), 'utf8') : ''
  const entered = [...old.named.keys()].filter(key => !now.named.has(key) && speaksOf(entry, undefined, key))
  return { fresh: fresh.filter(key => !piece(key)), uncalled: [...entered, ...fresh.filter(key => callers(key).length === 0)] }
}

async function compared() {
  const now = read(after)
  const old = underNewNames(before, now)
  const changed = [...now.named.keys()].filter(key => old.named.has(key) && !same(old, now, key))
  const { fresh, uncalled } = came(old, now, changed)
  const files = [...new Set([...old.rest.keys(), ...now.rest.keys()])].sort()
  const around = files.filter(file => old.rest.get(file) !== now.rest.get(file))
  const names = [...new Set([...[...changed, ...fresh].map(key => now.named.get(key)[0].file), ...around])].sort().join(', ')
  if (!names) return console.log('kernel change: the trusted modules say what they said')
  const list = [...changed.flatMap(key => pieces(old, now, key)), ...fresh.flatMap(key => weaker(now, key))]
  // What stands around the declarations, and a new one that no trusted code calls or a gone one that
  // the entry called, are left to the whole kernel's answer.
  const whole = around.length > 0 || uncalled.length > 0 ? [{ what: `${names} all together`, files: [...old.files].map(([file, lines]) => [file, lines.join('\n')]), whole: true }] : []
  const alone = await every([...list, ...whole])
  for (const one of list.filter(one => one.whole && alone.get(one.what) === undefined)) alone.set(one.what, await withFewest(old, now, one.key, changed))
  judge(names, new Map([...alone, ...await every(together(list, alone))]), [...list, ...whole].filter(one => one.whole).map(one => one.what))
}

/** Every part needs a test that misses it, and every declaration needs an answer. */
function judge(names, answers, wholes) {
  const missed = [...answers].filter(([, answer]) => answer === false).map(([what]) => what)
  const open = wholes.filter(what => answers.get(what) === undefined)
  if (missed.length + open.length === 0) return console.log(`kernel change: ${names} changed, and the tests refuse what was there before (${answers.size} parts)`)
  const why = missed.length > 0 ? `no test fails with ${missed.join(' or ')} as it was` : `the tests don't compile with ${open.join(' or ')} as it was, so none of them can tell the two apart`
  console.error(`FAIL: ${names} changed in the trusted kernel, and ${why}. ${HOW}`)
  process.exitCode = 1
}

/** What takes one check out of a declaration: a condition gone, a refusal whose condition always holds, or a branch that
 * refuses and now accepts. */
function weaker(kernel, key) {
  const put = source => withTexts(kernel, new Map([[key, source]]))
  const single = [...conditions(kernel, key).map(one => ({ value: `\`${one.value}\``, source: one.source })), ...always(kernel, key)]
  return [...single.map(({ value, source }) => ({ what: `${shown(kernel, key)} without ${value}`, files: put(source) })),
    ...branches(kernel, key).map(({ value, texts }) => ({ what: `${shown(kernel, key)} without ${value}`, ways: texts.map(put) }))]
}
const isError = node => node?.kind === 'TypeConstructor' && node.name === 'Error'
const refuses = node => node.kind === 'Match' && node.arms.length === 2 && node.arms.every(arm => arm.pattern?._0?.kind === 'Bool') && node.arms.filter(arm => isError(arm.body)).length === 1

/** Where a declaration refuses unless something holds: by a match, or by a call of a function that does nothing else. */
function always(kernel, key) {
  const [{ node: tree }] = kernel.named.get(key)
  const own = text(kernel, key)
  const matches = inside(tree).filter(refuses).map(match => ({ match, holds: match.arms.find(arm => !isError(arm.body)).pattern._0._0, held: match.value, field: 'value', sign: /\bmatch\b/g }))
  const calls = inside(tree).filter(node => node.kind === 'Call' && gates(kernel).has(node.function?._0) && node.arguments[0]?.kind !== 'Bool')
    .map(match => ({ match, holds: true, held: match.arguments[0], sign: new RegExp(`\\b${match.function._0}\\s*\\(`, 'g') }))
  return [...matches, ...calls].flatMap(({ match, holds, field, sign }) => {
    const constant = { kind: 'Bool', _0: holds }
    const changed = field ? { ...match, value: constant } : { ...match, arguments: [constant, ...match.arguments.slice(1)] }
    const wanted = code(rebuilt(tree, node => code(node) === code(match) ? changed : undefined))
    const starts = [...own.matchAll(sign)].map(found => found.index + found[0].length)
    const found = first(starts, start => first(edges(own).filter(end => end > start), end => {
      const source = `${own.slice(0, start)} ${holds}${own.slice(end)}`
      return understood(kernel, key, source) === wanted ? { value: `the refusal unless \`${own.slice(start, end).trim()}\` is ${holds}`, source } : undefined
    }))
    return found ? [found] : []
  })
}

/** The functions that refuse unless their first argument holds. */
const gates = kernel => new Set([...kernel.named].filter(([, [one]]) => refuses(one.node.declaration?.body ?? {}) &&
  one.node.declaration.body.value._0 === one.node.declaration.parameters?.[0]?.name).map(([key]) => nameOf(key)))

const ARM = /^(\s*)(.*?=>)\s*(.+)$/
/** The branches that refuse, each with texts in which it accepts: with what another branch answers, or with anything that
 * the declaration has at hand. One that hands on a refusal it was given is judged where that refusal is made. */
function branches(kernel, key) {
  const lines = text(kernel, key).split('\n')
  const names = kernel.named.get(key)[0].node.declaration?.parameters?.map(one => one.name) ?? []
  const wins = [...new Set(lines.flatMap(line => line.match(/Success ?\(value = .*\)/) ?? []))]
  return lines.flatMap((line, at) => {
    const [, indent, head, body] = ARM.exec(line) ?? []
    const refused = /^Error ?\(/.test(body)
    if (!(refused && !/^(Error|true|false)\b/.test(head)) && body !== 'false') return []
    const answers = refused ? [...siblings(lines, at, indent), ...wins, ...names.map(name => `Success(value = ${name})`)] : ['true']
    return [{ value: `the refusal in \`${line.trim()}\``, texts: answers.map(answer => lines.with(at, `${indent}${head} ${answer}`).join('\n')) }]
  })
}

/** What the branches of the same match answer on their own line, other than a refusal. */
function siblings(lines, at, indent) {
  const outside = line => line.trim() !== '' && line.search(/\S/) < indent.length
  const from = lines.findLastIndex((line, to) => to < at && outside(line))
  const to = lines.findIndex((line, to) => to > at && outside(line))
  const arms = lines.slice(from + 1, to < 0 ? undefined : to).map(line => ARM.exec(line)).filter(arm => arm?.[1] === indent)
  return arms.map(arm => arm[3]).filter(body => !/^Error ?\(/.test(body))
}

async function dropped() {
  if (await noticed([]) !== false) throw new Error('the kernel\'s own tests must compile and pass before a check is taken out')
  const kernel = read(after)
  const list = [...kernel.named.keys()].filter(key => only.length === 0 || only.includes(kernel.named.get(key)[0].file)).flatMap(key => weaker(kernel, key))
  const answers = [...await every(list)]
  const those = answer => answers.filter(one => one[1] === answer).map(([what]) => what)
  console.log([...those(false).map(what => `no test fails: ${what}`), ...those(undefined).map(what => `can't be taken out: ${what}`),
    `${answers.length} checks taken out, ${those(false).length} not missed, ${those(undefined).length} don't compile`].join('\n'))
  process.exitCode = those(false).length > 0 ? 1 : 0
}

await (before === '--each' ? dropped() : compared())
