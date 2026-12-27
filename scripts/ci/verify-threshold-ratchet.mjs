// Coverage thresholds only go up (#232): every number in coverage-thresholds.json
// is compared with the same path in the baseline (main's copy), and any that
// dropped fails the check. [PROOF-COVERAGE-RATCHET] In a formal verification
// figure, `proven` never drops and no proven name disappears, in any project.
// `percent` never drops in a total, or in a project from 30%; below that, new
// unproven code may lower it. `total` is the size of the code and may go either
// way. A key that disappears with its project is caught by the per-language
// gates' completeness checks instead.
import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

export const THRESHOLDS = 'coverage-thresholds.json'
/** 30%: from here up a project's formal verification percentage only goes up. */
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

/** A number that may drop: the size of the code, or a project's percentage below 30%. */
const mayDrop = (path, before) =>
  path.includes('.formal_verification.') && (path.endsWith('.total')
    || (path.endsWith('.percent') && !path.startsWith('projects.scores.') && before < ENFORCED))

/** Each threshold in `current` lower than the same path in `baseline`. */
export const lowered = (baseline, current) => {
  const now = new Map(leaves(current))
  return leaves(baseline)
    .filter(([path, before]) => now.has(path) && now.get(path) < before && !mayDrop(path, before))
    .map(([path, before]) => `${path}: ${before} -> ${now.get(path)}`)
}

/** Every project node as [`projects.<kind>.<name>`, node]. */
const nodes = (thresholds) =>
  Object.entries(thresholds.projects ?? {}).flatMap(([kind, group]) =>
    Object.entries(group ?? {}).map(([name, node]) => [`projects.${kind}.${name}`, node ?? {}]))

/** Every figure of every project as [`projects.<kind>.<name>.formal_verification.<score>`, figure]. */
const figures = (thresholds) =>
  nodes(thresholds).flatMap(([at, node]) =>
    Object.entries(node.formal_verification ?? {}).map(([score, figure]) => [`${at}.formal_verification.${score}`, figure]))

/** Each proven name the baseline lists that `current` no longer does, by its figure. */
export const proofsLost = (baseline, current) => {
  const now = new Map(figures(current))
  return figures(baseline).flatMap(([at, figure]) => {
    const kept = new Set(now.get(at)?.names ?? [])
    return (figure.names ?? []).filter((name) => !kept.has(name)).map((name) => `${at}.names lost ${name}`)
  })
}

/** Each figure of the baseline that its project, which is still there, no longer states. */
export const figuresDropped = (baseline, current) => {
  const [now, left] = [new Map(figures(current)), new Set(nodes(current).map(([at]) => at))]
  return figures(baseline)
    .filter(([at]) => !now.has(at) && left.has(at.split('.formal_verification.')[0]))
    .map(([at]) => `${at} dropped: a project states every figure it has, also at 0%`)
}

// [COVERAGE-MOVE] Main still states each project's figures in the old shape:
// `code`, `ir` with `ir_proved`, or a reason to have none. Delete `RETIRED`,
// `fromOldFigures` and their test in the PR after the new shape lands.
/** Functions that main proved in an example program and that no longer exist:
 * `@osprey/bounded` now generates the ends of a product from a proven definition
 * (interval_math.lean), so the three list helpers behind them are gone. */
export const RETIRED = {
  'src/osprey/examples/proof/safety/bounded_intervals (--memory=arc)': [
    '__osp_7x626f756e646564_6x426f756e6473_4x68656164', // Bounds::head
    '__osp_7x626f756e646564_6x426f756e6473_6x6c6f77657374', // Bounds::lowest
    '__osp_7x626f756e646564_6x426f756e6473_7x68696768657374', // Bounds::highest
  ],
}

/** The old figures in the new shape. An example program keeps its percentage and
 * each proven name. The old `code` figures go: they also counted proofs for
 * inputs somebody picked, so the new ones do not measure the same thing. */
export const fromOldFigures = (thresholds) => {
  const { emitted_ir: programs, ...projects } = thresholds.projects
  if (!programs) return thresholds
  const converted = Object.entries(programs).map(([name, { formal_verification: old }]) => {
    const names = (old.ir_proved ?? []).filter((symbol) => !RETIRED[name]?.includes(symbol))
    const percent = RETIRED[name] || old.ir === undefined ? {} : { percent: old.ir }
    return [name, { formal_verification: { ir_to_lean: { ...percent, names } } }]
  })
  const plain = Object.entries(projects).map(([kind, group]) => [kind, Object.fromEntries(
    Object.entries(group).map(([name, { formal_verification: _old, ...node }]) => [name, node]))])
  return { ...thresholds, projects: { ...Object.fromEntries(plain), example_programs: Object.fromEntries(converted) } }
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
  if (current !== null) return fromOldFigures(JSON.parse(current))
  const [old, floor] = [read(OLD_THRESHOLDS), read(OLD_PROOF_FLOOR)]
  if (old === null || floor === null) {
    throw new Error(`the baseline has neither ${THRESHOLDS} nor both ${OLD_THRESHOLDS} and ${OLD_PROOF_FLOOR}`)
  }
  return fromOldFigures(fromOldLayout(JSON.parse(old), JSON.parse(floor)))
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
