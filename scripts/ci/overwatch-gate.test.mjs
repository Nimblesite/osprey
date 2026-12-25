// [OVERWATCH-CI-GATE] Contract tests keeping the Deslop-style Overwatch
// overfitting CI gate intact, SHA-pinned, unbypassable, and wired into the
// required root `ci` check.
import assert from 'node:assert/strict'
import { existsSync, readdirSync, readFileSync } from 'node:fs'
import { test } from 'node:test'
import { job, workflowText } from './ci-workflow-text.mjs'

const CI_FILE = '.github/workflows/ci.yml'
const LOCAL_ACTION = '.github/actions/overwatch/action.yml'
const STANDALONE_ACTION = 'src/osprey/packages/overwatch/action.yml'
const RUNNER = 'src/osprey/packages/overwatch/scripts/ci-gate.sh'
const CORPUS_GATE = 'src/osprey/packages/overwatch/scripts/corpus-gate.py'
const PINNED_USES = /^[\w.-]+\/[\w./-]+@[0-9a-f]{40} # \S.*$/

test('ci.yml runs the Overwatch overfitting gate and requires it in root ci', () => {
  const wf = workflowText(CI_FILE)
  const ow = job('overwatch', CI_FILE)
  const root = job('ci', CI_FILE)
  assert.match(ow, /^    needs: \[changes, build\]$/m)
  assert.match(ow, /^    if: \$\{\{ needs\.changes\.outputs\.code == 'true' \}\}$/m)
  assert.match(ow, /fetch-depth: 0/)
  assert.match(ow, /uses: \.\/\.github\/actions\/overwatch/)
  assert.match(ow, /fail-on: "suspect"/)
  assert.match(ow, /fail-over: "0"/)
  assert.match(ow, /diff-only: "auto"/)
  assert.match(ow, /run: make _overwatch/)
  assert.match(ow, /target\/overwatch\.sarif/)
  assert.doesNotMatch(ow, /continue-on-error/)
  assert.doesNotMatch(ow, /\|\|\s*true\b/)
  assert.match(root, /^      - overwatch$/m, 'root required `ci` job must depend on `overwatch`')
  assert.ok(wf.includes('[OVERWATCH-CI-GATE]'))
})

test('both in-repo and standalone Deslop-style Overwatch GitHub Actions are complete and SHA-pinned', () => {
  for (const file of [LOCAL_ACTION, STANDALONE_ACTION]) {
    assert.ok(existsSync(file), `${file} must exist`)
    const text = readFileSync(file, 'utf8')
    assert.match(text, /using: "composite"/)
    for (const key of ['fail-on:', 'fail-over:', 'mode:', 'diff-only:', 'provider:', 'model:', 'judge:', 'sarif-file:', 'json-file:']) {
      assert.ok(text.includes(key), `${file} missing input ${key}`)
    }
    for (const out of ['findings:', 'blocking:', 'passed:', 'sarif-file:']) {
      assert.ok(text.includes(out), `${file} missing output ${out}`)
    }
    const uses = [...text.matchAll(/^\s*(?:- )?uses:\s+(.+?)\s*$/gm)].map((m) => m[1])
    assert.ok(uses.length >= 1, `${file} should cache Salsa index with actions/cache`)
    for (const ref of uses) {
      if (!ref.startsWith('./')) {
        assert.match(ref, PINNED_USES, `${file} has unpinned action ref: ${ref}`)
      }
    }
    assert.match(text, /ci-gate\.sh/)
    assert.doesNotMatch(text, /continue-on-error/)
  }
  assert.ok(existsSync(RUNNER), `${RUNNER} must exist`)
  assert.ok(existsSync(CORPUS_GATE), `${CORPUS_GATE} must exist`)
  assert.match(readFileSync('scripts/make/tests.mk', 'utf8'), /^_overwatch:/m)
})

test('Makefile _overwatch and _lint wiring and empty-diff SARIF safety hold', () => {
  const configMk = readFileSync('scripts/make/config.mk', 'utf8')
  const testsMk = readFileSync('scripts/make/tests.mk', 'utf8')
  const runner = readFileSync(RUNNER, 'utf8')
  assert.match(configMk, /\b_overwatch\b/, '_overwatch must be declared .PHONY in scripts/make/config.mk')
  assert.match(testsMk, /scripts\/ci\/overwatch-gate\.test\.mjs/, '_lint must run scripts/ci/overwatch-gate.test.mjs')
  assert.match(runner, /sarif-2\.1\.0\.json/, 'ci-gate.sh must emit valid empty SARIF on empty PR diffs')
  assert.match(runner, /--only-files/, 'ci-gate.sh must support PR diff-only scoping via --only-files')
})

