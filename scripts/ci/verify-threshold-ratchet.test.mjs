import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import {
  baseline, drops, figuresDropped, fromOldFigures, fromOldLayout, lowered, OLD_PROOF_FLOOR, OLD_THRESHOLDS, proofsLost, RECORD,
  recordChanged, THRESHOLDS,
} from './verify-threshold-ratchet.mjs'

const gate = (rust, c) => ({ projects: { rust, c_runtime: c } })

test('a lowered threshold anywhere in the file fails, and raises or additions pass', () => {
  const base = gate({ one: { threshold: 97 }, two: { threshold: 95 } }, { fiber: { threshold: 90 } })
  assert.deepEqual(lowered(base, base), [])
  assert.deepEqual(lowered(base, gate({ one: { threshold: 98 }, two: { threshold: 95 }, three: { threshold: 95 } },
    { fiber: { threshold: 91 } })), [], 'raising or adding a threshold is the ratchet working')
  assert.deepEqual(lowered(base, gate({ one: { threshold: 96 }, two: { threshold: 95 } }, { fiber: { threshold: 89.5 } })),
    ['projects.rust.one.threshold: 97 -> 96', 'projects.c_runtime.fiber.threshold: 90 -> 89.5'],
    'every lowered number is named with its path, before and after')
  assert.deepEqual(lowered(base, gate({ one: { threshold: 97 } }, { fiber: { threshold: 90 } })), [],
    'a removed key belongs to the completeness checks, not this one')
})

/** A figure as the file states it. */
const figure = (proven, total, names) => ({ proven, total, percent: Math.floor((proven * 10000) / total) / 100, of: 'functions', ...(names && { names }) })
/** One C library, one example program and one total. */
const proofs = (library, program, total) => ({
  projects: {
    scores: { c_runtime: { formal_verification: { ir_to_lean: total } } },
    c_runtime: { list: { threshold: 99, formal_verification: { ir_to_lean: library } } },
    example_programs: { p: { formal_verification: { ir_to_lean: program } } },
  },
})
const BOTH = ['safeAdd', 'safeSub']
const before = proofs(figure(2, 10, BOTH), figure(2, 4, BOTH), figure(2, 100))
const LIBRARY = 'projects.c_runtime.list.formal_verification.ir_to_lean'
const PROGRAM = 'projects.example_programs.p.formal_verification.ir_to_lean'
const TOTAL = 'projects.scores.c_runtime.formal_verification.ir_to_lean'

test('[PROOF-COVERAGE-RATCHET] what is proven never drops; a percentage holds in a total and from 30%', () => {
  assert.deepEqual(drops(before, before), [])
  for (const [after, why] of [
    [proofs(figure(3, 10, [...BOTH, 'safeMul']), figure(2, 4, BOTH), figure(3, 100)), 'a new proof is the ratchet working'],
    [proofs(figure(2, 40, BOTH), figure(2, 4, BOTH), figure(2, 100)), 'a project below 30% may grow'],
    [proofs(figure(2, 10, BOTH), figure(2, 3, BOTH), figure(2, 90)), 'less unproven code is no loss'],
  ]) assert.deepEqual(drops(before, after), [], why)
  assert.deepEqual(drops(before, proofs(figure(1, 5, BOTH), figure(2, 4, BOTH), figure(2, 100))), [`${LIBRARY}.proven: 2 -> 1`],
    'a lost proof fails below 30% and with an equal percentage')
  assert.deepEqual(drops(before, proofs(figure(2, 10, BOTH), figure(2, 5, BOTH), figure(2, 100))), [`${PROGRAM}.percent: 50 -> 40`])
  assert.deepEqual(drops(before, proofs(figure(2, 10, BOTH), figure(2, 4, BOTH), figure(2, 101))), [`${TOTAL}.percent: 2 -> 1.98`],
    'a total holds from the first hundredth')
  const weaker = proofs(figure(2, 10, BOTH), figure(2, 4, BOTH), figure(2, 100))
  weaker.projects.c_runtime.list.threshold = 98
  assert.deepEqual(drops(before, weaker), ['projects.c_runtime.list.threshold: 99 -> 98'], 'test thresholds keep their own ratchet')
})

