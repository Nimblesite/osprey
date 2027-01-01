import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { job } from './ci-workflow-text.mjs'
import { matrixRows, steps } from './preflight.mjs'

export function registerProofContracts(proof) {
  test('every run gets the newest MutantKit, or fails', assertNewestJudge)
  test('the root job is red when code changed and nobody judged the proofs', assertProofsNotSkipped)
  test('the proof kernel and the Lean speed gate run on the staged build', () => {
    assertProofWorkflow(proof)
    assertProofCommands(proof)
    assertProofGraph(proof)
  })
}

// [PROOF-GUARD-LATEST] A planted GitHub: `gh` names a release and hands out its archive, and `git` knows the commit of its tag. Whoever asks it for the source is found out.
const GH = `#!/usr/bin/env bash
case "$*" in
  api*releases/latest*) [ -n "$NEWEST" ] && echo "$NEWEST" ;;
  "release download $NEWEST "*) while [ "$1" != --dir ]; do shift; done; [ -z "$GONE" ] && cp "$SHELF"/* "$2/" ;;
  *) exit 9 ;;
esac
`
const GIT = `#!/usr/bin/env bash
case "$*" in
  ls-remote*) printf '%s\\trefs/tags/x\\n' "$TAGGED" ;;
  *fetch*|*clone*|*checkout*) echo "$*" >> "$SHELF/../fetched" ;;
esac
`
function assertNewestJudge() {
  const box = mkdtempSync(join(tmpdir(), 'newest-judge-'))
  try {
    plantGitHub(box)
    for (const version of ['0.5.0', '0.5.1', '0.10.0', '1.0.0']) assertReleaseCounts(box, version)
    assertNeverItsSource(box)
    assertNothingElseCounts(box)
  } finally {
    rmSync(box, { recursive: true, force: true })
  }
}

function plantGitHub(box) {
  for (const folder of ['bin', 'shelf', 'pack/kit']) mkdirSync(join(box, folder), { recursive: true })
  writeFileSync(join(box, 'bin/gh'), GH, { mode: 0o755 })
  writeFileSync(join(box, 'bin/git'), GIT, { mode: 0o755 })
  writeFileSync(join(box, 'bin/uname'), '#!/usr/bin/env bash\n[ "$1" = -s ] && echo "${MACHINE:-Linux}" || echo x86_64\n', { mode: 0o755 })
  writeFileSync(join(box, 'pack/kit/crush.sh'), 'released')
}

function getJudge(box, env) {
  rmSync(join(box, 'kit'), { recursive: true, force: true })
  return spawnSync('bash', ['scripts/proof/compiled-proofs.sh', '--build', join(box, 'kit')], { encoding: 'utf8',
    env: { ...process.env, PATH: `${join(box, 'bin')}:${process.env.PATH}`, SHELF: join(box, 'shelf'), TAGGED: 'tagtagtag', GONE: '', ...env } })
}

function shelve(box, version) {
  const packed = spawnSync('bash', ['-ec', 'rm -f shelf/*; tar -C pack -czf "shelf/$0" kit; cd shelf; sha256sum "$0" > "$0.sha256"', `mutantkit-crush-${version}-linux-x86_64.tar.gz`], { cwd: box, encoding: 'utf8' })
  assert.equal(packed.status, 0, packed.stderr)
}

// The newest release counts, whatever it is by then.
function assertReleaseCounts(box, version) {
  shelve(box, version)
  const got = getJudge(box, { NEWEST: `v${version}` })
  assert.equal(got.status, 0, got.stderr)
  assert.match(got.stdout, new RegExp(`^MutantKit v${version}, commit tagtagtag[.]`, 'm'))
  assert.equal(readFileSync(join(box, 'kit/crush.sh'), 'utf8'), 'released')
  assert.equal(readFileSync(join(box, 'kit/COMMIT'), 'utf8'), 'tagtagtag\n')
}

