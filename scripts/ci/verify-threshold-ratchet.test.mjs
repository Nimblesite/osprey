import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import {
  baseline, drops, figuresDropped, fromOldFigures, fromOldLayout, lowered, OLD_PROOF_FLOOR, OLD_THRESHOLDS, proofsLost, RETIRED,
  THRESHOLDS,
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

test('[COVERAGE-MOVE] main\'s old figures: every proven name counts, except of functions that are gone', () => {
  const [program, gone] = Object.entries(RETIRED)[0]
  const old = { projects: {
    c_runtime: { list: { threshold: 99, formal_verification: { code: 45 } }, io: { threshold: 90, formal_verification_exempt: 'I/O' } },
    emitted_ir: { p: { formal_verification: { ir: 50, ir_proved: BOTH } }, [program]: { formal_verification: { ir: 75, ir_proved: [...gone, 'zero'] } } },
  } }
  const now = structuredClone(before)
  now.projects.c_runtime.io = { threshold: 90 }
  now.projects.example_programs[program] = { formal_verification: { ir_to_lean: figure(7, 10, ['zero']) } }
  assert.deepEqual(drops(fromOldFigures(old), now), [])
  now.projects.example_programs.p.formal_verification.ir_to_lean = figure(1, 3, ['safeAdd'])
  now.projects.example_programs[program].formal_verification.ir_to_lean = figure(7, 10, [])
  assert.deepEqual(drops(fromOldFigures(old), now), [`${PROGRAM}.percent: 50 -> 33.33`, `${PROGRAM}.names lost safeSub`,
    `projects.example_programs.${program}.formal_verification.ir_to_lean.names lost zero`], 'only the listed functions may go')
  assert.equal(fromOldFigures(before), before, 'the new shape is read as it is')
  const committed = JSON.parse(readFileSync(THRESHOLDS, 'utf8')).projects.example_programs[program].formal_verification.ir_to_lean
  assert.deepEqual(gone.filter((name) => committed.names.includes(name)), [], 'a function that still exists is not retired')
})

/** Main before the move: the two old files as text. */
const oldMain = (thresholds, floor) => (path) =>
  ({ [OLD_THRESHOLDS]: JSON.stringify(thresholds), [OLD_PROOF_FLOOR]: JSON.stringify(floor) })[path] ?? null

test('[COVERAGE-MOVE] the move is checked against main\'s two old files, and a missing baseline fails closed', () => {
  const tests = gate({ one: { threshold: 97 } }, { fiber: { threshold: 90 } })
  const floor = { all: 8.18, ir: 46.03, ir_proved: ['p (--memory=arc) :: safeAdd', 'p (--memory=arc) :: safeSub', 'q (--memory=ownership) :: safeAdd'] }
  const old = baseline(oldMain(tests, floor))
  const program = (names) => ({ formal_verification: { ir_to_lean: { names } } })
  assert.deepEqual(old.projects.example_programs, { 'p (--memory=arc)': program(BOTH), 'q (--memory=ownership)': program(['safeAdd']) },
    'each old <unit> :: <symbol> lands under its own program')
  const moved = structuredClone(old)
  assert.deepEqual(drops(old, moved), [], 'an unchanged move passes')
  moved.projects.rust.one.threshold = 96
  moved.projects.example_programs['q (--memory=ownership)'] = program([])
  assert.deepEqual(drops(old, moved), ['projects.rust.one.threshold: 97 -> 96',
    'projects.example_programs.q (--memory=ownership).formal_verification.ir_to_lean.names lost safeAdd'])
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
  const { scores, example_programs: programs } = current.projects
  for (const [name, node] of Object.entries(scores)) {
    for (const [score, { proven, total }] of Object.entries(node.formal_verification)) {
      assert.deepEqual([proven, total], [sums[name][score].proven, sums[name][score].total], `${name}.${score} is the sum of its projects`)
    }
  }
  assert.deepEqual(Object.keys(scores).sort(), ['c_runtime', 'compiler', 'editor', 'language_features', 'packages'], 'and no total over them')
  const proven = Object.values(programs).flatMap((node) => node.formal_verification.ir_to_lean.names)
  assert.ok(proven.length >= 149, 'every proven function is listed under its program')
})
