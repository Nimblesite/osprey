// [PROOF-KERNEL-ATTACK] A change to the trusted code of the proof kernel comes with a test that attacks it.
// Compares two copies of kernel/ by the compiler's syntax trees, so comments, layout, the order of the conditions around
// one `&&` or `||`, and a piece of a function that moved into a function of its own are no change. Then it puts each part
// of a changed declaration back by itself, every condition that went or came included, compiles the kernel's own tests
// against that, and asks for one that fails: a test that can't tell the part from what it replaced says nothing about it,
// however many there are.
// Usage: node scripts/proof/kernel-change.mjs COMPILER BEFORE AFTER
//        node scripts/proof/kernel-change.mjs COMPILER --each KERNEL [MODULE...]
// The second form takes every condition and every refusal out of the kernel once, and names those that no test misses.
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

const [compiler, before, after, ...only] = process.argv.slice(2)
if (!after) throw new Error('usage: kernel-change.mjs COMPILER BEFORE AFTER, or COMPILER --each KERNEL [MODULE...]')

const sources = folder => existsSync(folder) ? readdirSync(folder).filter(name => name.endsWith('.ospml')).sort() : []
const code = node => JSON.stringify(node, (key, value) => NOT_CODE.has(key) ? undefined : value)
const parsed = file => JSON.parse(execFileSync(compiler, ['--ast-json', file], { encoding: 'utf8', maxBuffer: 1 << 28, stdio: 'pipe' }))

/** The declarations of a module by name, each with the lines it stands on. */
function read(folder, name) {
  if (!sources(folder).includes(name)) return undefined
  const file = join(folder, name)
  const tree = parsed(file)
  const lines = readFileSync(file, 'utf8').split('\n')
  const all = declarations(tree.program).sort((a, b) => a.from - b.from)
  all.forEach((one, at) => { one.to = all[at + 1]?.from ?? lines.length })
  const named = Map.groupBy(all, one => one.name)
  return { code: code(tree), lines, named, rest: code(around(tree)) }
}

/** A function, a constant or a type of a module, by its name. */
const declared = node => {
  const own = node?.declaration ?? (node?.kind === 'Type' ? node : undefined)
  return typeof own?.name === 'string' && own.position ? own : undefined
}

/** A module without its declarations. */
const around = node => Array.isArray(node) ? node.filter(one => !declared(one)).map(around)
  : node && typeof node === 'object' ? Object.fromEntries(Object.entries(node).map(([key, value]) => [key, around(value)])) : node

