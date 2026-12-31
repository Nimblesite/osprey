#!/usr/bin/env node
// The release pipeline is the one workflow nobody watches until it matters, and
// it had four separate ways to publish nothing and report success: win32 build
// and VSIX legs marked `continue-on-error`, runtime archives copied with `||
// true`, a token probe that turned a missing credential into a skipped publish,
// and `git commit || exit 0` swallowing a failed tap push. Each was defensible
// on its own; together they meant "green" did not mean "released".
//
// Removing them is not enough, because the failure mode that survives is a job
// that never runs: GitHub scores a skipped job as green, so a wrong `if:` or an
// unset scope output silently produces a release that shipped nothing. The
// `release-complete` job in release.yml is the backstop for that, and this
// check is the backstop for the backstop — it fails the PR that would let any
// of it back in.
//
// Like verify-node-deps-guard.mjs this is a script inside an existing job,
// which the root `ci` job already needs.
import { isDeepStrictEqual } from 'node:util'
import { readFileSync, readdirSync } from 'node:fs'

const WORKFLOW_DIR = '.github/workflows'
const RELEASE_WORKFLOW = 'release.yml'
const GATE_JOB = 'release-complete'
const GATE_CONDITION = "if: always() && github.ref_type == 'tag'"

// A run step may not tolerate a failure. One does, for a reason that holds: it
// is followed by an explicit check that fails loudly on the bad case, so the
// tolerance buys a clear diagnostic rather than hiding anything.
//
// The set is compared exactly. An entry matching nothing fails too — a stale
// exemption is a hole with nobody looking at it.
const REVIEWED_TOLERANCES = []

const SWALLOWS = [
  { pattern: /continue-on-error/, name: 'continue-on-error' },
  { pattern: /\|\|\s*true\b/, name: '|| true' },
  { pattern: /\|\|\s*exit 0\b/, name: '|| exit 0' },
]

const isComment = (line) => line.trimStart().startsWith('#')

const workflowFiles = readdirSync(WORKFLOW_DIR).filter((name) => name.endsWith('.yml') || name.endsWith('.yaml'))

const readWorkflow = (file) => readFileSync(`${WORKFLOW_DIR}/${file}`, 'utf8').split('\n')

// Every tolerated line across the tree, as {file, line, text, swallow}.
const toleranceSites = workflowFiles.flatMap((file) =>
  readWorkflow(file)
    .map((text, index) => ({ file, line: index + 1, text }))
    .filter(({ text }) => !isComment(text))
    .flatMap((site) => SWALLOWS.filter(({ pattern }) => pattern.test(site.text)).map(({ name }) => ({ ...site, swallow: name }))),
)

const isReviewed = (site) =>
  REVIEWED_TOLERANCES.some((entry) => entry.file === site.file && site.text.includes(entry.fragment))

const unreviewed = toleranceSites
  .filter((site) => !isReviewed(site))
  .map((site) => `${site.file}:${site.line}: \`${site.swallow}\` — a failed step here reports success`)

const stale = REVIEWED_TOLERANCES.filter(
  (entry) => !toleranceSites.some((site) => site.file === entry.file && site.text.includes(entry.fragment)),
).map((entry) => `reviewed tolerance no longer present: ${entry.file} \`${entry.fragment}\` — delete the entry`)

// ---- The release backstop must name every job it is backstopping ------------

const releaseLines = readWorkflow(RELEASE_WORKFLOW)

const jobsStart = releaseLines.findIndex((line) => line === 'jobs:')

const allJobNames = releaseLines
  .slice(jobsStart + 1)
  .filter((line) => !isComment(line))
  .map((line) => line.match(/^ {2}([A-Za-z][A-Za-z0-9_-]*):\s*$/))
  .filter((match) => match !== null)
  .map((match) => match[1])

const takeWhile = (items, keep) => {
  const stop = items.findIndex((item) => !keep(item))
  return stop === -1 ? items : items.slice(0, stop)
}

