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
import { isDeepStrictEqual } from 'node:util'

export const THRESHOLDS = 'coverage-thresholds.json'
/** 30%: from here up a project's formal verification percentage only goes up. */
export const ENFORCED = 30
/** What main recorded of the example programs before proofs were signed. */
export const RECORD = 'unsigned_example_proofs'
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

/** Every example program whose old record differs from the baseline's
 * [PROOF-COVERAGE-UNSIGNED-RECORD]. Main wrote it before proofs were signed. It
 * is kept as it was, counts in no score, and nothing in it may change. */
export const recordChanged = (baseline, current) => {
  const [before, now] = [baseline, current].map((file) => file[RECORD]?.programs ?? {})
  return [...new Set([...Object.keys(before), ...Object.keys(now)])]
    .filter((name) => !isDeepStrictEqual(before[name], now[name]))
    .map((name) => `${RECORD}.programs.${name} is not what the baseline records`)
}

/** The baseline, from `read(path)` (text, or null when absent). Fails closed: a
 * baseline without thresholds is an error, never `{}`. */
export const baseline = (read) => {
  const text = read(THRESHOLDS)
  if (text === null) throw new Error(`the baseline has no ${THRESHOLDS}`)
  return JSON.parse(text)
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
  [...lowered(before, current), ...proofsLost(before, current), ...figuresDropped(before, current), ...recordChanged(before, current)]

if (resolve(process.argv[1] ?? '') === fileURLToPath(import.meta.url)) {
  const ref = process.argv[2] ?? 'origin/main'
  const found = drops(baseline(atRef(ref)), JSON.parse(readFileSync(THRESHOLDS, 'utf8')))
  if (found.length > 0) {
    console.error(`Coverage thresholds only go up; ${found.length} lowered against ${ref}:\n${found.join('\n')}`)
    process.exit(1)
  }
  console.log(`Coverage thresholds and formal verification figures: none lowered against ${ref}`)
}
