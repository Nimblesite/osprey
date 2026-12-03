import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { floorValue, lowered, PROOF_FLOOR, proofFloorLowered, THRESHOLDS } from './verify-threshold-ratchet.mjs'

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

test('[PROOF-COVERAGE-RATCHET] the proof coverage floor never drops below main', () => {
  for (const [before, after] of [['0.34\n', '0.34\n'], ['0.34\n', '0.35\n'], ['0.34\n', '1\n'], ['0.3\n', '0.30\n'], ['9.99\n', '10.0\n']]) {
    assert.deepEqual(proofFloorLowered(before, after), [], `${before.trim()} -> ${after.trim()} holds or rises`)
  }
  for (const [before, after] of [['0.34\n', '0.33\n'], ['0.34\n', '0\n'], ['10\n', '9.99\n'], ['100\n', '99\n']]) {
    assert.deepEqual(proofFloorLowered(before, after), [`${PROOF_FLOOR}: ${Number(before)} -> ${Number(after)}`], `${before.trim()} -> ${after.trim()} drops`)
  }
  assert.deepEqual(proofFloorLowered(null, '0.34\n'), [], 'a floor main does not have yet starts the ratchet')
  for (const bad of ['', '0.34', 'abc\n', '0.345\n', '-1\n', '0.34\n0.35\n', '1e2\n', ' 0.34\n']) {
    assert.throws(() => proofFloorLowered('0.34\n', bad), /is not one percentage line/, `refuses ${JSON.stringify(bad)}`)
    assert.throws(() => floorValue(bad), /is not one percentage line/)
  }
  const committed = floorValue(readFileSync(PROOF_FLOOR, 'utf8'))
  assert.ok(committed > 0 && committed <= 100, 'the committed floor is a real percentage')
})