const jobStart = (name) => releaseLines.findIndex((line) => line === `  ${name}:`)
const readJob = (name) => {
  const start = jobStart(name)
  return start === -1 ? [] : takeWhile(releaseLines.slice(start + 1), (line) => !/^ {2}[A-Za-z]/.test(line))
}
// [RELEASE-DISPATCH] The manual start releases nothing: on a branch only, it tags the commit and starts this workflow on
// the tag, where every rule below holds. A job that does anything else is held to those rules itself.
const TAGS_ONLY = "if: github.event_name == 'workflow_dispatch' && github.ref_type == 'branch'"
const TAGS_BY = ['- name: Install the released Osprey', 'run: bash scripts/ci/install-tools.sh released-osprey',
  '- name: Check, tag and start', 'env:', 'GH_TOKEN: ${{ github.token }}', 'TAG: ${{ inputs.tag }}', 'run: |',
  'osprey-release scripts/ci/tag-release.py --run --quiet | tee tagged.log', "tail -1 tagged.log | grep -q ', 0 failed$'"]
const tagsOnly = (name) => {
  const block = readJob(name).filter((line) => !isComment(line)).map((line) => line.trim()).filter(Boolean)
  return block.includes(TAGS_ONLY) && isDeepStrictEqual(block.slice(-TAGS_BY.length), TAGS_BY)
    && block.filter((line) => /^(- )?(run|uses):/.test(line)).length === 3
}
const jobNames = allJobNames.filter((name) => !tagsOnly(name))
const gateStart = jobStart(GATE_JOB)
const gateBlock = readJob(GATE_JOB)

// Azure identifiers live in the same protected environment as publishing.
const credentialEnvironmentMissing = readJob('preflight').includes('    environment: release')
  ? []
  : [`${RELEASE_WORKFLOW}: preflight must use the release environment to read its publish credentials`]

// `needs:` is either an inline flow sequence or a block list of `- name`.
const NEEDS_ITEM = /^ {6}- ([A-Za-z][A-Za-z0-9_-]*)\s*$/
const readNeeds = (block) => {
  const at = block.findIndex((line) => /^ {4}needs:/.test(line))
  if (at === -1) return []
  const inline = block[at].match(/needs:\s*\[(.*)\]/) ?? block[at].match(/needs:\s*([A-Za-z][A-Za-z0-9_-]*)$/)
  if (inline) return inline[1].split(',').map((name) => name.trim()).filter(Boolean)
  return takeWhile(block.slice(at + 1), (line) => NEEDS_ITEM.test(line)).map((line) => line.match(NEEDS_ITEM)[1])
}

const backstopped = jobNames.filter((name) => name !== GATE_JOB)
const declared = readNeeds(gateBlock)
const unguarded = backstopped
  .filter((name) => !declared.includes(name))
  .map((name) => `${RELEASE_WORKFLOW}: job \`${name}\` is not in \`${GATE_JOB}\`'s needs — it can skip and the release still reports green`)
const phantom = declared
  .filter((name) => !backstopped.includes(name))
  .map((name) => `${RELEASE_WORKFLOW}: \`${GATE_JOB}\` needs \`${name}\`, which is not a job in this workflow`)

// [RELEASE-SIGN-OFF] A job that waits for nothing, or that runs whatever happened, would publish an unsigned commit.
const SIGNED = 'signed-off'
const REPORTS_ONLY = [GATE_JOB, 'smoke']
const runsAnyway = (name) => readJob(name).some((line) => /^ {4}if:.*(always|failure|cancelled)\(\)/.test(line) && !line.includes("needs.audit.result == 'success'"))
const unsigned = jobNames
  .filter((name) => name !== SIGNED && (readNeeds(readJob(name)).length === 0 || (runsAnyway(name) && !REPORTS_ONLY.includes(name))))
  .map((name) => `${RELEASE_WORKFLOW}: job \`${name}\` runs without the sign-off of two agents — it needs \`${SIGNED}\``)
  .concat(jobNames.includes(SIGNED) && readJob(SIGNED).some((line) => line.includes('scripts/ci/release-signed.py')) ? [] : [`${RELEASE_WORKFLOW}: no \`${SIGNED}\` job reads the signatures`])
  // [RELEASE-PROVEN] The same job asks whether CI's planted fakes were refused on this code.
  .concat(readJob(SIGNED).some((line) => line.trim() === 'RULE=proven osprey-release scripts/ci/tag-release.py --run --quiet | tee proven.log') ? [] : [`${RELEASE_WORKFLOW}: \`${SIGNED}\` does not ask whether MutantKit refused the planted fakes`])

