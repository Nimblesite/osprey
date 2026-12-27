import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import {
  baseline, drops, figuresDropped, fromOldLayout, lowered, OLD_PROOF_FLOOR, OLD_THRESHOLDS, proofsLost, THRESHOLDS,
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

/** One emitted-IR program node and one C library node with their figures. */
const proofs = (ir, code, symbols) => ({
  projects: {
    c_runtime: { memory_arc: { threshold: 99, formal_verification: { code } } },
    emitted_ir: { 'p (--memory=arc)': { formal_verification: { ir, ir_proved: symbols } } },
  },
})
const BOTH = ['safeAdd', 'safeSub']

test('[PROOF-COVERAGE-RATCHET] a formal verification figure from 30% never drops; below 30% it may move', () => {
  for (const [before, after] of [[proofs(46.03, 6.77, BOTH), proofs(46.03, 6.77, BOTH)], [proofs(46.03, 6.77, BOTH), proofs(47, 6.77, BOTH)],
    [proofs(46.03, 6.77, BOTH), proofs(46.03, 2, BOTH)], [proofs(46.03, 29.99, BOTH), proofs(100, 0, BOTH)]]) {
    assert.deepEqual(drops(before, after), [], `${JSON.stringify(before)} -> ${JSON.stringify(after)} holds, rises or is reported only`)
  }
  assert.deepEqual(lowered(proofs(46.03, 6.77, BOTH), proofs(46.02, 6.77, BOTH)),
    ['projects.emitted_ir.p (--memory=arc).formal_verification.ir: 46.03 -> 46.02'], 'the emitted-IR figure ratchets on its own')
  assert.deepEqual(lowered(proofs(30, 30, BOTH), proofs(29.99, 0, BOTH)),
    ['projects.c_runtime.memory_arc.formal_verification.code: 30 -> 0',
      'projects.emitted_ir.p (--memory=arc).formal_verification.ir: 30 -> 29.99'], 'every lowered figure from 30% is named')
  assert.deepEqual(lowered(proofs(46.03, 6.77, BOTH), { projects: { c_runtime: { memory_arc: { threshold: 98 } } } }),
    ['projects.c_runtime.memory_arc.threshold: 99 -> 98'], 'test thresholds beside the figures keep their own ratchet')
})

test('[PROOF-COVERAGE-SCORES] neither score ever falls, however low it is', () => {
  const scores = (code, ir) => ({ projects: { scores: {
    compiler: { formal_verification: { code } }, emitted_ir: { formal_verification: { ir, ir_proved: ['+ int'] } } } } })
  assert.deepEqual(drops(scores(1, 0.5), scores(1, 0.5)), [])
  assert.deepEqual(drops(scores(1, 0.5), scores(1.01, 0.51)), [])
  assert.deepEqual(drops(scores(1, 0.5), scores(0.99, 90)), ['projects.scores.compiler.formal_verification.code: 1 -> 0.99'],
    'a gain in one score never pays for a loss in the other')
  assert.deepEqual(drops(scores(1, 0.5), scores(90, 0.49)), ['projects.scores.emitted_ir.formal_verification.ir: 0.5 -> 0.49'])
})

test('[PROOF-COVERAGE-RATCHET] no proved IR symbol disappears and no project trades its figures for an exemption', () => {
  assert.deepEqual(proofsLost(proofs(46.03, 0, BOTH), proofs(46.03, 0, BOTH)), [])
  assert.deepEqual(proofsLost(proofs(46.03, 0, BOTH), proofs(50, 0, [...BOTH, 'safeMul'])), [], 'a new proof is the ratchet working')
  assert.deepEqual(proofsLost(proofs(46.03, 0, BOTH), proofs(90, 0, ['safeAdd'])),
    ['projects.emitted_ir.p (--memory=arc).formal_verification.ir_proved lost safeSub'], 'a dropped proof fails even when every figure rises')
  assert.deepEqual(proofsLost(proofs(46.03, 0, BOTH), proofs(46.03, 0, undefined)),
    BOTH.map((s) => `projects.emitted_ir.p (--memory=arc).formal_verification.ir_proved lost ${s}`), 'deleting the list loses every proof')
  assert.deepEqual(proofsLost(proofs(46.03, 0, BOTH), { projects: {} }).length, 2, 'deleting the program loses every proof')
  const twice = { projects: { emitted_ir: { 'a (--memory=arc)': { formal_verification: { ir: 50, ir_proved: ['main'] } },
    'b (--memory=arc)': { formal_verification: { ir: 50, ir_proved: ['main'] } } } } }
  const oneLeft = structuredClone(twice)
  oneLeft.projects.emitted_ir['b (--memory=arc)'].formal_verification.ir_proved = []
  assert.deepEqual(proofsLost(twice, oneLeft), ['projects.emitted_ir.b (--memory=arc).formal_verification.ir_proved lost main'],
    'the same symbol in two programs is two proofs')
  const exempt = { projects: { c_runtime: { memory_arc: { threshold: 99, formal_verification_exempt: 'no' } } } }
  assert.deepEqual(figuresDropped(proofs(46.03, 6.77, BOTH), exempt),
    ['projects.c_runtime.memory_arc: formal_verification dropped (an exemption needs an explicit policy change)'])
  assert.deepEqual(figuresDropped(exempt, proofs(46.03, 6.77, BOTH)), [], 'an exempt project gaining figures is the ratchet working')
})

/** Main before the move: the two old files as text. */
const oldMain = (thresholds, floor) => (path) =>
  ({ [OLD_THRESHOLDS]: JSON.stringify(thresholds), [OLD_PROOF_FLOOR]: JSON.stringify(floor) })[path] ?? null

test('[COVERAGE-MOVE] the move is checked against main\'s two old files, and a missing baseline fails closed', () => {
  const tests = gate({ one: { threshold: 97 } }, { fiber: { threshold: 90 } })
  const floor = { all: 8.18, ir: 46.03, ir_proved: ['p (--memory=arc) :: safeAdd', 'p (--memory=arc) :: safeSub', 'q (--memory=ownership) :: safeAdd'] }
  const before = baseline(oldMain(tests, floor))
  assert.deepEqual(before.projects.emitted_ir, {
    'p (--memory=arc)': { formal_verification: { ir_proved: ['safeAdd', 'safeSub'] } },
    'q (--memory=ownership)': { formal_verification: { ir_proved: ['safeAdd'] } },
  }, 'each old <unit> :: <symbol> lands under its own program')
  const moved = structuredClone(tests)
  moved.projects.emitted_ir = {
    'p (--memory=arc)': { formal_verification: { ir: 75.37, ir_proved: ['safeAdd', 'safeSub'] } },
    'q (--memory=ownership)': { formal_verification: { ir: 35.41, ir_proved: ['safeAdd'] } },
  }
  assert.deepEqual(drops(before, moved), [], 'an unchanged move passes')
  const lowerTest = structuredClone(moved)
  lowerTest.projects.rust.one.threshold = 96
  assert.deepEqual(drops(before, lowerTest), ['projects.rust.one.threshold: 97 -> 96'], 'a test threshold lowered in the move fails')
  const lostProof = structuredClone(moved)
  lostProof.projects.emitted_ir['q (--memory=ownership)'].formal_verification.ir_proved = []
  assert.deepEqual(drops(before, lostProof), ['projects.emitted_ir.q (--memory=ownership).formal_verification.ir_proved lost safeAdd'],
    'one legacy proved function disappearing from its new project fails')
  const lostProgram = structuredClone(moved)
  delete lostProgram.projects.emitted_ir['p (--memory=arc)']
  assert.equal(drops(before, lostProgram).length, 2, 'a missing program fails with each of its proofs')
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

test('the committed thresholds parse and every project states its figures or why it is exempt', () => {
  const current = JSON.parse(readFileSync(THRESHOLDS, 'utf8'))
  assert.deepEqual(drops(current, current), [])
  assert.ok(JSON.stringify(current).match(/"threshold":\d/g).length > 50, 'the ratchet reads the real file')
  assert.equal(current.formal_verification, undefined, 'no figure is lumped at the top: each belongs to its project')
  for (const [kind, group] of Object.entries(current.projects)) {
    for (const [name, node] of Object.entries(group)) {
      const at = `projects.${kind}.${name}`
      assert.ok(Boolean(node.formal_verification) !== Boolean(node.formal_verification_exempt), `${at} states figures or an exemption, not both`)
      const unmeasured = kind === 'rust' && RUST_COV_EXEMPT.includes(name)
      if (!['emitted_ir', 'scores'].includes(kind) && !unmeasured) assert.equal(typeof node.threshold, 'number', `${at} writes its test threshold out`)
      if (unmeasured) assert.equal(node.threshold, undefined, `${at} is RUST_COV_EXEMPT: no threshold pretends to gate it`)
      const figures = node.formal_verification ?? {}
      for (const figure of ['code', 'ir'].filter((f) => f in figures)) {
        assert.ok(figures[figure] >= 0 && figures[figure] <= 100, `${at}.${figure} is a percentage`)
      }
      assert.equal('ir' in figures, 'ir_proved' in figures, `${at} lists ir_proved exactly when it has an ir figure`)
      if (figures.ir_proved) assert.deepEqual([...figures.ir_proved].sort(), figures.ir_proved, `${at}.ir_proved is sorted`)
    }
  }
  assert.deepEqual(Object.keys(current.projects.scores), ['compiler', 'emitted_ir'], 'two scores, and no third over both')
  const proved = Object.values(current.projects.emitted_ir).flatMap((node) => node.formal_verification.ir_proved)
  assert.ok(proved.length >= 149, 'every proved emitted-IR function is listed under its program')
})