function declarations(node) {
  if (!node || typeof node !== 'object') return []
  const own = declared(node)
  return own ? [{ name: own.name, from: own.position.line - 1, node }] : Object.values(node).flatMap(declarations)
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
function movedOut(own, other) {
  const found = new Map()
  for (const [name, all] of own?.named ?? []) {
    const value = all[0].node.declaration
    if (all.length > 1 || other?.named.has(name) || value?.kind !== 'Function' || !value.parameters.length) continue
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

/** Whether the declarations `a` of `old` and `b` of `now` say the same. */
function same(a, b, moved) {
  const said = (all, own) => all.map(one => meaning(one.node, own)).join()
  return a && b && (said(a, NONE) === said(b, NONE) || said(a, moved.old) === said(b, moved.now))
}
const NONE = new Map()

// Putting one part back -----------------------------------------------------------------------------------------------

const text = (module, all) => all.map(one => module.lines.slice(one.from, one.to).join('\n')).join('\n')

/** The module `now` with other text for its declaration `name`. */
function withText(now, name, source) {
  const [first, ...others] = now.named.get(name)
  const gone = new Set([first, ...others].flatMap(one => Array.from({ length: one.to - one.from }, (_, at) => one.from + at)))
  return now.lines.map((line, at) => at === first.from ? source : gone.has(at) ? undefined : line).filter(line => line !== undefined).join('\n')
}

/** Reads modules that may not parse. */
const trial = mkdtempSync(join(tmpdir(), 'osprey-kernel-part-'))
process.on('exit', () => rmSync(trial, { recursive: true, force: true }))
function understood(source, name) {
  const file = join(trial, 'part.ospml')
  writeFileSync(file, source)
  try { return declarations(parsed(file).program).filter(one => one.name === name).map(one => code(one.node)).join() } catch { return undefined }
}

/** Where a word or a sign begins or ends in `source`. */
const edges = source => [...source.matchAll(/\w+|[^\w\s]/g)].flatMap(found => [found.index, found.index + found[0].length])

/** The first answer of `attempt` for one of `list`. */
const first = (list, attempt) => { for (const one of list) { const found = attempt(one); if (found) return found } }

/** The conditions of a declaration that stand beside another one: each with its text, and the declaration without it.
 * The parser says where a condition ends: the tree without that text lacks the condition and nothing else. */
function conditions(module, name) {
  const [one, ...others] = module.named.get(name)
  if (others.length > 0) return []
  const own = text(module, [one])
  const line = own.split('\n').reduce((all, line) => [...all, all.at(-1) + line.length + 1], [0])
  return inside(one.node).filter(isChain).flatMap(node => {
    const sign = line[node.position.line - 1 - one.from] + node.position.column
    const without = side => code(rebuilt(one.node, own => code(own) === code(node) ? own[side] : undefined))
    const cut = (start, end, kept, value, condition) => {
      const source = own.slice(0, start) + own.slice(end)
      return understood(withText(module, name, source), name) === without(kept) ? { op: node.op, code: code(condition), value: value.trim(), source } : undefined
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
function regained(old, now, name, lost) {
  const [one] = now.named.get(name)
  const path = place(old.named.get(name)[0].node, lost.code)
  const held = path && node(one.node, path)
  if (!held) return undefined
  const own = text(now, [one])
  const wanted = code(putAt(one.node, path, { kind: 'Binary', op: lost.op, left: held, right: JSON.parse(lost.code) }))
  const marks = [...new Set(edges(own))]
  const ends = marks.filter(at => own[at] === '\n' || at === own.trimEnd().length)
  const pairs = [...ends, ...marks].flatMap(end => marks.filter(start => start < end).map(start => [start, end]))
  return first(pairs, ([start, end]) => {
    const source = `${own.slice(0, start)}(${own.slice(start, end)}) ${lost.op} (${lost.value})${own.slice(end)}`
    return understood(withText(now, name, source), name) === wanted ? source : undefined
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

/** The parts of a changed declaration, each put back by itself. */
function pieces(name, old, now, key) {
  const what = `${name}: ${key}`
  const put = (part, source) => ({ what: `${what}${part}`, name, now, key, files: [[name, withText(now, key, source)]] })
  const [was, is] = [conditions(old, key), conditions(now, key)]
  const has = (all, one) => all.some(other => other.code === one.code)
  const standing = new Set(inside(now.named.get(key)[0].node).map(one => code(one)))
  const lost = was.filter(one => !has(is, one) && !standing.has(one.code)).map(one => [one, regained(old, now, key, one)])
  const gained = is.filter(one => !has(was, one)).map(one => put(` without \`${one.value}\``, one.source))
  const runs = differences(text(old, old.named.get(key)), text(now, now.named.get(key)))
  const back = ats => runs.map(([a, b], at) => ats.includes(at) ? a : b).join('')
  const meant = source => understood(withText(now, key, source), key)
  const own = now.named.get(key).map(one => code(one.node)).join()
  const words = runs.map(([a, b], at) => a === b || meant(back([at])) === own ? -1 : at).filter(at => at >= 0)
  const each = words.map(at => ({ ...put(` with \`${runs[at][0].trim()}\` for \`${runs[at][1].trim()}\``, back([at])), at, back }))
  return [put('', text(old, old.named.get(key))), ...lost.filter(([, source]) => source).map(([one, source]) => put(` with \`${one.value}\``, source)),
    ...gained, ...(words.length > 1 ? each : [])]
}

/** What each declaration that stands in both kernels, and differs, was. */
function parts([name, old, now]) {
  if (!old || !now) return []
  const moved = { old: movedOut(old, now), now: movedOut(now, old) }
  const both = [...now.named.keys()].filter(key => old.named.has(key) && !same(old.named.get(key), now.named.get(key), moved))
  return both.flatMap(key => pieces(name, old, now, key))
}

/** The parts of a declaration that don't compile by themselves, put back together. */
function together(list, answers) {
  const tried = [...Map.groupBy(list.filter(one => one.back), one => `${one.name}: ${one.key}`)]
  const left = tried.map(([what, all]) => [what, all, all.filter(one => answers.get(one.what) === undefined)])
  return left.filter(([, all, some]) => some.length > 0 && some.length < all.length).map(([what, , all]) => {
    const [{ name, now, key, back }] = all
    return { what: `${what} with its parts that need each other`, files: [[name, withText(now, key, back(all.map(one => one.at)))]] }
  })
}

async function every(list) {
  const answers = new Map()
  const queue = [...list]
  const worker = async () => { for (let one = queue.shift(); one; one = queue.shift()) answers.set(one.what, await noticed(one.files)) }
  await Promise.all(Array.from({ length: Math.min(queue.length, Math.max(1, availableParallelism() >> 1)) }, worker))
  return answers
}

/** Whether every function that is only in one of the kernels is a piece of one that is in both. */
const onlyMoved = ([, old, now]) => old && now && [[old, now, movedOut(old, now)], [now, old, movedOut(now, old)]]
  .every(([own, other, moved]) => [...own.named.keys()].every(key => other.named.has(key) || moved.has(key)))

async function compared() {
  const modules = [...new Set([...sources(join(before, 'src')), ...sources(join(after, 'src'))])].filter(name => !UNTRUSTED.has(name))
  const changed = modules.map(name => [name, read(join(before, 'src'), name), read(join(after, 'src'), name)]).filter(([, old, now]) => old?.code !== now?.code)
  const list = changed.flatMap(parts)
  // Modules that changed around their declarations, or that came or went, are left to the whole kernel's answer.
  const beyond = changed.some(one => !onlyMoved(one) || one[1].rest !== one[2].rest)
  if (list.length === 0 && !beyond) return console.log(`kernel change: ${changed.length === 0 ? 'no trusted module changed' : 'the trusted modules say what they said'}`)
  const whole = { what: 'the kernel as it was', files: changed.filter(([, old]) => old).map(([name, old]) => [name, old.lines.join('\n')]) }
  const alone = await every([...list, whole])
  const answers = new Map([...alone, ...await every(together(list, alone))])
  judge(changed.map(([name]) => name).join(', '), answers, whole.what, beyond)
}

function judge(names, answers, whole, beyond) {
  const missed = [...answers].filter(([what, answer]) => answer === false && what !== whole).map(([what]) => what)
  const undecided = beyond || [...answers.values()].includes(undefined)
  if (missed.length === 0 && (!undecided || answers.get(whole) === true)) return console.log(`kernel change: ${names} changed, and the tests refuse what was there before (${answers.size} parts)`)
  const why = missed.length > 0 ? `no test fails with ${missed.join(' or ')} as it was` : 'no test that compiles against the kernel as it was fails on it'
  console.error(`FAIL: ${names} changed in the trusted kernel, and ${why}. ${HOW}`)
  process.exitCode = 1
}

/** What takes one check out of a declaration: a condition gone, or a refusal whose condition always holds. */
function weaker(name, module, key) {
  const [one] = module.named.get(key)
  const own = text(module, [one])
  const refusals = inside(one.node).filter(refuses).flatMap(match => {
    const holds = match.arms.find(arm => !isError(arm.body)).pattern._0._0
    const wanted = code(rebuilt(one.node, node => code(node) === code(match) ? { ...match, value: { kind: 'Bool', _0: holds } } : undefined))
    const marks = [...own.matchAll(/\bmatch\b/g)].map(found => found.index + 5)
    const always = first(marks, start => first(edges(own).filter(end => end > start), end => {
      const source = `${own.slice(0, start)} ${holds}${own.slice(end)}`
      return understood(withText(module, key, source), key) === wanted ? { value: own.slice(start, end).trim(), source } : undefined
    }))
    return always ? [{ value: `the refusal unless \`${always.value}\` is ${holds}`, source: always.source }] : []
  })
  const all = [...conditions(module, key).map(one => ({ value: `\`${one.value}\``, source: one.source })), ...refusals]
  return all.map(({ value, source }) => ({ what: `${name}: ${key} without ${value}`, files: [[name, withText(module, key, source)]] }))
}
const isError = node => node?.kind === 'TypeConstructor' && node.name === 'Error'
const refuses = node => node.kind === 'Match' && node.arms.length === 2 && node.arms.every(arm => arm.pattern?._0?.kind === 'Bool') && node.arms.filter(arm => isError(arm.body)).length === 1

async function dropped() {
  if (await noticed([]) !== false) throw new Error('the kernel\'s own tests must compile and pass before a check is taken out')
  const names = sources(join(after, 'src')).filter(name => !UNTRUSTED.has(name) && (only.length === 0 || only.includes(name)))
  const list = names.flatMap(name => { const module = read(join(after, 'src'), name); return [...module.named.keys()].flatMap(key => weaker(name, module, key)) })
  const answers = [...await every(list)]
  const missed = answers.filter(([, answer]) => answer === false).map(([what]) => what)
  console.log([...missed.map(what => `no test fails: ${what}`), `${answers.length} checks taken out, ${missed.length} not missed, ${answers.filter(([, answer]) => answer === undefined).length} don't compile`].join('\n'))
  process.exitCode = missed.length > 0 ? 1 : 0
}

await (before === '--each' ? dropped() : compared())