test('[PROOF-COVERAGE-RATCHET] no proven name disappears and no project hides a figure', () => {
  const swapped = proofs(figure(2, 10, ['safeAdd', 'zero']), figure(2, 4, BOTH), figure(2, 100))
  assert.deepEqual(drops(before, swapped), [`${LIBRARY}.names lost safeSub`], 'a proof traded for another is lost')
  assert.deepEqual(proofsLost(before, { projects: {} }).length, 4, 'deleting a project loses every proof')
  const hidden = structuredClone(before)
  delete hidden.projects.c_runtime.list.formal_verification
  assert.deepEqual(figuresDropped(before, hidden), [`${LIBRARY} dropped: a project states every figure it has, also at 0%`])
  assert.deepEqual(figuresDropped(hidden, before), [], 'a project gaining a figure is the ratchet working')
})

test('[PROOF-COVERAGE-UNSIGNED-RECORD] main\'s old figures for the example programs stay whole, and nothing in them may change', () => {
  const recorded = { p: { ir: 50, ir_proved: BOTH }, q: { ir: 75, ir_proved: ['zero'] } }
  const old = { projects: {
    c_runtime: { list: { threshold: 99, formal_verification: { code: 45 } }, io: { threshold: 90, formal_verification_exempt: 'I/O' } },
    emitted_ir: Object.fromEntries(Object.entries(recorded).map(([name, figures]) => [name, { formal_verification: figures }])),
  } }
  const now = { ...structuredClone(before), [RECORD]: { programs: recorded } }
  now.projects.c_runtime.io = { threshold: 90 }
  assert.deepEqual(drops(fromOldFigures(old), now), [])
  const changed = (name) => `${RECORD}.programs.${name} is not what the baseline records`
  const lower = { ...now, [RECORD]: { programs: { ...recorded, p: { ir: 49, ir_proved: BOTH } } } }
  assert.deepEqual(drops(fromOldFigures(old), lower), [`${RECORD}.programs.p.ir: 50 -> 49`, changed('p')], 'a lower percentage')
  for (const [programs, names, why] of [
    [{ ...recorded, p: { ir: 51, ir_proved: BOTH } }, ['p'], 'a higher percentage, which nobody measured'],
    [{ ...recorded, p: { ir: 50, ir_proved: ['safeAdd'] } }, ['p'], 'a lost name'],
    [{ p: recorded.p }, ['q'], 'a lost program'],
    [{ ...recorded, r: recorded.q }, ['r'], 'an added program'],
    [{}, ['p', 'q'], 'an emptied record'],
  ]) assert.deepEqual(drops(fromOldFigures(old), { ...now, [RECORD]: { programs } }), names.map(changed), why)
  const { [RECORD]: _gone, ...without } = now
  assert.deepEqual(recordChanged(now, without), ['p', 'q'].map(changed), 'the whole record cannot go either')
  assert.equal(fromOldFigures(before), before, 'the new shape is read as it is')
})

/** Main before the move: the two old files as text. */
const oldMain = (thresholds, floor) => (path) =>
  ({ [OLD_THRESHOLDS]: JSON.stringify(thresholds), [OLD_PROOF_FLOOR]: JSON.stringify(floor) })[path] ?? null