// [PROOF-GUARD-LATEST] Only what MutantKit released: with no judge in the release or none for this machine it is red, and nobody fetches its source.
function assertNeverItsSource(box) {
  for (const [version, machine] of [['0.4.0', 'Linux'], ['0.5.1', 'Darwin']]) {
    shelve(box, '0.5.1')
    rmSync(join(box, 'fetched'), { force: true })
    assert.notEqual(getJudge(box, { NEWEST: `v${version}`, MACHINE: machine }).status, 0, `${version} on ${machine}`)
    assert.equal(existsSync(join(box, 'fetched')), false, 'the source was fetched')
    assert.equal(existsSync(join(box, 'kit/crush.sh')), false, 'a judge came from somewhere')
  }
}

function assertNothingElseCounts(box) {
  shelve(box, '1.0.0')
  assert.equal(getJudge(box, { NEWEST: '' }).status, 1, 'no lookup')
  assert.equal(getJudge(box, { NEWEST: 'nightly' }).status, 1, 'no version')
  assert.notEqual(getJudge(box, { NEWEST: 'v1.0.0', GONE: '1' }).status, 0, 'no archive')
  assert.notEqual(getJudge(box, { NEWEST: 'v1.0.1' }).status, 0, 'the archive of another version')
  assert.notEqual(getJudge(box, { NEWEST: 'v1.0.0', TAGGED: '' }).status, 0, 'no commit')
  writeFileSync(join(box, 'shelf/mutantkit-crush-1.0.0-linux-x86_64.tar.gz'), 'swapped')
  assert.equal(getJudge(box, { NEWEST: 'v1.0.0' }).status, 1, 'a swapped archive')
}

// [PROOF-GUARD-PLANTED] Skipped passes for every other job. Here it would let fake proofs in unseen.
function assertProofsNotSkipped() {
  for (const outputs of [{ code: 'true', benchmarks: 'false' }, { code: 'false', benchmarks: 'true' }]) {
    assert.equal(rootJob(outputs, {}).status, 0)
    assert.equal(rootJob(outputs, { analyse: 'skipped' }).status, 0)
    for (const name of ['build-mutantkit', 'test-proof-mutantkit', 'proof-verdict-halves', 'proof-verdict']) assertRootRed(outputs, name)
  }
  assert.equal(rootJob({ code: 'false', benchmarks: 'false' }, { 'proof-verdict': 'skipped' }).status, 0)
  assert.equal(rootJob({ code: 'false', benchmarks: 'false' }, { 'proof-verdict': 'failure' }).status, 1)
}

function rootJob(outputs, results) {
  const command = job('ci', '.github/workflows/ci.yml').match(/^        run: \|\n([\s\S]+)$/m)[1]
  const done = { analyse: 'success', 'test-proof-mutantkit': 'success', 'proof-verdict-halves': 'success', 'proof-verdict': 'success', 'build-mutantkit': 'success', ...results }
  const jobs = Object.fromEntries(Object.entries(done).map(([name, result]) => [name, { result, outputs: {} }]))
  const NEEDS = JSON.stringify({ changes: { result: 'success', outputs }, ...jobs })
  return spawnSync('bash', ['-e', '-c', command], { env: { ...process.env, NEEDS }, encoding: 'utf8' })
}

function assertRootRed(outputs, name) {
  for (const result of ['skipped', 'failure', 'cancelled']) {
    const red = rootJob(outputs, { [name]: result })
    assert.equal(red.status, 1, `${name}: ${result}`)
    assert.equal(red.stdout, `${name}: ${result}\n`)
  }
}

