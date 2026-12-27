// Coverage thresholds only go up (#232): every number in coverage-thresholds.json
// is compared with the same path in the baseline (main's copy), and any that
// dropped fails the check. [PROOF-COVERAGE-RATCHET] A formal verification
// figure only counts from 30%, where the proof job holds it exactly; below 30%
// it may move either way. No proved IR symbol may disappear, and a project may
// not trade its figures for an exemption. A key that disappears with its
// project is caught by the per-language gates' completeness checks instead.
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

export const THRESHOLDS = 'coverage-thresholds.json'
/** 30%: from here up a formal verification figure only goes up. */
export const ENFORCED = 30
// [COVERAGE-MOVE] Before the move, main kept the test thresholds and one
// repository-wide proof floor in these two files. Delete both constants,
// `fromOldLayout` and its test in the PR after the move lands.
export const OLD_THRESHOLDS = 'src/osprey/tests/coverage-thresholds.json'
export const OLD_PROOF_FLOOR = 'src/toolchain/benchmarks/proof/proof-coverage-floor.json'

/** Every numeric leaf of `value`, as [dotted path, number]. */
const leaves = (value, path = []) =>
  typeof value === 'number'
    ? [[path.join('.'), value]]
    : value && typeof value === 'object'
      ? Object.entries(value).flatMap(([key, child]) => leaves(child, [...path, key]))
      : []

/** A project's formal verification figure below 30%, which may move either way.
 * [PROOF-COVERAGE-SCORES] The two scores never fall, whatever they are. */
const reportedOnly = (path, before) =>
  path.includes('.formal_verification.') && !path.startsWith('projects.scores.') && before < ENFORCED

/** Each threshold in `current` lower than the same path in `baseline`. */
export const lowered = (baseline, current) => {
  const now = new Map(leaves(current))
  return leaves(baseline)
    .filter(([path, before]) => now.has(path) && now.get(path) < before && !reportedOnly(path, before))
    .map(([path, before]) => `${path}: ${before} -> ${now.get(path)}`)
}

/** Every project node as [`projects.<kind>.<name>`, node]. */
const nodes = (thresholds) =>
  Object.entries(thresholds.projects ?? {}).flatMap(([kind, group]) =>
    Object.entries(group ?? {}).map(([name, node]) => [`projects.${kind}.${name}`, node ?? {}]))

/** Each proved IR symbol the baseline lists that `current` no longer does, by its project. */
export const proofsLost = (baseline, current) => {
  const now = new Map(nodes(current))
  return nodes(baseline).flatMap(([at, node]) => {
    const kept = new Set(now.get(at)?.formal_verification?.ir_proved ?? [])
    return (node.formal_verification?.ir_proved ?? [])
      .filter((symbol) => !kept.has(symbol))
      .map((symbol) => `${at}.formal_verification.ir_proved lost ${symbol}`)
  })
}

/** Each project that had figures in the baseline and has none now. */
export const figuresDropped = (baseline, current) => {
  const now = new Map(nodes(current))
  return nodes(baseline)
    .filter(([at, node]) => node.formal_verification && now.has(at) && !now.get(at).formal_verification)
    .map(([at]) => `${at}: formal_verification dropped (an exemption needs an explicit policy change)`)
}

/** The old two-file layout in the new shape: the test thresholds unchanged,
 * and each proved symbol of the repository-wide floor under its program's node. */
export const fromOldLayout = (thresholds, floor) => {
  if (!Array.isArray(floor.ir_proved)) throw new Error(`${OLD_PROOF_FLOOR} has no ir_proved list`)
  const programs = {}
  for (const entry of floor.ir_proved) {
    const at = entry.indexOf(' :: ')
    if (at < 0) throw new Error(`${OLD_PROOF_FLOOR}: ${entry} is not <unit> :: <symbol>`)
    ;(programs[entry.slice(0, at)] ??= []).push(entry.slice(at + 4))
  }
  const emitted = Object.fromEntries(Object.entries(programs).map(([unit, symbols]) =>
    [unit, { formal_verification: { ir_proved: symbols.sort() } }]))
  return { ...thresholds, projects: { ...thresholds.projects, emitted_ir: emitted } }
}

/** The baseline in the new shape, from `read(path)` (text, or null when absent).
 * Fails closed: a baseline with neither layout is an error, never `{}`. */
export const baseline = (read) => {
  const current = read(THRESHOLDS)
  if (current !== null) return JSON.parse(current)
  const [old, floor] = [read(OLD_THRESHOLDS), read(OLD_PROOF_FLOOR)]
  if (old === null || floor === null) {
    throw new Error(`the baseline has neither ${THRESHOLDS} nor both ${OLD_THRESHOLDS} and ${OLD_PROOF_FLOOR}`)
  }
  return fromOldLayout(JSON.parse(old), JSON.parse(floor))
}

/** `path` at `ref`, or null when the ref exists and lacks it; an unknown ref throws. */
const atRef = (ref) => {
  execFileSync('git', ['rev-parse', '--verify', `${ref}^{commit}`], { stdio: 'ignore' })
  return (path) => {
    try {
      return execFileSync('git', ['show', `${ref}:${path}`], { encoding: 'utf8', stdio: ['ignore', 'pipe', 'ignore'] })
    } catch {
      return null
    }
  }
}

/** Every way `current` weakens `before`. */
export const drops = (before, current) =>
  [...lowered(before, current), ...proofsLost(before, current), ...figuresDropped(before, current)]

if (resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
  const ref = process.argv[2] ?? 'origin/main'
  const found = drops(baseline(atRef(ref)), JSON.parse(readFileSync(THRESHOLDS, 'utf8')))
  if (found.length > 0) {
    console.error(`Coverage thresholds only go up; ${found.length} lowered against ${ref}:\n${found.join('\n')}`)
    process.exit(1)
  }
  console.log(`Coverage thresholds and formal verification figures: none lowered against ${ref}`)
}