test('all Overwatch state is centralized in pure Osprey Signal<T> across UI, VSIX WASM, and core engine', () => {
  const uiDir = 'src/osprey/packages/overwatch/ui/src'
  for (const name of readdirSync(uiDir).filter((f) => f.endsWith('.ospml'))) {
    const text = readFileSync(`${uiDir}/${name}`, 'utf8')
    assert.doesNotMatch(text, /\btype\s+UiState\b/, `${name} must not revive monolithic UiState`)
    if (name !== 'signals.ospml') {
      assert.doesNotMatch(text, /perform\s+Signal</, `${name} must read signals only through Signals::*`)
    }
  }
  const extDir = 'src/osprey/packages/overwatch/ext/src'
  assert.match(readFileSync(`${extDir}/signals.ospml`, 'utf8'), /\bmodule\s+ExtSignals\b/)
  assert.match(readFileSync(`${extDir}/signals.ospml`, 'utf8'), /export\s+lspConfigJson/)
  assert.doesNotMatch(readFileSync(`${extDir}/controller.ospml`, 'utf8'), /perform\s+Signal</)

  const vsDir = 'src/toolchain/overwatch-vscode/src'
  const vsFiles = readdirSync(vsDir).filter((f) => f.endsWith('.ts')).sort()
  assert.deepEqual(vsFiles, ['dashboard.ts', 'extension.ts', 'hostBridge.ts', 'wasmHost.ts'], 'VS Code TS must be a paper-thin stateless WASM shell (no lspClient.ts/store.ts/etc.)')
  for (const name of vsFiles) {
    const text = readFileSync(`${vsDir}/${name}`, 'utf8')
    assert.doesNotMatch(text, /@preact\/signals-core/, `${name} must not use JS signal runtimes`)
    assert.doesNotMatch(text, /\blet\s+lastReport\b/, `${name} must not hold local report state`)
  }
  assert.match(readFileSync('src/osprey/packages/overwatch/src/lsp.ospml', 'utf8'), /SessionSignals::Store/)
  assert.match(readFileSync('src/osprey/packages/overwatch/src/mcp.ospml', 'utf8'), /SessionSignals::Store/)
})

test('[NO-NAME-SEARCH-OVERFIT] Overwatch and Proof Kernel never search source text for function call names or revive deleted toy-model files', () => {
  for (const deleted of [
    'src/osprey/packages/overwatch/src/ast_audit.ospml',
    'src/osprey/packages/overwatch/src/guard_filter.ospml',
    'src/osprey/packages/overwatch/src/kernel_check.ospml',
    'src/osprey/packages/overwatch/src/partition_proof.ospml',
    'src/osprey/packages/overwatch/src/verified_bounds.ospml',
    'src/osprey/packages/overwatch/proofs/OverwatchProofs.lean',
    'src/osprey/packages/overwatch/proofs/overwatch_invariants.smt2',
    'src/osprey/packages/overwatch/proofs/trusted.json',
    'src/osprey/examples/proof/kernel/src/cubical.ospml',
    'src/osprey/examples/proof/kernel/src/datalog.ospml',
    'src/osprey/examples/proof/kernel/src/hoare.ospml',
    'src/osprey/examples/proof/kernel/src/logic.ospml',
    'src/osprey/examples/proof/kernel/src/overfit.ospml',
    'src/osprey/examples/proof/kernel/src/sat.ospml',
    'src/osprey/examples/proof/kernel/src/sha256.ospml',
    'src/osprey/examples/proof/kernel/src/spec_audit.ospml',
    'src/osprey/examples/proof/kernel/src/strings.ospml',
    'src/osprey/examples/proof/kernel/src/tactics.ospml',
    'src/osprey/examples/proof/kernel/src/temporal.ospml',
    'src/osprey/examples/proof/kernel_proofs/CodeLinkedProofs.lean',
  ]) {
    assert.equal(existsSync(deleted), false, `${deleted} is deleted toy-model or banned function-name code and must stay deleted`)
  }
  const bannedPatterns = [
    /String\.firstUpper/,
    /String\.arityAtMostTwo/,
    /String\.containsIgnoreCase/,
    /"String\.contains"/,
    /"String\.startsWith"/,
    /"String\.endsWith"/,
    /is_ascii_uppercase/,
    /str_contains\(/,
    /strcmp\(/,
    /\.len\(\)\s*==\s*2/,
    /return \\"gold\\"/,
  ]
  for (const dir of ['src/osprey/packages/overwatch/src', 'src/osprey/examples/proof/kernel/src']) {
    for (const name of readdirSync(dir).filter((f) => f.endsWith('.ospml') || f.endsWith('.lean'))) {
      const text = readFileSync(`${dir}/${name}`, 'utf8')
      for (const pat of bannedPatterns) {
        assert.doesNotMatch(text, pat, `${dir}/${name} violates [NO-NAME-SEARCH-OVERFIT]: matched ${pat}`)
      }
    }
  }
  assert.match(readFileSync('AGENTS.md', 'utf8'), /NO-NAME-SEARCH-OVERFIT/, 'AGENTS.md must document the function-name search ban')
})