function assertProofWorkflow(proof) {
  assert.match(proof, /needs: \[changes, build, build-wasm-runtime, build-proof-bins\]/)
  // src/osprey/examples/proof/** classifies as code and src/toolchain/benchmarks/proof/** as
  // benchmarks; both outputs gate the job exactly as the changes job gates
  // its own benchmark steps.
  assert.match(proof, /needs\.changes\.outputs\.code == 'true' \|\| needs\.changes\.outputs\.benchmarks == 'true'/)
  assert.match(proof, /run: make -j3 _test_proof_ci/)
  const tools = readFileSync('scripts/ci/install-tools.sh', 'utf8')
  assert.match(proof, /install-tools\.sh proof wasm\n/)
  assert.match(tools, /^LLVM_VERSION=21$/m)
  assert.match(tools, /export_env MLIR_BIN "\/usr\/lib\/llvm-\$LLVM_VERSION\/bin"/)
  assert.match(proof, /timeout-minutes: 50/)
  // Lean is the speed gate's baseline, so the toolchain is pinned to an exact
  // release (`stable` floats) and a non-zero exit is never softened. The pin
  // lives in the tools' lean-toolchain, which the job installs and the tools
  // cache key hashes, so the two cannot disagree.
  assert.match(proof, /install-tools\.sh lean\n/)
  assert.match(tools, /--default-toolchain "\$\(cat src\/toolchain\/benchmarks\/proof\/tools\/lean-toolchain\)"/)
  assert.match(readFileSync('src/toolchain/benchmarks/proof/tools/lean-toolchain', 'utf8'), /^leanprover\/lean4:v\d+\.\d+\.\d+\n$/)
  assert.match(proof, /hashFiles\([^)]*src\/toolchain\/benchmarks\/proof\/tools\/lean-toolchain/)
  assert.doesNotMatch(proof + tools, /--default-toolchain stable/)
  assert.doesNotMatch(proof, /continue-on-error/)
  assert.doesNotMatch(proof, /\|\| true/)
}

function assertProofCommands(proof) {
  const commands = steps(proof).map(({ run }) => run)
  const exportCheck = 'bash scripts/proof/proof-export.sh --check'
  const required = [exportCheck, `${exportCheck} --theorem and_swap`, `${exportCheck} --theorem Nat.add_comm`,
    'node --test scripts/proof/test-proof-export.mjs', 'python3 scripts/proof/test-proof-openai.py',
    'node --test scripts/ci/ci-proof-schedule.test.mjs', 'make _test_tictactoe_proof', 'make ${{ matrix.gates }}',
    'make _check_error_model_probes']
  for (const command of required) assert.ok(commands.includes(command), `Missing proof check: ${command}`)
}

/** Two halves side by side, and one job that is good only when both are. */
function assertVerdict(ci) {
  const verdict = ci.slice(ci.indexOf('  proof-verdict:'), ci.indexOf('\n  test-extension:'))
  const halves = ci.slice(ci.indexOf('  proof-verdict-halves:'), ci.indexOf('\n  proof-verdict:'))
  assert.match(halves, /needs: \[changes, build-mutantkit, test-proof-mutantkit\]/)
  assert.match(halves, /fetch-depth: 0/)
  assert.match(halves, /fail-fast: false\n      matrix:\n        half: \[_mutantkit_verdict, _test_mutantkit\]\n/)
  assert.match(halves, /      - name: .+\n        run: make \$\{\{ matrix\.half \}\}\n/)
  assert.match(verdict, /needs: \[changes, proof-verdict-halves\]/)
  assert.match(verdict, /HALVES: \$\{\{ needs\.proof-verdict-halves\.result \}\}\n        run: test "\$HALVES" = success\n/)
  for (const half of [halves, verdict]) assert.doesNotMatch(half, /continue-on-error|\|\| true/)
  // [PROOF-GUARD-PLANTED] release.yml asks for this job by its name, and that name says that both halves passed.
  const named = /^    name: "(.+)"$/m.exec(verdict)[1]
  assert.ok(readFileSync('scripts/ci/tag-release.py', 'utf8').includes(`VERDICT = "${encodeURIComponent(named)}"`), named)
}