test('[COVERAGE-MOVE] the move is checked against main\'s two old files, and a missing baseline fails closed', () => {
  const tests = gate({ one: { threshold: 97 } }, { fiber: { threshold: 90 } })
  const floor = { all: 8.18, ir: 46.03, ir_proved: ['p (--memory=arc) :: safeAdd', 'p (--memory=arc) :: safeSub', 'q (--memory=ownership) :: safeAdd'] }
  const old = baseline(oldMain(tests, floor))
  const program = (names) => ({ ir_proved: names })
  assert.deepEqual(old[RECORD].programs, { 'p (--memory=arc)': program(BOTH), 'q (--memory=ownership)': program(['safeAdd']) },
    'each old <unit> :: <symbol> lands under its own program')
  const moved = structuredClone(old)
  assert.deepEqual(drops(old, moved), [], 'an unchanged move passes')
  moved.projects.rust.one.threshold = 96
  moved[RECORD].programs['q (--memory=ownership)'] = program([])
  assert.deepEqual(drops(old, moved), ['projects.rust.one.threshold: 97 -> 96',
    `${RECORD}.programs.q (--memory=ownership) is not what the baseline records`])
  assert.deepEqual(baseline((path) => (path === THRESHOLDS ? JSON.stringify(moved) : null)), moved, 'after the move main is read directly')
  for (const [read, why] of [
    [() => null, /neither coverage-thresholds.json nor both/],
    [(path) => (path === OLD_THRESHOLDS ? JSON.stringify(tests) : null), /neither coverage-thresholds.json nor both/],
    [oldMain(tests, { all: 8.18, ir: 46.03 }), /has no ir_proved list/],
    [oldMain(tests, { ir_proved: ['no separator'] }), /is not <unit> :: <symbol>/],
    [(path) => (path === THRESHOLDS ? 'not json' : null), SyntaxError],
  ]) {
    assert.throws(() => baseline(read), why, 'a missing or malformed baseline is an error, never an empty pass')
  }
  assert.throws(() => fromOldLayout(tests, {}), /has no ir_proved list/)
})

/** The Rust crates tests.mk cannot measure (`RUST_COV_EXEMPT`); each keeps a node for its exemption. */
const RUST_COV_EXEMPT = readFileSync('scripts/make/tests.mk', 'utf8').match(/^RUST_COV_EXEMPT \?= (.+)$/m)[1].split(' ')

test('the committed thresholds parse and every project states its figures', () => {
  const current = JSON.parse(readFileSync(THRESHOLDS, 'utf8'))
  assert.deepEqual(drops(current, current), [])
  assert.ok(JSON.stringify(current).match(/"threshold":\d/g).length > 50, 'the ratchet reads the real file')
  const sums = {}
  for (const [kind, group] of Object.entries(current.projects)) {
    for (const [name, node] of Object.entries(group)) {
      const at = `projects.${kind}.${name}`
      assert.equal(node.formal_verification_exempt, undefined, `${at}: nobody is exempt`)
      const stated = Object.entries(node.formal_verification ?? {})
      assert.ok(stated.length > 0, `${at} states its figures, also at 0%`)
      const untested = ['scores', 'example_programs', 'language_features'].includes(kind) || kind.endsWith('_ungated')
        || (kind === 'rust' && RUST_COV_EXEMPT.includes(name))
      assert.equal(typeof node.threshold, untested ? 'undefined' : 'number', `${at} writes its test threshold out when a gate measures it`)
      for (const [score, { proven, total, percent, of, names }] of stated) {
        assert.ok(proven <= total && percent === (total ? Math.floor((proven * 10000) / total) / 100 : 0), `${at}.${score} adds up`)
        assert.deepEqual([...(names ?? [])].sort(), names ?? [], `${at}.${score}.names is sorted`)
        if (kind === 'scores') continue
        const belongs = { rust: 'compiler', ferroui: 'packages' }[kind] ?? kind.replace('_ungated', '')
        const sum = ((sums[belongs] ??= {})[score] ??= { proven: 0, total: 0, of })
        assert.equal(sum.of, of, `${at}.${score} counts what the others of its total count`)
        sum.proven += proven
        sum.total += total
      }
    }
  }
  const { scores } = current.projects
  for (const [name, node] of Object.entries(scores)) {
    for (const [score, { proven, total }] of Object.entries(node.formal_verification)) {
      assert.deepEqual([proven, total], [sums[name][score].proven, sums[name][score].total], `${name}.${score} is the sum of its projects`)
    }
  }
  assert.deepEqual(Object.keys(scores).sort(), ['c_runtime', 'compiler', 'editor', 'language_features', 'packages'], 'and no total over them')
  const recorded = Object.values(current[RECORD].programs).flatMap((figures) => figures.ir_proved)
  assert.ok(recorded.length >= 149, 'every function that main recorded is still listed under its program')
  assert.match(current[RECORD]._doc, /nobody signed/, 'the record says what it is')
})