const conditionMissing = gateBlock.some((line) => line.trim() === GATE_CONDITION)
  ? []
  : [`${RELEASE_WORKFLOW}: \`${GATE_JOB}\` must be \`${GATE_CONDITION}\` or it is skipped by the failure it exists to catch`]

// ---- The Windows release must ship the C runtime that Windows CI ran --------
// [RUNTIME-RELEASE-COMPILER] One action builds it, with the clang that the runtime's proofs are about. A release that
// builds its own instead ships code that no test ran and no proof is about.
const WINDOWS_RUNTIME_ACTION = 'uses: ./.github/actions/windows-runtime'
const uses = (file, text) => readWorkflow(file).some((line) => line.trim().replace(/^- /, '') === text)
const windowsRuntimeDrift = [RELEASE_WORKFLOW, 'ci-windows.yml']
  .filter((file) => !uses(file, WINDOWS_RUNTIME_ACTION))
  .map((file) => `${file}: the Windows C runtime must come from \`${WINDOWS_RUNTIME_ACTION}\``)
  .concat(readJob('build').some((line) => /make _runtime\b.*(?:gcc|MKDIR)|shell: msys2/.test(line))
    ? [`${RELEASE_WORKFLOW}: \`build\` must take the Windows C runtime from \`windows-runtime\`, not build its own`]
    : [])

// ---- wasm32 releases must carry the runtimes the compiler links -------------
// The wasm applications happen to build these archives through order-only Make
// prerequisites, but a release contract cannot depend on that incidental build
// graph. Build them explicitly and make Package reject either omission (#420).
const readStep = (job, name) => {
  const block = readJob(job)
  const start = block.findIndex((line) => line === `      - name: ${name}`)
  return start === -1 ? [] : takeWhile(block.slice(start + 1), (line) => !/^ {6}- /.test(line))
}
const WASM_RUNTIME_ARCHIVES = ['libosprey_runtime_wasm_arc.a', 'libosprey_runtime_wasm_ownership.a']
const linuxWasmStep = readStep('build', 'Build wasm runtime archives (Linux)')
const packageStep = readStep('build', 'Package')
const wasmRuntimeBuildMissing = linuxWasmStep.some((line) => line.trim() === 'make _runtime_wasm')
  ? []
  : [`${RELEASE_WORKFLOW}: the WASI-enabled Linux build must explicitly run make _runtime_wasm`]
const wasmRuntimePackageGaps = WASM_RUNTIME_ARCHIVES
  .filter((archive) => !packageStep.some((line) => line.includes(archive)))
  .map((archive) => `${RELEASE_WORKFLOW}: Package must require ${archive} in the Linux tarball`)

// ---- A gate that cannot run must not report success -------------------------

const brokenParser = []
if (jobsStart === -1) brokenParser.push(`no \`jobs:\` key in ${RELEASE_WORKFLOW} — the parser is broken, not the workflow`)
if (gateStart === -1) brokenParser.push(`no \`${GATE_JOB}\` job in ${RELEASE_WORKFLOW} — the release backstop is gone`)
if (jobNames.length < 8) brokenParser.push(`parsed only ${jobNames.length} jobs from ${RELEASE_WORKFLOW} — the parser is broken`)
if (workflowFiles.length < 4) brokenParser.push(`found only ${workflowFiles.length} workflow files — this check is scanning nothing`)

const failures = [
  ...brokenParser,
  ...unreviewed,
  ...stale,
  ...unguarded,
  ...phantom,
  ...conditionMissing,
  ...unsigned,
  ...credentialEnvironmentMissing,
  ...windowsRuntimeDrift,
  ...wasmRuntimeBuildMissing,
  ...wasmRuntimePackageGaps,
]

if (failures.length > 0) {
  console.error('release gate guard: FAIL')
  for (const failure of failures) console.error(`  - ${failure}`)
  console.error('\nA release that cannot publish must go red. Fix the workflow, or add a')
  console.error('reviewed entry to REVIEWED_TOLERANCES with the reason it is safe.')
  process.exit(1)
}

console.error(
  `release gate guard: OK (${workflowFiles.length} workflows scanned, ${backstopped.length} release jobs all backstopped by ${GATE_JOB})`,
)