function assertProofGraph(proof) {
  const graph = readFileSync('scripts/make/proof.mk', 'utf8')
  assert.match(graph, /_test_proof_ci: _test_proof_kernel _test_disciplines \$\(PROOF_CORPUS_TARGETS\)\n\tOSPREY_BIN="\$\(abspath \$\(BIN\)\)" zsh src\/toolchain\/benchmarks\/proof\/run\.sh/)
  assert.match(graph, /PROOF_CORPUS_TARGETS := _test_proof_openai _test_proof_lean_core _test_proof_unicode/)
  assert.match(graph, /PROOF_BATCH_TARGETS := _test_proof_batch_gc _test_proof_batch_arc _test_proof_batch_wasm/)
  assert.match(graph, /\$\(PROOF_CORPUS_TARGETS\): \$\(PROOF_BATCH_TARGETS\)/)
  assert.match(graph, /python3 scripts\/proof\/proof-openai\.py --compiler \$\(abspath \$\(BIN\)\) --reuse-binaries/)
  assert.match(graph, /python3 scripts\/proof\/proof-openai\.py --corpus lean-core --compiler \$\(abspath \$\(BIN\)\) --reuse-binaries/)
  assert.match(graph, /python3 scripts\/proof\/test-proof-literals\.py/)
  assert.match(graph, /--compile --quiet --no-warnings --memory=\$\* -o target\/proof\/openai\/check-batch\.\$\*/)
  assert.match(graph, /--compile --quiet --no-warnings --target=wasm32 -o target\/proof\/openai\/check-batch\.wasm/)
  assert.doesNotMatch(graph, /--skip-lean|--memory=default|\|\| true/)
  // [PROOF-TRUST] Every emitted-IR proof gate runs, and a compiler-pass mutant
  // counts only when it changes the module and fails inside its theorem.
  for (const gate of ['ir-lean', 'arc-ir-lean', 'ownership-runtime-ir-lean', 'process-rules-ir-lean', 'arc-codegen-ir-lean',
    'safety-ir-lean', 'try-finally-ir-lean', 'bounds-phi-ir-lean', 'bounded-intervals-ir-lean', 'deadline-ir-lean',
    'tco-inline-ir-lean', 'loop-records-ir-lean', 'list-fusion-ir-lean', 'short-circuit-ir-lean']) {
    assert.match(graph, new RegExp(`bash scripts/proof/${gate}\\.sh "\\$\\(abspath \\$\\(BIN\\)\\)"`))
  }
  // One script proves both parts of the C runtime: ownership, and who frees a fiber.
  assert.match(graph, /^_test_gate_fiber-ir-lean: \$\(PROOF_BATCH_TARGETS\)\n\tbash scripts\/proof\/ownership-runtime-ir-lean\.sh --fiber "\$\(abspath \$\(BIN\)\)"$/m)
  // [IR-LEAN-OPERATORS] One script proves the operators, native and for wasm32.
  for (const [gate, target] of [['operators', 'native'], ['operators-wasm', 'wasm32'], ['flag-constants', 'flags'], ['flag-constants-wasm', 'flags-wasm32'], ['flag-pairs', 'pairs'], ['flag-pairs-wasm', 'pairs-wasm32']]) {
    assert.match(graph, new RegExp(`^_test_gate_${gate}-ir-lean: \\$\\(PROOF_BATCH_TARGETS\\)\n\tbash scripts/proof/operators-ir-lean\\.sh "\\$\\(abspath \\$\\(BIN\\)\\)" ${target}$`, 'm'))
  }
  // [IR-LEAN-DEADLINE-RELEASE] One script proves the deadline of each release.
  for (const [system, prefix] of [['linux', 'DEADLINE_RELEASE_PART=proofs '], ['windows', '']]) {
    assert.match(graph, new RegExp(`^_test_gate_deadline-${system}-ir-lean: \\$\\(PROOF_BATCH_TARGETS\\)\n\t${prefix}bash scripts/proof/deadline-release-ir-lean\\.sh "\\$\\(abspath \\$\\(BIN\\)\\)" ${system}$`, 'm'))
  }
  // [IR-LEAN-RESULT-EQUALITY] One script proves `any` inside a value and `structuralEquals` on two `Result`s.
  for (const values of ['any-inside', 'result-equality']) {
    assert.match(graph, new RegExp(`^_test_gate_${values}-ir-lean: \\$\\(PROOF_BATCH_TARGETS\\)\n\tbash scripts/proof/any-inside-ir-lean\\.sh "\\$\\(abspath \\$\\(BIN\\)\\)" ${values}$`, 'm'))
  }
  // One script proves the host rules and the FFI rules, each named by its gate.
  for (const rules of ['host', 'ffi']) {
    assert.match(graph, new RegExp(`^_test_gate_${rules}-rules-ir-lean: \\$\\(PROOF_BATCH_TARGETS\\)\n\tbash scripts/proof/host-rules-ir-lean\\.sh "\\$\\(abspath \\$\\(BIN\\)\\)" ${rules}$`, 'm'))
  }
  // [IR-LEAN-DIFFERENTIAL] The rules those proofs run on are held to LLVM's own answers.
  assert.match(graph, /^_test_gate_llvm-table: \$\(PROOF_BATCH_TARGETS\)\n\tbash scripts\/proof\/llvm-table\.sh\n\tbash scripts\/proof\/translator-cases\.sh "\$\(abspath \$\(BIN\)\)"$/m)
  // The model of the C runtime they call is held to the runtime itself.
  assert.match(graph, /^_test_gate_runtime-table:\n\tbash scripts\/proof\/runtime-table\.sh$/m)
  // The programs of ordinary effects that the model of `effect fn` writes are run by the compiler.
  assert.match(graph, /^_test_gate_effect-function:\n\tbash scripts\/proof\/effect-function\.sh "\$\(abspath \$\(BIN\)\)"$/m)
  // The list rules' IR proves in two parts, one CI job each; no combined gate is left behind.
  for (const part of ['trie', 'flat']) {
    assert.match(graph, new RegExp(`^_test_gate_list-${part}-rules-ir-lean: \\$\\(PROOF_BATCH_TARGETS\\)\n\tLIST_RULES_PART=${part} bash scripts/proof/list-rules-ir-lean\\.sh "\\$\\(abspath \\$\\(BIN\\)\\)"$`, 'm'))
  }
  assert.doesNotMatch(graph, /^_test_gate_list-rules-ir-lean:/m)
  assert.match(graph, /^_test_list_rules_proofs:\n\tbash scripts\/proof\/source-proofs\.sh list-rules [^\n]+\n\tbash scripts\/proof\/source-breaks\.sh list-rules [^\n]+\n\tbash scripts\/proof\/rules-agree\.sh list_rules [^\n]+$/m)
  // [PROOF-GUARD-RATCHET] [COVERAGE-PER-PROJECT] No recorded figure or proven name drops below main's.
  assert.match(readFileSync('scripts/ci/verify-threshold-ratchet.mjs', 'utf8'), /\[\.\.\.lowered\(before, current\), \.\.\.proofsLost\(before, current\), \.\.\.figuresDropped\(before, current\), \.\.\.recordChanged\(before, current\)\]/)
  assert.match(readFileSync('.github/workflows/ci.yml', 'utf8'), /node scripts\/ci\/verify-threshold-ratchet\.mjs FETCH_HEAD/)
  // Every IR-to-Lean gate runs in exactly one part of the proof job.
  const gates = graph.match(/^IR_LEAN_GATES := (.+)$/m)[1].split(' ')
  assert.deepEqual([...new Set(gates)], gates, 'no gate is listed twice')
  // [PROOF-GUARD-MUTANTKIT] MutantKit alone judges proofs. The auditor of the proof guard and the score tool stay deleted.
  const workflow = readFileSync('.github/workflows/ci.yml', 'utf8')
  for (const [name, text] of [['proof.mk', graph], ['ci.yml', workflow], ['proof-guard.sh', readFileSync('scripts/proof/proof-guard.sh', 'utf8')]]) {
    assert.doesNotMatch(text, /--audit|--used|_audit_|Audit\.lean|proof-coverage|score-run|own-check/, `${name} runs no other judge of proofs`)
  }
  // Every gate has a recipe, and compiles with the `lean` that asks what a file runs [PROOF-GUARD-COMPILES].
  for (const gate of gates) assert.match(graph, new RegExp(`^_test_gate_${gate}:( \\$\\(PROOF_BATCH_TARGETS\\))?\n\t[^\n]*bash scripts/proof/`, 'm'))
  assert.match(graph, /^export PATH := \$\(abspath scripts\/proof\/asked\):\$\(PATH\)$/m)
  // A gate that is too slow for one job refuses its mutants in another row: once, and all of them.
  const mutants = graph.match(/^PROOF_MUTANT_TARGETS := (.+)$/m)[1].split(' ')
  for (const target of mutants) {
    const gate = target.replace('_test_mutants_', '')
    const [, part, call] = graph.match(new RegExp(`^${target}:\n\t(\\w+_PART)=mutants (bash scripts/proof/[^\\n]+)$`, 'm'))
    assert.match(graph, new RegExp(`^_test_gate_${gate}: \\$\\(PROOF_BATCH_TARGETS\\)\n\t${part}=proofs ${call.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}$`, 'm'))
    assert.equal(matrixRows(proof).filter((row) => (row.gates ?? '').split(' ').includes(target)).length, 1, `${target} runs in one row`)
  }
  // A test without a theorem: it replays nothing, so it runs once and no gate counts it.
  const tests = graph.match(/^PROOF_COMMAND_TESTS := (.+)$/m)[1].split(' ')
  for (const target of tests) assert.equal(matrixRows(proof).filter((row) => (row.gates ?? '').split(' ').includes(target)).length, 1, `${target} runs in one row`)
  // A slow gate may split across rows by kernel backend (PROOF_BACKENDS); every
  // gate still replays on every backend exactly once.
  const backends = ['gc', 'arc', 'wasm']
  const split = matrixRows(proof).flatMap((row) => (row.gates ?? '').split(' ').filter((target) => target && !mutants.includes(target) && !tests.includes(target))
    .flatMap((gate) => (row.backends ? row.backends.split(' ') : backends).map((backend) => `${gate} ${backend}`)))
  assert.deepEqual([...split].sort(), gates.flatMap((gate) => backends.map((backend) => `_test_gate_${gate} ${backend}`)).sort(),
    'each gate runs on each backend in exactly one part')
  assert.match(readFileSync('scripts/proof/replay.sh', 'utf8'), /for backend in \$\{PROOF_BACKENDS:-gc arc wasm\}; do/)
  const ci = workflow
  // [PROOF-GUARD-MISSING] A proof that shipped code lacks fails the required check, in a job of
  // its own that waits for nothing and that nothing can skip.
  const missing = ci.slice(ci.indexOf('  missing-proofs:'), ci.indexOf('\n  test-c-runtime:'))
  assert.deepEqual(steps(missing).map(({ run }) => run).filter(Boolean), ['bash scripts/proof/proof-guard.sh --missing'])
  assert.doesNotMatch(missing, /\bif:|needs:|continue-on-error|\|\|/)
  assert.match(ci, /^      - missing-proofs$/m)
  // The list only grows: what shipped code owes is answered, never crossed off.
  const owed = readFileSync('scripts/proof/proof-guard/owed.txt', 'utf8').split('\n').filter((line) => line.trim() && !line.startsWith('#'))
  assert.ok(owed.length >= 33, `owed.txt holds ${owed.length} lines and had 33`)
  // [PROOF-GUARD-TESTED] Every runner that evidence.txt names is run by one job, no job is idle, and nothing softens it.
  const breaks = ci.slice(ci.indexOf('  test-proof-breaks:'), ci.indexOf('\n  missing-proofs:'))
  const runners = readFileSync('scripts/proof/proof-guard/evidence.txt', 'utf8').split('\n').filter((line) => !line.startsWith('#'))
    .map((line) => line.split('|').map((field) => field.trim())).filter(([, kind]) => kind === 'tested').map(([, , runner]) => runner)
  const groups = [...breaks.matchAll(/breaks: bash scripts\/proof\/proof-guard-tested\.sh --run (?:(\w+)|"([\w -]+)")$/gm)].map(([, kind, runner]) => kind ?? runner)
  assert.equal(groups.length, breaks.match(/breaks: /g).length)
  const runs = (group, runner) => `${runner} `.startsWith(`${group} `)
  for (const runner of new Set(runners)) assert.equal(groups.filter((group) => runs(group, runner)).length, 1, `one job runs the breaks of '${runner}'`)
  for (const group of groups) assert.ok(runners.some((runner) => runs(group, runner)), `'${group}' has breaks to run`)
  assert.match(breaks, /run: \$\{\{ matrix\.breaks \}\}\n/)
  assert.doesNotMatch(breaks, /continue-on-error|\|\|/)
  assert.match(ci, /^      - test-proof-breaks$/m)
  // [PROOF-GUARD-MUTANTKIT] Every part of the proof files is judged, and no way round the verdict.
  const judged = ci.slice(ci.indexOf('  test-proof-mutantkit:'), ci.indexOf('\n  proof-verdict-halves:'))
  const parts = /part: \[([^\]]+)\]/.exec(judged)[1].split(', ')
  assert.deepEqual(parts, parts.map((_, index) => `${index + 1}/${parts.length}`))
  assert.match(judged, /run: make _mutantkit PART=\$\{\{ matrix\.part \}\}\n/)
  assertVerdict(ci)
  const fakes = readFileSync('scripts/proof/proof-guard/fakes/list.txt', 'utf8').split('\n').filter((line) => line && !line.startsWith('#')).map((line) => line.split(' | '))
  for (const kind of ['generated code', 'emitted code']) {
    for (const what of ['true no matter what', 'survives when the shipped code is broken', 'only chosen inputs', 'an assumption', 'about a copy']) {
      assert.ok(fakes.some(([, , , fake, why]) => fake.startsWith(`${kind}: ${what}`) && why !== 'GAP'), `${kind}: ${what}`)
    }
  }
  assert.ok(fakes.some(([, , , fake]) => fake === 'generated code: a swapped compiled file'))
  assert.doesNotMatch(judged, /continue-on-error|\|\| true/)
  for (const job of ['build-mutantkit', 'test-proof-mutantkit', 'proof-verdict-halves', 'proof-verdict']) assert.match(ci, new RegExp(`^      - ${job}$`, 'm'))
  assertProofRows(proof, graph)
  assert.match(ci, /^      - test-proof$/m)
}

/** Each part of the proof job is there once and does something, and each step and each target that is named is there. */
function assertProofRows(proof, graph) {
  const rows = matrixRows(proof)
  const parts = rows.map((row) => row.part)
  assert.deepEqual([...new Set(parts)], parts, 'no two rows go by one name')
  const asked = [...proof.matchAll(/if: \$\{\{ matrix\.part == '([^']+)' \}\}/g)].map(([, part]) => part)
  assert.deepEqual(asked.filter((part) => !parts.includes(part)), [], 'a step waits for a part that no row has')
  assert.deepEqual(rows.filter((row) => !row.gates && !asked.includes(row.part)).map((row) => row.part), [], 'a row runs nothing of its own')
  const targets = rows.flatMap((row) => (row.gates ?? '').split(' ').filter(Boolean))
  assert.deepEqual(targets.filter((target) => !graph.includes(`\n${target}:`)), [], 'a row runs a target that has no recipe')
}
