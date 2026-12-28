import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { matrixRows, steps } from './preflight.mjs'

export function registerProofContracts(proof) {
  test('the proof kernel and the Lean speed gate run on the staged build', () => {
    assertProofWorkflow(proof)
    assertProofCommands(proof)
    assertProofGraph(proof)
  })
}

function assertProofWorkflow(proof) {
  assert.match(proof, /needs: \[changes, build\]/)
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
    'tco-inline-ir-lean', 'loop-records-ir-lean', 'list-fusion-ir-lean', 'short-circuit-ir-lean',
    'any-inside-ir-lean']) {
    assert.match(graph, new RegExp(`bash scripts/proof/${gate}\\.sh "\\$\\(abspath \\$\\(BIN\\)\\)"`))
  }
  // [IR-LEAN-OPERATORS] One script proves the operators, native and for wasm32.
  for (const [gate, target] of [['operators', 'native'], ['operators-wasm', 'wasm32'], ['flag-constants', 'flags'], ['flag-constants-wasm', 'flags-wasm32'], ['flag-pairs', 'pairs'], ['flag-pairs-wasm', 'pairs-wasm32']]) {
    assert.match(graph, new RegExp(`^_test_gate_${gate}-ir-lean: \\$\\(PROOF_BATCH_TARGETS\\)\n\tbash scripts/proof/operators-ir-lean\\.sh "\\$\\(abspath \\$\\(BIN\\)\\)" ${target}$`, 'm'))
  }
  // [IR-LEAN-DEADLINE-RELEASE] One script proves the deadline of each release.
  for (const system of ['linux', 'windows']) {
    assert.match(graph, new RegExp(`^_test_gate_deadline-${system}-ir-lean: \\$\\(PROOF_BATCH_TARGETS\\)\n\tbash scripts/proof/deadline-release-ir-lean\\.sh "\\$\\(abspath \\$\\(BIN\\)\\)" ${system}$`, 'm'))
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
  assert.match(graph, /^_test_list_rules_proofs:\n(\t[^\n]+\n)*\t[^\n]*proof-guard\.sh --audit _test_list_rules_proofs$/m)
  // [PROOF-COVERAGE-RATCHET] [COVERAGE-PER-PROJECT] The coverage gate holds each
  // project's figure to exactly its committed floor (never a bare minimum), and no
  // figure or proved symbol drops below main's.
  assert.match(graph, /proof-coverage-sum --ratchet \$\(PROOF_COVERAGE_FLOOR\) \$\(PROOF_COVERAGE_DIR\)/)
  // [PROOF-COVERAGE-SCORES] One floor over everything would add different scores together.
  assert.doesNotMatch(graph, /proof-coverage-sum --min/)
  assert.match(readFileSync('scripts/ci/verify-threshold-ratchet.mjs', 'utf8'), /\[\.\.\.lowered\(before, current\), \.\.\.proofsLost\(before, current\), \.\.\.figuresDropped\(before, current\), \.\.\.recordChanged\(before, current\)\]/)
  assert.match(readFileSync('.github/workflows/ci.yml', 'utf8'), /node scripts\/ci\/verify-threshold-ratchet\.mjs FETCH_HEAD/)
  // [PROOF-COVERAGE-IR] Every IR-to-Lean gate runs in
  // exactly one part of the proof job and uploads its translation, and the
  // coverage job runs only after all of them (its cross-check reads their runs),
  // on the prebuilt tools, and can never be skipped or soft-failed.
  const gates = graph.match(/^IR_LEAN_GATES := (.+)$/m)[1].split(' ')
  // [PROOF-GUARD-AUDIT] The guard questions the proofs of every gate right after its commands, and those of
  // the garbage-collected builds and second modules once more, each in the row that runs its gate.
  for (const gate of gates) {
    assert.match(graph, new RegExp(`^_test_gate_${gate}:( \\$\\(PROOF_BATCH_TARGETS\\))?\n(\t[^\n]+\n)+\t\\$\\(call with_proofs,[^)]+\\)/proof-guard\\.sh --audit _test_gate_${gate}( Emitted\\w*)?$`, 'm'))
  }
  const audits = graph.match(/^PROOF_GC_AUDITS := (.+)$/m)[1].split(' ')
  for (const audit of audits) {
    // The audit asks about the build or the module that the gate's own guard line does not.
    const [, gate, ...asked] = graph.match(new RegExp(`^${audit}: (_test_gate_\\S+)\n\t\\$\\(call with_proofs,([^)]+/(?:gc|emitted))\\)/proof-guard\\.sh --audit ${audit} (Emitted\\w+)$`, 'm')) ?? assert.fail(`${audit} asks the guard about one module`)
    const [, ...own] = graph.match(new RegExp(`^\t\\$\\(call with_proofs,([^)]+)\\)/proof-guard\\.sh --audit ${gate}(?: (Emitted\\w*))?$`, 'm'))
    assert.notDeepEqual(asked, own, `${audit} asks about proofs that ${gate} does not`)
    assert.equal(asked[0].split('/')[0], own[0].split('/')[0], `${audit} reads the output of its own gate`)
    const rows = matrixRows(proof).map((row) => (row.gates ?? '').split(' ')).filter((targets) => targets.includes(audit))
    assert.deepEqual(rows.map((targets) => targets.includes(gate)), [true], `${audit} runs once, beside its gate`)
  }
  // A gate that is too slow for one job refuses its mutants in another row: once, and all of them.
  const mutants = graph.match(/^PROOF_MUTANT_TARGETS := (.+)$/m)[1].split(' ')
  for (const target of mutants) {
    const gate = target.replace('_test_mutants_', '')
    const [, part] = graph.match(new RegExp(`^${target}:\n\t(\\w+_PART)=mutants bash scripts/proof/${gate}\\.sh "`, 'm'))
    assert.match(graph, new RegExp(`^_test_gate_${gate}: \\$\\(PROOF_BATCH_TARGETS\\)\n\t${part}=proofs bash scripts/proof/${gate}\\.sh "`, 'm'))
    assert.equal(matrixRows(proof).filter((row) => (row.gates ?? '').split(' ').includes(target)).length, 1, `${target} runs in one row`)
  }
  // A test without a theorem: it replays nothing, so it runs once and no gate counts it.
  const tests = graph.match(/^PROOF_COMMAND_TESTS := (.+)$/m)[1].split(' ')
  for (const target of tests) assert.equal(matrixRows(proof).filter((row) => (row.gates ?? '').split(' ').includes(target)).length, 1, `${target} runs in one row`)
  // A slow gate may split across rows by kernel backend (PROOF_BACKENDS); every
  // gate still replays on every backend exactly once.
  const backends = ['gc', 'arc', 'wasm']
  const split = matrixRows(proof).flatMap((row) => (row.gates ?? '').split(' ').filter((target) => target && !audits.includes(target) && !mutants.includes(target) && !tests.includes(target))
    .flatMap((gate) => (row.backends ? row.backends.split(' ') : backends).map((backend) => `${gate} ${backend}`)))
  assert.deepEqual([...split].sort(), gates.flatMap((gate) => backends.map((backend) => `_test_gate_${gate} ${backend}`)).sort(),
    'each gate runs on each backend in exactly one part')
  assert.match(readFileSync('scripts/proof/replay.sh', 'utf8'), /for backend in \$\{PROOF_BACKENDS:-gc arc wasm\}; do/)
  assert.match(proof, /path: \|\n\s+target\/proof\/\*\/emitted\/\n\s+target\/proof\/lemmas\/\n\s+if-no-files-found: error/)
  const ci = readFileSync('.github/workflows/ci.yml', 'utf8')
  const coverage = ci.slice(ci.indexOf('  test-proof-coverage:'), ci.indexOf('\n  test-proof-breaks:'))
  assert.match(coverage, /needs: \[changes, build, test-proof, test-proof-parts\]/)
  assert.match(coverage, /pattern: proof-emitted-\*\n\s+path: target\/proof\n\s+merge-multiple: true/)
  assert.match(coverage, /run: make _test_proof_coverage SCORE_PARTS=target\/score-parts\n\s+env:\n\s+OSPREY_PREBUILT: "1"\n/)
  assert.doesNotMatch(coverage, /continue-on-error|if: always\(\)/)
  assert.match(ci, /^      - test-proof-coverage$/m)
  assert.doesNotMatch(graph, /proof-coverage-sum[^\n]*\|\||proof-coverage repo[^\n]*\|\|/)
  const crosscheck = readFileSync('src/toolchain/benchmarks/proof/osprey-proof-coverage/src/cli.rs', 'utf8')
  assert.match(crosscheck, /crate::crosscheck::check\(repo, &gates, &reports\)\?;/, 'repo always cross-checks the gate runs')
  // [PROOF-COVERAGE-ONE-RUN] The figures come from one complete run, which translates and breaks everything itself.
  assert.match(graph, /^_test_proof_coverage: _proof_coverage_reports\n\ttarget\/release\/proof-coverage-sum --ratchet [^\n]+\n\ttarget\/release\/proof-coverage kinds$/m)
  assert.match(graph, /^_proof_coverage_reports: _proof_coverage_tools\n\tOSPREY_PREBUILT=1 bash scripts\/proof\/score-run\.sh \$\(if \$\(SCORE_PARTS\),--join \$\(SCORE_PARTS\)\)$/m)
  const run = readFileSync('scripts/proof/score-run.sh', 'utf8')
  assert.match(run, /&& translator [^\n]*\n[^\n]*release-ir\.sh[^\n]*\n[^\n]*compiled-proofs\.sh /)
  assert.match(run, /measure repo --osprey [^\n]*--ir-lean "\$ir_lean" /)
  // [PROOF-COVERAGE-PARTS] The parts of the run are the compiled proofs and every share of the others, and the coverage job
  // joins what all of them signed.
  const parts = ci.slice(ci.indexOf('  test-proof-parts:'), ci.indexOf('  test-proof-coverage:'))
  const [compiled, ...shares] = parts.match(/part: \[(.+)\]/)[1].split(', ')
  assert.equal(compiled, 'compiled')
  assert.deepEqual(shares, shares.map((_, i) => `${i + 1}/${shares.length}`))
  assert.match(parts, /run: bash scripts\/proof\/score-run\.sh --part \$\{\{ matrix\.part \}\}\n/)
  assert.match(parts, /name: score-part-\$\{\{ strategy\.job-index \}\}\n\s+path: target\/proof\/pack\//)
  assert.match(coverage, /pattern: score-part-\*\n\s+path: target\/score-parts\n\s+merge-multiple: true/)
  assert.doesNotMatch(parts, /continue-on-error|if: always\(\)/)
  assert.match(ci, /^      - test-proof-parts$/m)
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
}
