// Coverage thresholds only go up (#232): every number in
// src/osprey/tests/coverage-thresholds.json is compared with the same path in
// the baseline (main's copy), and any that dropped fails the check. Monotonicity
// held by discipline alone until this ran; a key that disappears with its
// project is caught by the per-language gates' completeness checks instead.
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

export const THRESHOLDS = 'src/osprey/tests/coverage-thresholds.json'
// [PROOF-COVERAGE-RATCHET] The share of code the proof kernel verifies only
// rises from PR to PR: no floor here (`all`, and the emitted-IR figure `ir`) may
// drop below main's, and the proof job holds each measured figure to exactly
// its floor.
export const PROOF_FLOOR = 'src/toolchain/benchmarks/proof/proof-coverage-floor.json'

/** Each proof coverage floor lower than main's, and each proved emitted-IR
 * function main lists that this branch no longer does; a file main lacks
 * starts the ratchet. */
export const proofFloorLowered = (baseline, current) => {
  if (baseline === null) return []
  const before = JSON.parse(baseline)
  const now = JSON.parse(current)
  const kept = new Set(Array.isArray(now.ir_proved) ? now.ir_proved : [])
  const lost = (Array.isArray(before.ir_proved) ? before.ir_proved : []).filter((proof) => !kept.has(proof))
  return [...lowered(before, now).map((drop) => `${PROOF_FLOOR}: ${drop}`),
    ...lost.map((proof) => `${PROOF_FLOOR}: ir_proved lost ${proof}`)]
}

/** `path` at `ref`, or null when it does not exist there yet. */
const atRef = (ref, path) => {
  try {
    return execFileSync('git', ['show', `${ref}:${path}`], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] })
  } catch {
    return null
  }
}

/** Every numeric leaf of `value`, as [dotted path, number]. */
const leaves = (value, path = []) =>
  typeof value === 'number'
    ? [[path.join('.'), value]]
    : value && typeof value === 'object'
      ? Object.entries(value).flatMap(([key, child]) => leaves(child, [...path, key]))
      : []

/** Each threshold in `current` lower than the same path in `baseline`. */
export const lowered = (baseline, current) => {
  const now = new Map(leaves(current))
  return leaves(baseline)
    .filter(([path, before]) => now.has(path) && now.get(path) < before)
    .map(([path, before]) => `${path}: ${before} -> ${now.get(path)}`)
}

if (resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
  const ref = process.argv[2] ?? 'origin/main'
  const baseline = JSON.parse(execFileSync('git', ['show', `${ref}:${THRESHOLDS}`], { encoding: 'utf8' }))
  const drops = [...lowered(baseline, JSON.parse(readFileSync(THRESHOLDS, 'utf8'))),
    ...proofFloorLowered(atRef(ref, PROOF_FLOOR), readFileSync(PROOF_FLOOR, 'utf8'))]
  if (drops.length > 0) {
    console.error(`Coverage thresholds only go up; ${drops.length} lowered against ${ref}:\n${drops.join('\n')}`)
    process.exit(1)
  }
  console.log(`Coverage thresholds and the proof coverage floor: none lowered against ${ref}`)
}
