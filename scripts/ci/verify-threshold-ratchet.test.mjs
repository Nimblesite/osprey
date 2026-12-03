import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { lowered, PROOF_FLOOR, proofFloorLowered, THRESHOLDS } from './verify-threshold-ratchet.mjs'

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

test('the committed thresholds parse and have numbers to ratchet', () => {
  const current = JSON.parse(readFileSync(THRESHOLDS, 'utf8'))
  assert.deepEqual(lowered(current, current), [])
  assert.ok(JSON.stringify(current).match(/"threshold":\d/g).length > 50, 'the ratchet reads the real file')
})

test('[PROOF-COVERAGE-RATCHET] no proof coverage floor drops below main', () => {
  const floor = (all, ir) => JSON.stringify({ all, ir })
  for (const [before, after] of [[floor(0.33, 1.52), floor(0.33, 1.52)], [floor(0.33, 1.52), floor(0.34, 1.52)],
    [floor(0.33, 1.52), floor(0.33, 2)], [floor(0.33, 1.52), floor(5, 50)]]) {
    assert.deepEqual(proofFloorLowered(before, after), [], `${before} -> ${after} holds or rises`)
  }
  assert.deepEqual(proofFloorLowered(floor(0.33, 1.52), floor(0.32, 1.52)), [`${PROOF_FLOOR}: all: 0.33 -> 0.32`])
  assert.deepEqual(proofFloorLowered(floor(0.33, 1.52), floor(0.33, 1.51)), [`${PROOF_FLOOR}: ir: 1.52 -> 1.51`],
    'the emitted-IR floor ratchets on its own')
  assert.deepEqual(proofFloorLowered(floor(0.33, 1.52), floor(0, 0)),
    [`${PROOF_FLOOR}: all: 0.33 -> 0`, `${PROOF_FLOOR}: ir: 1.52 -> 0`], 'every lowered floor is named')
  assert.deepEqual(proofFloorLowered(null, floor(0.33, 1.52)), [], 'a floor main does not have yet starts the ratchet')
  assert.throws(() => proofFloorLowered(floor(0.33, 1.52), 'not json'), SyntaxError)
  const committed = JSON.parse(readFileSync(PROOF_FLOOR, 'utf8'))
  assert.deepEqual(Object.keys(committed).sort(), ['all', 'ir'], 'the committed floor holds the total and the emitted-IR figure')
  assert.ok(Object.values(committed).every((n) => typeof n === 'number' && n > 0 && n <= 100), 'each floor is a real percentage')
  assert.deepEqual(proofFloorLowered(JSON.stringify(committed), JSON.stringify(committed)), [])
})
