import assert from 'node:assert/strict'
import { existsSync, readFileSync, readdirSync, rmSync, mkdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { execFileSync, spawnSync } from 'node:child_process'
import { test } from 'node:test'
import { classify } from './ci-scope.mjs'
import { runStagedBundleFixture, nativeArchives, exe, withTempDir } from './ci-bundle-fixture.mjs'
import { targetsMainPullRequests } from './workflow-pr-target.mjs'
import { registerLintContracts } from './ci-lint-contract-tests.mjs'
import { registerProofContracts } from './ci-proof-contract-tests.mjs'
import { job, makeRecipe } from './ci-workflow-text.mjs'

// The workflow nearly every contract here is written against: its text, and
// single jobs of it, named once so the workflow path never drifts between tests.
const CI = '.github/workflows/ci.yml'
const ciText = readFileSync(CI, 'utf8')
const ciJob = (name) => job(name, CI)
// The jobs more than one test asserts against, read once.
const buildJob = job('build', CI)
const extensionJob = job('test-extension', CI)
const coverageJob = job('coverage', CI)
const rustJob = job('test-rust', CI)
// The test suite's own definition, and the recipe every gate contract walks over.
const testsMk = readFileSync('scripts/make/tests.mk', 'utf8')
const testRecipe = makeRecipe('test')

const cases = [
  ['book chapter and runnable example', ['docs/book/manuscript/04.md', 'docs/book/examples/chapter-04/main.osp'], false, true, false, true],
  ['benchmark tooling and data', ['src/toolchain/benchmarks/run.sh', 'src/toolchain/benchmarks/results/results.json'], false, false, true, false],
  ['specification prose', ['docs/specs/language/0007-PatternMatching.md'], false, false, false, false],
  ['repository prose', ['README.md', 'CLAUDE.md'], false, false, false, false],
  ['compiler source', ['src/toolchain/crates/osprey-codegen/src/lib.rs'], true, false, false, false],
  ['runtime source', ['src/toolchain/compiler/runtime/random_runtime.c'], true, false, false, false],
  ['build orchestration', ['Makefile'], true, false, false, false],
  ['included build rules', ['scripts/make/runtime.mk'], true, false, false, false],
  ['changed CI classifier', ['scripts/ci/ci-scope.mjs'], true, false, false, false],
  ['changed CI workflow', ['.github/workflows/ci.yml'], true, false, false, false],
  ['unknown future component', ['new-compiler/main.py'], true, false, false, true],
  ['embedded compiler documentation', ['src/toolchain/crates/osprey-cli/assets/help.md'], true, false, false, false],
  ['ported package documentation the package suite checks', ['src/osprey/packages/testing/README.md'], true, false, false, false],
  ['Python-flavor package regression', ['src/osprey/packages/faiss/tests/main.py'], true, false, false, true],
  ['TypeScript-flavor package and corpus twin', ['src/osprey/packages/express/src/express.ts', 'src/osprey/tests/flavors/smoke/smoke.test.ts'], true, false, false, true],
  ['TypeScript tooling is not an Osprey program', ['src/toolchain/vscode-extension/client/src/extension.ts'], true, false, false, false],
  ['a package declaration file is not an Osprey program', ['src/osprey/packages/express/types/express.d.ts'], true, false, false, false],
  ['a TypeScript benchmark case is a Node.js program', ['src/toolchain/benchmarks/cases/fib/fib.ts'], false, false, true, false],
  ['symbolic execution app and engine gates', ['scripts/hunt/src/sweep.ospml', 'src/toolchain/crates/osprey-cli/tests/hunt_engine.rs'], true, false, false, true],
  ['GPU regression in both flavors', ['src/osprey/tests/core/gpu/scalar_contracts.test.osp', 'src/osprey/tests/core/gpu/scalar_contracts.test.ospml'], true, false, false, true],
  ['proof kernel sources are compiler code', ['src/osprey/examples/proof/kernel/main.ospml', 'src/osprey/examples/proof/kernel/expectedoutput'], true, false, false, true],
  ['proof speed benchmark harness and cases', ['src/toolchain/benchmarks/proof/run.sh', 'src/toolchain/benchmarks/proof/m0_identity/id_imp.lean'], false, false, true, false],
  ['benchmark case program only', ['src/toolchain/benchmarks/cases/primes/primes.osp'], false, false, true, true],
  ['book example program only', ['docs/book/examples/chapter-04/main.osp'], false, true, false, true],
  ['book prose only', ['docs/book/manuscript/04.md'], false, true, false, false],
  ['benchmark harness script only', ['src/toolchain/benchmarks/run.sh'], false, false, true, false],
]
for (const [label, files, code, book, benchmarks, programs] of cases) {
  test(label, () => assert.deepEqual(classify(files), { code, website: false, book, benchmarks, programs, site: true }))
}

// Plans and agent instructions are the only files the website never reads; anything else, a new
// docs folder included, runs its E2E suite (fails closed).
test('only plans and agent instructions skip the website suite', () => {
  for (const files of [['docs/plans/delivery/ci-reliability.md'], ['.agents/rules/ci.md', '.agents/skills/release/SKILL.md'],
    ['AGENTS.md', 'CLAUDE.md', '.claude/CLAUDE.md'], ['docs/plans/README.md', 'AGENTS.md']]) {
    assert.equal(classify(files).site, false, files.join(' '))
    assert.equal(classify(files).code, false, files.join(' '))
  }
  for (const files of [['docs/plans/x.md', 'docs/specs/language/0007-PatternMatching.md'], ['docs/tutorials/intro.md'],
    ['README.md'], ['docs/new-section/page.md'], ['.agents/rules/ci.md', 'scripts/ci/ci-scope.mjs'], ['docs/plans.md']]) {
    assert.equal(classify(files).site, true, files.join(' '))
  }
})

test('website content skips compiler checks but the embedded grammar never does', () => {
  assert.deepEqual(classify(['src/toolchain/website/src/benchmarks.md']), { code: false, website: true, book: false, benchmarks: false, programs: false, site: true })
  assert.equal(classify(['src/toolchain/website/src/js/osprey-grammar.mjs']).code, true)
})

test('mixed content and compiler changes retain every applicable check', () => {
  assert.deepEqual(classify(['docs/book/book.json', 'src/toolchain/benchmarks/run.sh', 'src/toolchain/compiler/runtime/memory.c']),
    { code: true, website: false, book: true, benchmarks: true, programs: false, site: true })
})

test('all workflows use the shared classifier and content checks remain required', () => {
  const windows = readFileSync('.github/workflows/ci-windows.yml', 'utf8')
  assert.equal(ciText.split('uses: ./.github/actions/detect-ci-scope').length - 1, 2)
  // Windows reads ci.yml's classification as an input instead of classifying again; a manual run tests everything.
  assert.doesNotMatch(windows, /detect-ci-scope|^  changes:/m)
  assert.match(windows, /workflow_call:\n    inputs:\n      code:\n        type: string\n        default: 'true'\n/)
  assert.match(ciJob('windows'), /needs: changes\n[\s\S]*with:\n      code: \$\{\{ needs\.changes\.outputs\.code \}\}/)
  for (const name of ['windows-runtime', 'windows-build', 'windows-core', 'windows-core-arc', 'windows-disciplines', 'windows-ferroui']) {
    assert.match(job(name, '.github/workflows/ci-windows.yml'), /^    if: \$\{\{ inputs\.code != 'false' \}\}$/m, name)
  }
  assert.match(ciText, /python3 src\/toolchain\/benchmarks\/test_merge_results.py --tooling-only/)
  assert.match(ciText, /make -C docs\/book check-examples/)
  assert.match(ciText, /make -C docs\/book check\n/)
})

// [CI-PROGRAMS-COMPILE] A PR changing only Osprey programs (book examples,
// benchmark cases) is not a code change, yet the compile-everything gate must
// still compile it: both gating jobs read the programs output.
test('build and check-programs gate on the programs output too', () => {
  for (const name of ['build', 'check-programs']) {
    const conditional = ciJob(name).match(/^    if: (.+)$/m)[1]
    assert.match(conditional, /needs\.changes\.outputs\.programs/, name)
    assert.match(conditional, /needs\.changes\.outputs\.code == 'true'/, name)
  }
  assert.match(ciText, /^      programs: \$\{\{ steps\.filter\.outputs\.programs \}\}$/m)
})

// [CI-CACHE-MAIN] A merge that changes no code reseeds nothing: every cache key hashes code paths only.
test('main reseeds its caches only after a merge that changed code', () => {
  const cacheMainFile = '.github/workflows/cache-main.yml'
  const cacheMain = readFileSync(cacheMainFile, 'utf8')
  const seeding = [...cacheMain.slice(cacheMain.indexOf('\njobs:\n')).matchAll(/^  ([a-z-]+):\n/gm)].map(([, name]) => name).filter((name) => name !== 'changes')
  assert.deepEqual(seeding, ['linux', 'macos', 'windows', 'proof-tools'])
  assert.match(job('changes', cacheMainFile), /uses: \.\/\.github\/actions\/detect-ci-scope\n\s+id: filter/)
  // The Lean proof tools live under src/toolchain/benchmarks/proof/tools: seeded under the key every proof leg restores.
  const proofTools = job('proof-tools', cacheMainFile)
  assert.match(proofTools, /^    needs: changes\n    if: \$\{\{ needs\.changes\.outputs\.benchmarks == 'true' \}\}$/m)
  const key = (text) => text.match(/key: (proof-tools-\$\{\{ runner\.os \}\}-\$\{\{ hashFiles\([^\n]+\) \}\})\n/)?.[1]
  assert.ok(key(ciJob('test-proof')), 'test-proof restores the proof tools by key')
  assert.equal(key(proofTools), key(ciJob('test-proof')))
  assert.match(proofTools, /lake build lean4export lean4checker IdImp/)
  for (const name of seeding.filter((name) => name !== 'proof-tools')) {
    assert.match(job(name, cacheMainFile), /^    needs: changes\n    if: \$\{\{ needs\.changes\.outputs\.code == 'true' \}\}$/m, name)
  }
  // A push is diffed against the commit main held before it; a new branch or dispatch classifies everything.
  const action = readFileSync('.github/actions/detect-ci-scope/action.yml', 'utf8')
  assert.match(action, /PUSH_BEFORE: \$\{\{ github\.event\.before \}\}/)
  assert.match(action, /elif \[\[ "\$GITHUB_EVENT_NAME" == push && ! "\$\{PUSH_BEFORE:-0\}" =~ \^0\+\$ \]\]; then\n +git fetch --no-tags --depth=1 origin "\$PUSH_BEFORE"\n +git diff --no-renames --name-only -z "\$PUSH_BEFORE" HEAD -- \| node scripts\/ci\/ci-scope\.mjs\n/)
})

// The Lean proof sources live under src/toolchain/benchmarks/proof, a `benchmarks`
// change: every job that needs `build` must find `build` running on the same change, or it skips.
test('a job gated on benchmarks never waits on a build that skips them', () => {
  const buildIf = ciJob('build').match(/^    if: (.+)$/m)[1]
  for (const [name, output] of [['test-proof', 'benchmarks'], ['test-proof-breaks', 'code']]) {
    const body = ciJob(name)
    const gate = new RegExp(`needs\\.changes\\.outputs\\.${output} == 'true'`)
    assert.match(body, gate, name)
    assert.match(body, /needs: \[changes, build[,\]]/, name)
    assert.match(buildIf, gate, `build skips the ${output} ${name} runs on`)
  }
})

test('extension tests receive and reuse the build job\'s complete bundle', () => {
  assert.match(ciJob('build-extension'), /^ +target\/wasm32-wasip2\/debug\/osprey_zed\.wasm\s*$/m)
  const prerequisites = testsMk.match(/^_test_vscode_extension:(.*)$/m)?.[1] ?? ''
  assert.match(prerequisites, /\b_vsix_verify\b/)
  assert.doesNotMatch(prerequisites, /\b_vsix_bundle\b/)
  assert.ok(testRecipe.indexOf('$(MAKE) _vsix_bundle') >= 0)
  assert.ok(testRecipe.indexOf('$(MAKE) _vsix_bundle') < testRecipe.indexOf('$(MAKE) _test_vscode_extension'))
  // [REPO-SPLIT] The shipped bundle carries no package manager. CIRCUIT BREAKER (#561): nor, until
  // Osprey Native migrates to the new error model, its proof workbench [EDITOR-VSIX-WORKBENCH].
  const shipped = readFileSync('scripts/make/extension.mk', 'utf8').match(/^_vsix_bundle:[^\n]*\n(?:\t[^\n]*\n)+/m)?.[0] ?? ''
  assert.match(shipped, /^_vsix_bundle: \$\(BIN\)$/m)
  assert.doesNotMatch(shipped, /osprey-pkg|osprey-registry|package-workspace|packages\/manager|workbench/)
  assert.doesNotMatch(buildJob, /workbench/)
  assert.doesNotMatch(ciJob('build-extension'), /workbench|osprey-pkg|_vsix_bundle_packages|VSIX_PACKAGES/)
  for (const required of [/name: Restore bundled extension assets/,
    /chmod \+x target\/release\/osprey src\/toolchain\/vscode-extension\/bin\/linux-x64\/osprey$/m]) assert.match(extensionJob, required)
})

test('extension source fixtures have the WASI linker, sysroot and runtime archive before coverage', () => {
  const beforeCoverage = extensionJob.split('- name: Extension suite with V8 coverage')[0]
  assert.match(beforeCoverage, /install-tools\.sh wasm\n/)
  const tools = readFileSync('scripts/ci/install-tools.sh', 'utf8')
  assert.match(tools, /^    wasm\) echo lld /m)
  assert.match(tools, /wasi-sysroot-\$WASI_SDK_VERSION/)
  assert.match(tools, /test -d .*lib\/wasm32-wasip1/)
  // Whoever downloads the sysroot checks the one hash.
  const hash = tools.match(/^WASI_SYSROOT_SHA256=([0-9a-f]{64})$/m)?.[1]
  for (const name of ['release.yml', 'deploy-pages.yml']) {
    const workflow = readFileSync(`.github/workflows/${name}`, 'utf8')
    const downloads = workflow.match(/^.*\n.*wasi-sdk\/releases\/download.*\n.*$/gm) ?? []
    assert.ok(downloads.length > 0 && hash && workflow.includes(hash), name)
    for (const download of downloads) assert.match(download, /fetch\.sh .*\n.*\n +("\$WASI_SYSROOT_SHA256"|[0-9a-f]{64})$/, name)
  }
  assert.match(tools, /export_env OSPREY_WASI_SYSROOT/)
  assert.match(beforeCoverage, /run: make _runtime_wasm/)
  assert.match(buildJob, /compiler\/bin\/\*\.a/)
})

// v0.52.1's website failed: its job built the Wasm runtime as 0.0.0-dev beside the
// released compiler, which refuses a runtime of another version. make takes the
// version of every runtime it builds from OSPREY_VERSION.
test('the website job builds its runtimes at the version of the released compiler', () => {
  const deploy = job('build-and-deploy', '.github/workflows/deploy-pages.yml')
  const [download, builds] = deploy.split('- name: Cache apt packages and WASI sysroot')
  assert.match(download, /^ +ver="\$\{RELEASE_TAG#v\}"$/m)
  assert.match(download, /^ +echo "OSPREY_VERSION=\$\{ver\}" >> "\$GITHUB_ENV"$/m)
  assert.match(builds, /make -C src\/toolchain\/website wasm-site/)
  assert.doesNotMatch(builds, /OSPREY_VERSION/)
})

// The logo and every GIF the VSIX bundles from media/ are LFS-stored: a fetch that
// omits either stages a pointer the Marketplace (and verify-readme.mjs) reject, so
// each job fetches exactly the paths its bundle stages, and no workbench asset.
test('LFS fetches cover exactly the assets the bundle stages', () => {
  const required = ['src/toolchain/website/src/assets/images/logo.png', 'src/toolchain/vscode-extension/media/**']
  for (const [name, file] of [['build-extension', CI], ['test-extension', CI], ['vsix', '.github/workflows/release.yml']]) {
    const include = job(name, file).match(/git lfs pull --include="([^"]+)"/)?.[1] ?? ''
    assert.deepEqual(include.split(','), required, name)
  }
  const cloud = readFileSync('.devcontainer/setup.sh', 'utf8').match(/^git lfs pull --include="([^"]+)"$/m)?.[1] ?? ''
  assert.deepEqual(cloud.split(','), required, 'cloud setup')
})

test('FerroUI macOS and Linux suites wait only on their own OS compiler build and never run raw apt-get update', () => {
  const linux = ciJob('test-ferroui-linux')
  const macos = ciJob('test-ferroui-macos')
  assert.match(linux, /^    needs: \[changes, build\]$/m)
  assert.match(macos, /^    needs: \[changes, build-macos\]$/m)
  assert.match(coverageJob, /needs:.*\btest-ferroui-linux\b.*\btest-ferroui-macos\b/)
  for (const name of readdirSync('.github/workflows').filter((f) => /\.ya?ml$/.test(f))) {
    assert.doesNotMatch(readFileSync(`.github/workflows/${name}`, 'utf8'), /\bapt-get update\b/,
      `${name}: use scripts/ci/apt-update.sh instead of raw apt-get update`)
  }
})

test('the required macOS gate runs every Apple part', () => {
  const apple = ciJob('test-apple')
  for (const command of ['make -C src/toolchain/targets/ios/tests corpus-arc\n', 'make -C src/toolchain/targets/ios/tests corpus-ownership\n', 'make -C src/toolchain/targets/ios/tests apps\n', 'make -C src/toolchain/targets/macos/tests examples']) {
    assert.ok(apple.includes(command), command)
  }
  // The proof workbench and its SwiftUI host run in Osprey Native's CI [REPO-SPLIT-NATIVE-APPS].
  assert.doesNotMatch(apple, /workbench|Workbench/)
  // build-macos compiles the compiler once; every Apple part runs that binary and no recipe compiles its own.
  assert.ok(ciJob('build-macos').includes('cargo build --manifest-path src/toolchain/Cargo.toml --release -p osprey-cli'), 'build-macos builds osprey-cli')
  assert.match(ciJob('build-macos'), /^ {10}name: osprey-macos$/m)
  assert.match(apple, /^ {10}name: osprey-macos$/m)
  assert.ok(apple.includes('echo OSPREY_PREBUILT=1 >> "$GITHUB_ENV"'), 'Apple parts mark the compiler prebuilt')
  assert.doesNotMatch(apple, /cargo build/)
  assert.match(ciJob('ci'), /^ {6}- build-macos$/m)
  assert.match(apple, /^ {8}run: \$\{\{ matrix\.run \}\}$/m)
  assert.match(apple, /^ {10}OSPREY_BIN: \$\{\{ github\.workspace \}\}\/target\/release\/osprey$/m)
  assert.doesNotMatch(apple, /continue-on-error/)
  // Every part runs on macos-26: its iOS SDK, and the Swift tools 6.2 Osprey Native's SwiftUI host package needs.
  assert.match(apple, /^    runs-on: macos-26$/m)
  assert.doesNotMatch(apple, /runner:/)
  assert.match(apple, /^ {10}- part: iOS\n {12}minutes: 22\n {12}run: make -C src\/toolchain\/targets\/ios\/tests corpus-arc$/m)
  assert.match(apple, /^ {10}- part: iOS ownership\n {12}minutes: 22\n {12}run: make -C src\/toolchain\/targets\/ios\/tests corpus-ownership$/m)
  assert.match(apple, /^ {10}- part: iOS apps\n {12}minutes: 22\n {12}run: make -C src\/toolchain\/targets\/ios\/tests apps$/m)
  assert.match(apple, /^ {10}lfs: true$/m)
  assert.match(ciJob('ci'), /^ {6}- test-apple$/m)
})

// [CAST-MOBILE-GPUI] iOS and Android casting are unfinished: no CI job may build, run or test them.
// Plan 0053's last step lifts this once their journeys are green.
test('unfinished mobile casting stays out of every CI path', () => {
  const unfinished = /casting\/(ios|android|mobile)|casting-(ios|android|mobile)|mobile_test|mobile_receiver|mobile-bridge-tests/
  for (const name of readdirSync('.github/workflows')) {
    assert.doesNotMatch(readFileSync(join('.github/workflows', name), 'utf8'), unfinished, name)
  }
  assert.doesNotMatch(readFileSync('scripts/mobile/test-mobile-tools.py', 'utf8'), /src\/osprey\/examples\/casting|src\/toolchain\/targets\/ios\/tests/)
})

test('the coverage gate only compares collected reports and never builds or tests', () => {
  const runs = [...coverageJob.matchAll(/^ {8}run: (.+)$/gm)].map((m) => m[1]).filter((r) => r !== '|')
  assert.deepEqual(runs.filter((r) => r.startsWith('make ')),
    ['make _coverage_check_rust', 'make _coverage_check_vscode_extension', 'make _coverage_check_packages', 'make _coverage_check_c_runtime',
      'make _coverage_check_ferroui'])
  assert.doesNotMatch(coverageJob, /cargo |swift |xcodebuild|rust-toolchain|typediagram|ios-test|run\.sh/)
  assert.match(coverageJob, /^    runs-on: ubuntu-latest$/m)
})

test('failed coverage producers block CI while independent coverage remains visible', () => {
  assert.match(coverageJob, /name: Require successful coverage producers\b/)
  assert.match(coverageJob, /if \[ -n "\$failed" \]; then echo "\$failed"; exit 1; fi/)
  assert.match(rustJob, /name: Recover Rust coverage after a test failure\n\s+id: recover-rust-coverage\n\s+if: \$\{\{ failure\(\) && steps\.rust-tests\.outcome == 'failure' \}\}/)
  assert.match(rustJob, /name: Upload Rust coverage\n\s+if: .*steps\.recover-rust-coverage\.outcome == 'success'/)
  assert.match(coverageJob, /id: download-rust\n\s+if: \$\{\{ !cancelled\(\) \}\}/)
  assert.match(coverageJob, /id: merge-rust\n\s+if: .*steps\.download-rust\.outcome == 'success'/)
  assert.match(coverageJob, /name: Rust per-crate thresholds\n\s+if: .*steps\.merge-rust\.outcome == 'success'/)
  for (const [gate, report, producers] of [
    ['VS Code extension thresholds', 'extension-report', ['test-extension']],
    ['Package thresholds', 'package-report', ['test-packages']],
    ['C runtime thresholds', 'c-runtime-report', ['test-c-runtime']],
    ['"@osprey/ferroui threshold"', 'ferroui-report', ['test-ferroui-linux', 'test-ferroui-macos']],
  ]) {
    const needs = producers.map((producer) => `needs.${producer}.result == 'success'`).join(' && ')
    assert.ok(coverageJob.includes(`id: ${report}\n        if: \${{ !cancelled() && ${needs} }}`), report)
    assert.ok(coverageJob.includes(`- name: ${gate}\n        if: \${{ !cancelled() && steps.${report}.outcome == 'success' }}`), gate)
  }
})

// [REPO-SPLIT-CANARY] Each split repository's app gets two smoke journeys on each platform; its full suite runs in its CI.
test('the app smoke canaries run two named journeys per app, each required to run one passing test', () => {
  const recipe = readFileSync('src/toolchain/targets/tests/Makefile', 'utf8')
  for (const [app, suite] of [['casting', 'src/osprey/examples/casting/test'], ['perception', 'src/studio/test'], ['packages', 'src/manager/cli/tests']]) {
    const body = recipe.slice(recipe.indexOf(`\n${app}: _runtime\n`))
    const call = body.slice(0, body.indexOf('\n\n'))
    assert.match(call, /bash scripts\/ci\/app-smoke\.sh \$\(BIN\) /, app)
    assert.ok(call.includes(suite), app)
    assert.equal([...call.matchAll(/"[^"]+"/g)].filter(([name]) => !name.startsWith('"$(')).length, 2, `${app} runs two journeys`)
  }
  const smoke = readFileSync('scripts/ci/app-smoke.sh', 'utf8')
  assert.match(smoke, /grep -q '\^# tests=1 passed=1 failed=0'/)
})

test('the UI suites, the proof workbench and GPUI live in Osprey Native [REPO-SPLIT-NATIVE-APPS]', () => {
  for (const path of ['src/osprey/workbench', 'src/osprey/packages/uitest', 'src/osprey/packages/signal_flow',
    'src/osprey/packages/vscode', 'src/osprey/packages/graphics', 'src/osprey/examples/cms/editor']) {
    assert.equal(spawnSync('git', ['ls-files', path], { encoding: 'utf8' }).stdout, '', `${path} lives in Osprey Native`)
  }
  assert.doesNotMatch(ciText, /test-ui-suites/)
  assert.ok(!existsSync('.github/workflows/gpui.yml'), 'the GPUI workflow runs in Osprey Native')
  assert.ok(!existsSync('.github/workflows/winui.yml'), 'the WinUI workflow runs in Osprey Native')
  assert.equal(spawnSync('git', ['ls-files', 'src/osprey/examples/gpui'], { encoding: 'utf8' }).stdout, '', 'Flock and Painting live in Osprey Native')
  for (const name of readdirSync('.github/workflows')) {
    assert.doesNotMatch(readFileSync(`.github/workflows/${name}`, 'utf8'), /_gpui-|hosts\/gpui|examples\/gpui|gpui-host|gpui\.yml|workflows\/winui\.yml/, name)
  }
  // Osprey Native's app journeys and hosts run in its CI [REPO-SPLIT].
  const workflows = readdirSync('.github/workflows').map((name) => readFileSync(`.github/workflows/${name}`, 'utf8')).join('\n')
  for (const gone of [/test-android|targets\/android\/tests/, /tests inbox/, /tests bank\b/, /(?<!@)osprey\/workbench|workbench-proof-assets|_workbench-/, /packages\/(uitest|signal_flow)\/tests/, /agent-headless/, /test-agent/, /synth\.dll|agent\.dll|probe\.dll|casting\.dll|signal-flow\.dll/, /examples\/talon\/app/, /examples\/casting\/test/, /examples\/storage\/test/]) {
    assert.doesNotMatch(workflows, gone, String(gone))
  }
})

// [REPO-SPLIT-CANARY-FLUTTER-AI] [EXAMPLES-CANARY] [REPO-SPLIT-CANARY-NATIVE] osprey-ai, flosprey, osprey-examples and
// osprey-native build with this compiler: each one's own suites run on code changes, on its own runner.
test('the Flutter, AI, examples and Native canaries run their repositories own checks against the build artifact', () => {
  const job = ciText.slice(ciText.indexOf('\n  test-split-canaries:\n'))
  const body = job.slice(0, job.indexOf('\n\n'))
  assert.match(body, /needs: \[changes, build\]/)
  assert.match(body, /if: \$\{\{ needs\.changes\.outputs\.code == 'true' \}\}/)
  assert.match(body, /name: osprey-build/)
  assert.match(body, /run: make split-canaries CANARY=\$\{\{ matrix\.canary \}\}$/)
  assert.match(body, /canary: \[osprey-ai, flosprey, osprey-examples, osprey-packages, osprey-native\]/)
  assert.match(ciText, /\n      - test-split-canaries\n/, 'the root CI job needs it')
  assert.deepEqual(makeRecipe('split-canaries'), ['bash scripts/ci/split-canaries.sh target/release/osprey $(CANARY)'])
  const script = readFileSync('scripts/ci/split-canaries.sh', 'utf8')
  assert.match(script, /osprey-ai\) setup=setup floor=40 run=\(python3 scripts\/test\.py --compiler "\$compiler"\)/)
  assert.match(script, /flosprey\) setup=_setup floor=24 run=\(python3 scripts\/test\.py --compiler "\$compiler" --group suites\)/)
  assert.match(script, /osprey-examples\) setup=setup floor=140 run=/)
  assert.match(script, /osprey-packages\) setup=_toolchain floor=367 run=\(bash "\$root\/scripts\/ci\/packages-canary\.sh" "\$compiler"\)/)
  assert.match(script, /osprey-native\) setup= floor=36 run=\(bash scripts\/ci\/native-suites\.sh "\$compiler"\)/)
  assert.match(script, /downstream\.sh" --checkout-only/)
  assert.match(script, /make "\$setup" COMPILER="\$compiler"/)
  assert.match(script, /"\$\{run\[@\]\}"\) \| tee "\$log"\n {4}counted "\$name" "\$floor" "\$log"/)
  assert.match(script, /set -- osprey-ai flosprey osprey-examples osprey-packages$/m, 'every canary that needs no laying runs by default')
  assert.match(script, /OSPREY_AST="\$root\/src\/toolchain\/schemas\/ast\.td" scripts\/test\.sh "\$compiler"/)
})

// [REPO-SPLIT-CANARY-FLOOR] A canary whose selection matches nothing prints "0 checks, 0 failed" and exits 0: it must
// fail, as must one that ran fewer checks than its floor, one that failed and one with no summary line.
test('a split canary fails unless it ran at least its floor of checks', () => {
  const script = readFileSync('scripts/ci/split-canaries.sh', 'utf8')
  const counted = script.slice(script.indexOf('counted() {'), script.indexOf('\n}\n') + 3)
  withTempDir('canary-floor', (dir) => {
    const run = (text) => {
      writeFileSync(join(dir, 'log'), text)
      return spawnSync('bash', ['-c', `set -euo pipefail\n${counted}\ncounted flosprey 22 "$1"`, 'bash', join(dir, 'log')], { encoding: 'utf8' })
    }
    const passed = run('PASS a\n22 checks, 0 failed, 0 known failures\n')
    assert.equal(passed.status, 0, passed.stderr)
    assert.equal(passed.stdout, 'CANARY flosprey: 22 checks, 0 failed (floor 22)\n')
    assert.equal(run('134 checks, 0 failed\n').status, 0)
    for (const [text, why] of [
      ['0 checks, 0 failed, 0 known failures\n', /ran 0 checks, fewer than its floor of 22/],
      ['21 checks, 0 failed\n', /ran 21 checks, fewer than its floor of 22/],
      ['22 checks, 1 failed\n', /ended with '22 checks, 1 failed'/],
      ['', /ended with ''/],
      ['22 checks, 0 failed\nTraceback\n', /ended with 'Traceback'/],
    ]) {
      const refused = run(text)
      assert.equal(refused.status, 1, text)
      assert.match(refused.stderr, why)
    }
  })
})

// [REPO-SPLIT-CANARY-NATIVE] A Native suite that fails, runs no test or skips one fails the canary by name.
test('the Native canary passes only suites that ran tests and passed them all', () => {
  const script = readFileSync('scripts/ci/native-suites.sh', 'utf8')
  const suite = script.slice(script.indexOf('suite() {'), script.indexOf('\n}\n') + 3)
  withTempDir('native-suite', (dir) => {
    const run = (report, code = 0) => {
      writeFileSync(join(dir, 'osprey'), `#!/bin/sh\nprintf '%s\\n' '${report}'\nexit ${code}\n`, { mode: 0o755 })
      return spawnSync('bash', ['-c', `set -euo pipefail\n${suite}\nsuite "$1" "$2" packages/markup/tests arc`, 'bash', join(dir, 'osprey'), dir], { encoding: 'utf8' }).stdout
    }
    // Each program of an ARC run names its live objects at exit; one left alive, or no report, fails.
    const clean = '[osp-arc] exit: 0 live objects, 0 KiB'
    const green = '# tests=13 passed=13 failed=0 skipped=0'
    assert.equal(run(`${green}\n${clean}`), 'PASS native packages/markup/tests [arc]\n')
    assert.equal(run(`1888 passed, 0 failed\n${clean}\n${clean}`), 'PASS native packages/markup/tests [arc]\n')
    for (const leaked of ['', `\n${clean}\n[osp-arc] exit: 3 live objects, 1 KiB`, '\n[osp-arc] exit: 10 live objects, 1 KiB']) {
      assert.match(run(`${green}${leaked}`), /^FAIL native packages\/markup\/tests \[arc\] \(exit leak\)/, leaked)
    }
    for (const [report, code] of [['# tests=13 passed=13 failed=0 skipped=0', 1], ['# tests=0 passed=0 failed=0 skipped=0'],
      ['# tests=13 passed=12 failed=0 skipped=1'], ['0 passed, 0 failed'], ['']]) {
      assert.match(run(`${report}\n${clean}`, code), /^FAIL native packages\/markup\/tests \[arc\] \(exit [01]\)/, report)
    }
  })
})

// [REPO-SPLIT-CANARY-BREAKER] A tripped canary is skipped loudly, only with the issue tracking its repository's fix,
// and every canary runs through the breaker; an untripped one runs as before.
test('the canary circuit breaker skips only named canaries, each with its tracking issue', () => {
  const names = ['casting', 'packages', 'perception', 'osprey-ai', 'flosprey', 'osprey-examples']
  const tripped = readFileSync('scripts/ci/canary-breaker.txt', 'utf8').split('\n')
    .filter((line) => line.trim() && !line.startsWith('#'))
  for (const line of tripped) {
    const [name] = line.split(/\s+/)
    assert.ok(names.includes(name), `${name} is a canary`)
    assert.match(line, /# osprey#\d+: \S/, `${name} names the issue tracking its fix`)
    const run = spawnSync('bash', ['scripts/ci/canary-breaker.sh', name], { encoding: 'utf8' })
    assert.equal(run.status, 0)
    assert.match(run.stdout, new RegExp(`^BREAKER ${name}: tripped, skipped \\(osprey#\\d+: `))
  }
  for (const name of names.filter((n) => !tripped.some((line) => line.split(/\s+/)[0] === n))) {
    const run = spawnSync('bash', ['scripts/ci/canary-breaker.sh', name], { encoding: 'utf8' })
    assert.equal(run.status, 1, `${name} runs`)
    assert.equal(run.stdout, '')
  }
  assert.equal(spawnSync('bash', ['scripts/ci/canary-breaker.sh'], { encoding: 'utf8' }).status, 1, 'a name is required')
  const targets = readFileSync('src/toolchain/targets/tests/Makefile', 'utf8')
  for (const app of ['casting', 'packages', 'perception']) {
    const recipe = targets.slice(targets.indexOf(`\n${app}: _runtime\n`)).split('\n\n')[0]
    assert.match(recipe, /\t\$\(quiet_breaker\) \$\(COMPILER_BUILD\)\n\t\$\(breaker\) /, `${app} runs through the breaker`)
  }
  assert.match(readFileSync('scripts/ci/split-canaries.sh', 'utf8'),
    /if bash "\$root\/scripts\/ci\/canary-breaker\.sh" "\$name"; then continue; fi\n +if \[ "\$name" = osprey-native \]; then\n +bash "\$root\/scripts\/ci\/downstream\.sh"/)
})

// [EXAMPLES-CANARY] The showcase examples and the AST map live in osprey-examples; the tests that read them
// read its clone in target/downstream, never a copy here.
test('the showcase examples live in osprey-examples, and their readers use its clone', () => {
  for (const path of ['src/osprey/examples/cms', 'src/osprey/examples/graphics',
    'src/osprey/examples/ios', 'src/osprey/examples/talon', 'src/osprey/examples/tui',
    'src/osprey/examples/statefulhttp', 'src/osprey/examples/tensor_backends', 'src/osprey/examples/projects',
    'src/osprey/examples/profiling', 'scripts/ast-compare', 'docs/designs/ast-comparison']) {
    assert.equal(spawnSync('git', ['ls-files', path], { encoding: 'utf8' }).stdout, '', `${path} lives in osprey-examples`)
  }
  assert.deepEqual(makeRecipe('_checkout_examples'), ['bash scripts/ci/downstream.sh --checkout-only osprey-examples'])
})

// [EXAMPLES-CANARY-IN-REPO] Two canaries live here, not in a clone: the handlers examples the effects suite runs
// and the Clean Architecture todo app, whose build and whole suite test-canary runs under GC and ARC.
test('the handlers and todo app canaries live in this repository and run in CI', () => {
  for (const path of ['src/osprey/examples/handlers/handlers.osp', 'src/osprey/examples/cleanarch_todo/test/osprey.toml']) {
    assert.equal(spawnSync('git', ['ls-files', path], { encoding: 'utf8' }).stdout.trim(), path, `${path} is tracked here`)
  }
  assert.deepEqual(makeRecipe('_example_canaries'), ['bash scripts/ci/example-canaries.sh $(BIN)'])
  assert.match(ciJob('test-canary'), /run: make _example_canaries$/m)
  const script = readFileSync('scripts/ci/example-canaries.sh', 'utf8')
  assert.match(script, /for memory in gc arc; do/)
  assert.match(script, /--warnings-as-errors/)
  assert.match(script, /^min_tests=\d{3,}$/m)
  assert.match(readFileSync('src/toolchain/crates/osprey-cli/tests/common/examples.rs', 'utf8'), /"\.\.\/\.\.\/\.\.\/osprey\/examples"/)
})

// [REPO-SPLIT-CANARY] #561: Osprey Native, Perception and the package manager are laid from their main
// branches and their app smoke canaries run on Linux, macOS and Windows on every code change.
test('the app smoke canaries run on Linux, macOS and Windows under the root CI check', () => {
  assert.equal(makeRecipe('ci').filter((line) => line === '$(MAKE) test').length, 1)
  assert.deepEqual(makeRecipe('_canaries'), ['$(MAKE) -j3 -k -C src/toolchain/targets/tests casting perception packages OSPREY_PREBUILT=1'])
  assert.ok(makeRecipe('canaries').includes('$(MAKE) _canaries'))
  assert.deepEqual(makeRecipe('downstream'), ['bash scripts/ci/downstream.sh'])
  const windowsText = readFileSync('.github/workflows/ci-windows.yml', 'utf8')
  const windowsCanaries = windowsText.slice(windowsText.indexOf('\n  windows-canaries:\n'))
  const jobs = [['linux', ciJob('test-canary'), /run: make _canaries$/m],
    ['macos', ciJob('test-apple'), /- part: Canaries\n +minutes: \d+\n +run: make _canaries\n/],
    ['windows', windowsCanaries, /run: make -j2 -k -C src\/toolchain\/targets\/tests \$\{\{ matrix\.targets \}\} OSPREY_PREBUILT=1 RUNTIME_PREBUILT=1$/m]]
  for (const [platform, job, run] of jobs) {
    assert.match(job, run, platform)
    for (const name of ['osprey-native', 'osprey-packages', 'perception']) {
      assert.match(job, new RegExp(`uses: \\./\\.github/actions/downstream\\n +(?:if: [^\\n]+\\n +)?with:\\n +name: ${name}\\n`), `${platform} lays ${name}`)
    }
  }
  for (const row of [/targets: casting packages/, /targets: perception\n +perception: 'true'\n +smoke_index: '1'/, /targets: perception\n +perception: 'true'\n +smoke_index: '2'/]) {
    assert.match(windowsCanaries, row, `windows-canaries covers ${row}`)
  }
  assert.match(ciText, /\n      - test-canary\n/, 'the root CI job needs the Linux canaries')
  assert.match(windowsText, /\n  windows-canaries:\n    name: Windows Canaries \(\$\{\{ matrix\.part \}\}\)\n    needs: \[windows-build, windows-runtime\]\n    if: \$\{\{ inputs\.code != 'false' \}\}\n/)
  for (const file of ['ci.yml', 'ci-windows.yml', 'Makefile']) {
    const text = readFileSync(file === 'Makefile' ? file : `.github/workflows/${file}`, 'utf8')
    assert.doesNotMatch(text, /CIRCUIT BREAKER \(#561/, `${file} still has the #561 breaker`)
  }
  const action = readFileSync('.github/actions/downstream/action.yml', 'utf8')
  assert.match(action, /repository: Nimblesite\/\$\{\{ inputs\.name \}\}\n +ref: main\n/)
  assert.ok(!existsSync('scripts/ci/downstream.json'), 'no pins file')
  assert.match(readFileSync('scripts/ci/downstream.sh', 'utf8'), /--branch main/)
  // A split repository's files are laid only on a CI runner, never over a developer's checkout.
  const refused = spawnSync('bash', ['scripts/ci/downstream.sh', 'osprey-native'], { encoding: 'utf8', env: { ...process.env, CI: '' } })
  assert.equal(refused.status, 2, refused.stderr)
  assert.match(refused.stderr, /lays split repositories only in CI/)
  assert.ok(!existsSync('src/osprey/examples/casting'), 'nothing was laid')
})

test('coverage identifies failed or skipped report producers before downloading artifacts', () => {
  const producers = coverageJob.match(/^    needs: \[changes, (.+)\]$/m)[1].split(', ')
  const preflight = coverageJob.split('      - uses: actions/checkout@')[0]
  const command = preflight.match(/^        run: \|\n([\s\S]+)$/m)[1]
  const results = Object.fromEntries(producers.map((producer) => [producer, { result: 'success' }]))
  const run = (overrides) => spawnSync('bash', ['-e', '-c', command], {
    env: { ...process.env, NEEDS: JSON.stringify({ ...results, ...overrides }) }, encoding: 'utf8',
  })
  assert.equal(run({}).status, 0)
  const failed = run({ 'test-c-runtime': { result: 'skipped' }, 'test-rust': { result: 'failure' },
    'test-packages': { result: 'cancelled' } })
  assert.equal(failed.status, 1)
  assert.match(failed.stdout, /test-c-runtime: skipped/)
  assert.match(failed.stdout, /test-rust: failure/)
  assert.match(failed.stdout, /test-packages: cancelled/)
})

const stagedBundleFixture = (change) => runStagedBundleFixture(extensionJob, change)

test('staged bundle verification fails closed without recompiling a payload', () => {
  const complete = stagedBundleFixture()
  assert.equal(complete.status, 0, complete.stdout + complete.stderr)
  for (const name of [`osprey${exe}`, ...nativeArchives]) {
    const missing = stagedBundleFixture((root, platform) => rmSync(join(root, platform, name)))
    assert.notEqual(missing.status, 0, `${name}: missing payload accepted`)
    const stale = stagedBundleFixture((root, platform) => writeFileSync(join(root, platform, name), 'stale'))
    assert.notEqual(stale.status, 0, `${name}: stale payload accepted`)
  }
  // [EDITOR-VSIX-WORKBENCH] A bundled application must be its release, whole and unchanged.
  const app = 'apps/workbench'
  for (const [label, change, problem] of [
    ['a changed asset', (root, platform) => writeFileSync(join(root, platform, app, 'workbench/workbench.css'), 'body{color:red}'), /is not the one its release lists/],
    ['an added file', (root, platform) => writeFileSync(join(root, platform, app, 'workbench/extra.css'), 'x'), /is not the one its release lists/],
    ['a missing module', (root, platform) => rmSync(join(root, platform, app, 'workbench.wasm')), /Missing bundled application file workbench\.wasm/],
    ['another ABI', (root, platform) => writeFileSync(join(root, platform, app, 'bundle.json'), readFileSync(join(root, platform, app, 'bundle.json'), 'utf8').replace('abab', 'cdcd')), /was built for native ABI cdcd/],
  ]) {
    const refused = stagedBundleFixture(change)
    assert.notEqual(refused.status, 0, `${label}: accepted`)
    assert.match(refused.stderr, problem, label)
  }
  const shadowed = stagedBundleFixture((root, platform) => {
    writeFileSync(join(root, '_vsix_verify'), 'unrelated file')
    rmSync(join(root, platform, `osprey${exe}`))
  })
  assert.notEqual(shadowed.status, 0, 'a same-named file must not bypass bundle verification')
})

test('malformed detection input fails the gate instead of skipping required jobs', () => withTempDir('ci-scope', (temporary) => {
  const env = { ...process.env, GITHUB_OUTPUT: join(temporary, 'output') }
  const run = (input) => spawnSync(process.execPath, ['scripts/ci/ci-scope.mjs'], { env, input })
  assert.notEqual(run('docs/book/book.json').status, 0)
  const paths = Array.from({ length: 8000 }, (_, index) => `docs/book/manuscript/chapter ${index}.md`)
  assert.equal(run(`${paths.join('\0')}\0`).status, 0)
  assert.match(readFileSync(env.GITHUB_OUTPUT, 'utf8'), /^code=false\nwebsite=false\nbook=true\nbenchmarks=false\nprograms=false\nsite=true\n$/)
}))

// A workspace of `crates/one`, `crates/two` and `outside`, a member beyond
// crates/ like tree-sitter-osprey: the gate walks the manifest's members (#232).
const RUST_MEMBERS = ['crates/one', 'crates/two', 'outside']

function rustCoverageFixture(entries, covered = 100, extra = [], called = 80, { members = RUST_MEMBERS, misses = [] } = {}) {
  return withTempDir('rust-coverage', (root) => {
    const toolchain = join(root, 'src', 'toolchain')
    mkdirSync(toolchain, { recursive: true })
    writeFileSync(join(toolchain, 'Cargo.toml'),
      `[workspace]\nmembers = [\n${members.map(member => `    "${member}",`).join('\n')}\n]\n`)
    writeFileSync(join(root, 'thresholds.json'), JSON.stringify({ projects: { rust: entries } }))
    const active = members.map(member =>
      `SF:${toolchain}/${member}/src/lib.rs\nFNF:100\nFNH:${called}\nLF:100\nLH:${covered}\nend_of_record\n`)
    const untested = misses.map(path =>
      `SF:${toolchain}/${path}\nFNF:12\nFNH:0\nLF:12\nLH:0\nend_of_record\n`)
    writeFileSync(join(root, 'lcov.info'), [...active, ...untested].join(''))
    return spawnSync('make', ['-f', resolve('scripts/make/tests.mk'), '_coverage_check_rust',
      'COVERAGE_THRESHOLDS_FILE=thresholds.json', 'RUST_LCOV=lcov.info', 'RUST_COV_EXEMPT=', ...extra],
      { cwd: root, encoding: 'utf8' })
  })
}

test('Rust coverage gate rejects unlisted crates and invalid thresholds', () => {
  const gate = { threshold: 95, functions: 80, language: 'rust' }
  const all = { one: gate, two: gate, outside: gate }
  const missing = rustCoverageFixture({ one: gate, outside: gate })
  assert.notEqual(missing.status, 0, missing.stdout)
  assert.match(missing.stdout, /two FAIL: workspace member crates\/two is neither gated/)
  const beyond = rustCoverageFixture({ one: gate, two: gate })
  assert.notEqual(beyond.status, 0, beyond.stdout)
  assert.match(beyond.stdout, /outside FAIL: workspace member outside is neither gated/,
    'a member outside crates/ is gated like any other')
  const exempt = rustCoverageFixture({ one: gate, two: gate }, 100, ['RUST_COV_EXEMPT=outside'])
  assert.equal(exempt.status, 0, exempt.stdout + exempt.stderr)
  assert.match(exempt.stdout, /outside EXEMPT/)
  const stale = rustCoverageFixture({ ...all, gone: gate })
  assert.notEqual(stale.status, 0, stale.stdout)
  assert.match(stale.stdout, /gone FAIL: gated in thresholds.json but not a workspace member/)
  for (const threshold of [null, 0, 94, '95', 101]) {
    const invalid = rustCoverageFixture({ ...all, two: { threshold } })
    assert.notEqual(invalid.status, 0, `threshold ${threshold}: ${invalid.stdout}`)
  }
  const passing = rustCoverageFixture(all, 95)
  assert.equal(passing.status, 0, passing.stdout + passing.stderr)
  const failing = rustCoverageFixture(all, 94)
  assert.notEqual(failing.status, 0, failing.stdout)
  assert.match(failing.stdout, /two FAIL: 94.0% < 95%/)
  assert.match(failing.stdout, /outside FAIL: 94.0% < 95%/)
  const uncalled = rustCoverageFixture(all, 100, [], 79)
  assert.notEqual(uncalled.status, 0, uncalled.stdout)
  assert.match(uncalled.stdout, /two FAIL: 79.0% < 80% \(79\/100 functions\)/,
    'lines alone cannot hide an uncalled function (#232)')
  const unstated = rustCoverageFixture({ ...all, two: { threshold: 95, language: 'rust' } })
  assert.notEqual(unstated.status, 0, 'every gated crate states its function floor')
})

test('Rust coverage reports the two deferred Dart paths and enforces equivalent misses in active code', () => {
  const gate = { threshold: 95, functions: 80, language: 'rust' }
  const members = ['crates/osprey-syntax', 'crates/osprey-project', 'crates/one']
  const entries = { 'osprey-syntax': gate, 'osprey-project': gate, one: gate }
  const excluded = ['crates/osprey-syntax/src/dart/lower.rs', 'crates/osprey-project/src/dart_packages.rs']
  const deferred = rustCoverageFixture(entries, 95, [], 80, { members, misses: excluded })
  assert.equal(deferred.status, 0, deferred.stdout + deferred.stderr)
  for (const member of members.slice(0, 2)) {
    const name = member.split('/').pop()
    assert.ok(deferred.stdout.includes(`[rust] ${name} Dart deferred: 0/12 lines, 0/12 functions`))
  }
  const active = ['crates/osprey-syntax/src/dart_tools/lower.rs',
    'crates/osprey-project/src/dart_packages.rs.backup', 'crates/one/src/dart/lower.rs']
  const failing = rustCoverageFixture(entries, 95, [], 80, { members, misses: [...excluded, ...active] })
  assert.notEqual(failing.status, 0, failing.stdout)
  for (const member of members) {
    const name = member.split('/').pop()
    assert.ok(failing.stdout.includes(`[rust] ${name} FAIL: 84.8% < 95% (95/112 lines)`))
    assert.ok(failing.stdout.includes(`[rust] ${name} FAIL: 71.4% < 80% (80/112 functions)`))
  }
})

test('package coverage preserves the complete test recipe and checks without rerunning suites', () => {
  for (const target of ['_test_packages', '_coverage_check_packages', '_conformance-gc',
    '_conformance-arc', '_test_profiler', '_test_vscode_extension', '_coverage_check_vscode_extension', '_test_bench_tools']) {
    assert.equal(testRecipe.filter((line) => line === `$(MAKE) ${target}`).length, 1, target)
  }
  const check = makeRecipe('_coverage_check_packages')
  assert.equal(check.length, 1, 'checking collected coverage must not run unrelated suites')
  assert.match(check[0], /^python3 scripts\/packages\/package_coverage\.py /)
  assert.doesNotMatch(check[0], /--collect/)
})

test('the KLEE engine gates stay out of CI and make ci; the mock oracle and known-bug target stay in the tree', () => {
  // Owner decision 2026-10-26: the engine gates do not guarantee a green
  // signal while issue #306 is open (clean.osp never completes inside the
  // pinned budget), so CI runs none of them, and neither does `make ci`.
  // Verification is by hand:
  // make _test_hunt / make _test_hunt_clean / make _test_hunt_crashes.
  assert.ok(testRecipe.includes('$(MAKE) _test_hunt_mock'))
  assert.deepEqual(testRecipe.filter((command) => /_test_hunt(?!_mock)/.test(command)), [])
  assert.doesNotMatch(readFileSync('Makefile', 'utf8').match(/^ci:.*$/m)[0], /hunt/)
  assert.doesNotMatch(ciText, /brew install klee/)
  assert.doesNotMatch(ciText, /make _test_hunt(?!_mock)/)
  assert.doesNotMatch(ciText, /make _runtime_klee/)
  assert.doesNotMatch(ciText, /_test_hunt_crashes/)
  assert.match(ciJob('test-c-runtime'), /make _test_hunt_mock/)
  assert.match(testsMk, /^_test_hunt_clean:/m)
  const engine = readFileSync('src/toolchain/crates/osprey-cli/tests/hunt_engine.rs', 'utf8')
  assert.match(engine, /const KNOWN_BUGS: \[&str; 1\] = \["clean"\];/)
  for (const control of ['clean.osp', 'clean.expected']) assert.ok(readFileSync(`src/osprey/tests/hunt/${control}`).length > 0)
  assert.match(engine, /const BACKENDS: \[&str; 2\] = \["gc", "arc"\];/)
  assert.ok(readFileSync('src/osprey/tests/hunt/crash.expected').length > 0)
})

test('the pipeline\'s own contracts run on every pull request and hold up no other job', () => {
  const contracts = ciJob('contracts')
  assert.match(contracts, /\n        run: make _ci-contracts\n/)
  assert.doesNotMatch(contracts, /\bif:|needs:|continue-on-error|\|\|/)
  assert.doesNotMatch(ciJob('changes'), /_ci-contracts/)
  assert.match(ciText, /\n      - contracts\n/, 'the root CI job needs it')
})

test('the Rust shards run every test: each name the rest skips, another shard selects', () => {
  assert.match(rustJob, /run: make _test_rust_shard RUST_SHARD=\$\{\{ matrix\.shard \}\}/)
  assert.match(rustJob, /shard: \[packages, corpus, suites, rest\]/)
  assert.match(testsMk, /cargo llvm-cov --manifest-path src\/toolchain\/Cargo\.toml --workspace --profile ci --no-fail-fast --lcov/)
  // The only skip outside the shards is the split repositories' tests, which test-downstream-rust runs.
  for (const line of testsMk.split('\n').filter((text) => /cargo llvm-cov/.test(text))) {
    assert.doesNotMatch(line.replace(' -- $(addprefix --skip ,$(RUST_DOWNSTREAM_TESTS))', ''), /--exclude|--skip/, line)
  }
  assert.match(testsMk, /^RUST_SHARD_ARGS_packages := --test python_packages --test fiber_lifetime -- \$\(RUST_SHARD_PACKAGES\) \$\(RUST_SHARD_FIBERS\)$/m)
  assert.match(testsMk, /^RUST_SHARD_ARGS_corpus := --test emitted_ir_is_wellformed --test examples_compile --test cross_flavor_ir_equiv --test example_warning_hygiene --test corpus --test annotations_suite -- \$\(RUST_SHARD_CORPUS\)$/m)
  assert.match(testsMk, /^RUST_SHARD_ARGS_suites := \$\(addprefix --test ,\$\(RUST_SHARD_SUITES\)\)$/m)
  assert.match(testsMk, /^RUST_SHARD_ARGS_rest := --lib --bins \$\(addprefix --test ,\$\(filter-out \$\(RUST_SHARD_SUITES\),\$\(RUST_TEST_FILES\)\)\) -- \$\(addprefix --skip ,\$\(RUST_SHARD_PACKAGES\) \$\(RUST_SHARD_FIBERS\) \$\(RUST_SHARD_CORPUS\) \$\(RUST_DOWNSTREAM_TESTS\)\)$/m)
  // rest names its test files, so the folders Make searches must hold every test file that Cargo finds.
  const folders = testsMk.match(/^RUST_TEST_FILES := \$\(sort \$\(basename \$\(notdir \$\(wildcard ([^)]+)\)\)\)\)$/m)[1].split(' ')
  const searched = (file) => folders.some((folder) => new RegExp(`^${folder.replaceAll('.', '\\.').replaceAll('*', '[^/]+')}$`).test(file))
  const tracked = execFileSync('git', ['ls-files', 'src/toolchain'], { encoding: 'utf8', maxBuffer: 1 << 26 }).trim().split('\n')
  const crates = tracked.filter((file) => file.endsWith('/Cargo.toml')).map((file) => file.slice(0, -'Cargo.toml'.length))
  const testFiles = tracked.filter((file) => crates.some((crate) => file.startsWith(`${crate}tests/`) && /^([^/]+|[^/]+\/main)\.rs$/.test(file.slice(`${crate}tests/`.length))))
  assert.ok(testFiles.length > 50, 'the workspace has its test files')
  assert.deepEqual(testFiles.filter((file) => !searched(file)), [], 'every test file is in a folder the rest shard reads')
  for (const manifest of crates) assert.doesNotMatch(readFileSync(`${manifest}Cargo.toml`, 'utf8'), /^\[\[test\]\]|^autotests/m, `${manifest} keeps Cargo's own names for its test files`)
  for (const suite of testsMk.match(/^RUST_SHARD_SUITES := (.*)$/m)[1].split(' ')) {
    assert.equal(testFiles.filter((file) => file.endsWith(`/tests/${suite}.rs`)).length, 1, `${suite} is one test file`)
  }
  const fibers = readFileSync('src/toolchain/crates/osprey-cli/tests/fiber_lifetime.rs', 'utf8')
  const tests = [...fibers.matchAll(/#\[test\]\nfn (\w+)\(/g)].map(m => m[1]).sort()
  assert.deepEqual(testsMk.match(/^RUST_SHARD_FIBERS := (.*)$/m)[1].split(' ').sort(), tests, 'packages runs every fiber_lifetime test')
  const binaries = testsMk.match(/^RUST_SHARD_ARGS_corpus := (.*) -- /m)[1].split(' --test ').map(b => b.replace('--test ', ''))
  const corpus = testsMk.match(/^RUST_SHARD_CORPUS := (.*)$/m)[1].split(' ')
  const testRoots = ['osprey-cli', 'osprey-syntax', 'osprey-fmt']
  const readTestBinary = (name) => {
    const file = testRoots.map((crate) => `src/toolchain/crates/${crate}/tests/${name}.rs`).find(existsSync)
    assert.ok(file, `corpus shard binary ${name} must exist in a workspace crate`)
    const body = readFileSync(file, 'utf8')
    const submods = [...body.matchAll(/#\[path = "([^"]+)"\]/g)]
      .map(([, rel]) => join(file.slice(0, file.lastIndexOf('/')), rel)).filter(existsSync)
      .map((sub) => readFileSync(sub, 'utf8'))
    return [body, ...submods].join('\n')
  }
  const sources = binaries.map(readTestBinary).join('\n')
  for (const name of corpus) assert.match(sources, new RegExp(`fn ${name}\\(\\)`), `${name} must be a test in a corpus binary`)
})

// [REPO-SPLIT-CANARY] (#561) The four tests that build a split repository's program run in their own job,
// which lays all three repositories; the coverage shards only skip them.
test('the split repositories\' Rust tests run in CI, each by name, and a run of fewer fails', () => {
  const names = testsMk.match(/^RUST_DOWNSTREAM_TESTS := (.+)$/m)[1].split(' ')
  assert.deepEqual(names, ['a_native_boundary_package_builds_one_wasm_module_exporting_the_boundary',
    'the_daw_renderer_exits_one_on_every_failure_and_zero_when_it_writes', 'assembled_native_app_type_checks',
    'package_docs_export_the_signal_flow_package_with_its_ui_dependency'])
  const sources = ['src/project/tests.rs', 'tests/cases/api_docs_packages.rs', 'tests/cases/compile_run.rs', 'tests/project_e2e.rs']
    .map((file) => readFileSync(`src/toolchain/crates/osprey-cli/${file}`, 'utf8')).join('\n')
  for (const name of names) {
    assert.equal(sources.split(`#[test]\nfn ${name}()`).length, 2, `${name} is one test, never ignored`)
    assert.equal(names.filter((other) => other.includes(name)).length, 1, `${name} is no other name's substring`)
  }
  assert.match(testsMk, /^_checkout_registry_inventory:\n\tbash scripts\/ci\/downstream\.sh --checkout-only osprey-packages$/m)
  assert.match(testsMk, /^_test_rust: _runtime_wasm_direct _checkout_registry_inventory _checkout_examples$/m)
  assert.match(testsMk, /^_test_rust_shard: _runtime_wasm_direct _checkout_examples \$\(if \$\(filter rest,\$\(RUST_SHARD\)\),_checkout_registry_inventory\)$/m)
  assert.match(testsMk, /^RUST_SHARD_ARGS_rest := .*\$\(RUST_DOWNSTREAM_TESTS\)\)$/m)
  assert.doesNotMatch(rustJob, /actions\/downstream/)
  const recipe = makeRecipe('_test_rust_downstream').join('\n')
  assert.match(recipe, /cargo test --manifest-path src\/toolchain\/Cargo\.toml --release -p osprey-cli --bins --test cli_e2e --test project_e2e -- \$\(RUST_DOWNSTREAM_TESTS\) /)
  assert.match(recipe, /\[ "\$\$ran" -eq \$\(words \$\(RUST_DOWNSTREAM_TESTS\)\) \] \|\| \{ .*exit 1; \}/)
  const downstream = ciJob('test-downstream-rust')
  const laid = [...downstream.matchAll(/uses: \.\/\.github\/actions\/downstream\n +with:\n +name: (\S+)/g)].map(([, name]) => name)
  assert.deepEqual(laid, ['osprey-native', 'osprey-packages', 'perception'], 'Native first: the package editor reads its sources')
  assert.match(downstream, /run: make _runtime_wasm\n[\s\S]*install-tools\.sh daw\n[\s\S]*run: make _test_rust_downstream\n/)
  assert.doesNotMatch(downstream, /continue-on-error/)
  assert.match(ciText, /\n      - test-downstream-rust\n/, 'the root CI job needs it')
})

test('the coverage gate reads the merge of every Rust shard', () => {
  const shards = rustJob.match(/shard: \[([^\]]+)\]/)[1].split(', ')
  assert.match(coverageJob, /pattern: coverage-rust-\*/)
  const merge = coverageJob.match(/python3 scripts\/ci\/merge_lcov\.py target\/coverage\/rust\/\{([^}]+)\}\/lcov\.info > target\/coverage\/lcov\.info/)
  assert.ok(merge, 'the merge must name every shard explicitly')
  assert.deepEqual(merge[1].split(','), shards.map(shard => `coverage-rust-${shard}`))
})

registerLintContracts(ciJob('analyse'))

const assertCodeJob = (name, runPattern) => {
  const job = ciJob(name)
  assert.match(job, /needs: \[changes, build\]/)
  assert.match(job, /if:.*needs\.changes\.outputs\.code/)
  if (runPattern) assert.match(job, runPattern)
  return job
}

test('package source coverage runs independently and blocks the required coverage gate', () => {
  const packages = assertCodeJob('test-packages', /run: make _test_packages/)
  assert.match(packages, /name: Upload package coverage\n\s+if: always\(\)/)
  assert.match(packages, /name: coverage-packages/)
  assert.match(packages, /if-no-files-found: error/)
  assert.match(coverageJob, /needs:.*\btest-packages\b/)
})

test('C runtime coverage consumes reports from a single instrumented test run', () => {
  const runtime = ciJob('test-c-runtime')
  const suites = job('build-c-runtime-tests', CI)
  assert.match(suites, /needs: changes\n/)
  assert.match(suites, /make -j"\$\(getconf _NPROCESSORS_ONLN\)" _build_c_runtime_tests/)
  assert.match(suites, /name: c-runtime-tests/)
  assert.doesNotMatch(buildJob, /_build_c_runtime_tests|c-runtime-tests/)
  assert.match(runtime, /needs: \[changes, build, build-c-runtime-tests\]/)
  assert.match(runtime, /name: c-runtime-tests/)
  assert.match(runtime, /make -j2 _test_c_runtime/)
  assert.doesNotMatch(runtime, /_build_c_runtime_tests|_coverage_check_c_runtime/)
  assert.match(runtime, /name: coverage-c-runtime/)
  assert.match(coverageJob, /needs:.*\btest-c-runtime\b/)
  assert.match(coverageJob, /name: coverage-c-runtime/)
  assert.match(coverageJob, /run: make _coverage_check_c_runtime/)
})

// [REPO-SPLIT] The Python app ports, GPT-2 parity, Qwen and vendored-Flutter suites run in osprey-ai's
// and flosprey's own CI; only their canaries run here.
test('the moved Flutter and AI suites run in their own repositories', () => {
  const workflows = readdirSync('.github/workflows').map((name) => readFileSync(`.github/workflows/${name}`, 'utf8')).join('\n')
  for (const gone of [/test-python-app-ports/, /test-gpt2-parity/, /gpt2-weights/, /test-qwen/, /_test_flutter|flutter-upstream/, /bookstore/]) {
    assert.doesNotMatch(workflows, gone, String(gone))
  }
  assert.ok(!existsSync('.github/actions/gpt2-weights'), 'the GPT-2 weights action moved to osprey-ai')
})

registerProofContracts(ciJob('test-proof'))


test('every release publishes only after an unconditional dependency audit', () => {
  assert.match(job('audit'), /uses: \.\/\.github\/workflows\/ci-audit\.yml/)
  assert.doesNotMatch(job('audit'), /^    if:/m)
  for (const name of ['github-release', 'brew', 'scoop', 'vsix', 'publish-marketplace',
    'publish-openvsx', 'deploy-site']) {
    assert.match(job(name), /needs:.*\baudit\b/, `${name} must wait for the audit`)
  }
})

// [WINDOWS-GNU-TARGET] Scoop's `gcc` package is Nuwen MinGW (Win32 threads / MSVCRT, no
// winpthreads); Osprey's Windows runtime is built against UCRT64 + winpthreads, so the Scoop
// manifest must depend on `mingw` (POSIX/SEH/UCRT) alongside `llvm` (#168).
test('the Scoop manifest depends on llvm and POSIX/UCRT mingw, not Nuwen gcc (#168)', () => {
  const scoop = job('scoop')
  assert.match(scoop, /depends:\s*\["llvm",\s*"mingw"\]/)
  assert.doesNotMatch(scoop, /depends:\s*\[[^\]]*"gcc"/)
})

function fixtureGit(directory, ...args) {
  const result = spawnSync('git', ['-c', 'core.hooksPath=/dev/null', ...args], { cwd: directory, encoding: 'utf8' })
  assert.equal(result.status, 0, result.stderr)
  return result.stdout.trim()
}

function commitFixture(directory, subject) {
  fixtureGit(directory, '-c', 'user.name=Fixture', '-c', 'user.email=fixture@example.invalid', 'commit', '-qm', subject, '--allow-empty')
}

// A fresh repository with the CI-local files ignored and one initial commit of the given paths.
function initFixtureRepo(directory, ...paths) {
  fixtureGit(directory, 'init', '-q')
  writeFileSync(join(directory, '.gitignore'), 'target/\nci-step.sh\n')
  fixtureGit(directory, 'add', ...paths)
  commitFixture(directory, 'initial')
}

function runLocalCi(directory, audit) {
  writeFileSync(join(directory, 'ci-step.sh'), [
    'case "$1" in', `  audit) ${audit} ;;`, '  lint|test) printf "ran %s\\n" "$1" ;;', 'esac',
  ].join('\n'))
  return spawnSync('make', ['-j4', '-I', resolve('.'), '-f', resolve('Makefile'), 'MAKE=sh ./ci-step.sh', 'ci'],
    { cwd: directory, encoding: 'utf8' })
}

test('a failed local dependency audit invalidates a previous green push stamp', () => withTempDir('push-gate', (dir) => {
  initFixtureRepo(dir, '.gitignore')
  mkdirSync(join(dir, 'target'))
  const stamp = join(dir, 'target/ci-green')
  writeFileSync(stamp, 'previously tested commit')
  const result = runLocalCi(dir, 'echo fixture-audit-failure >&2; false')
  assert.notEqual(result.status, 0)
  assert.match(result.stderr, /fixture-audit-failure/)
  assert.doesNotMatch(result.stdout, /ran (lint|test)/)
  assert.throws(() => readFileSync(stamp), { code: 'ENOENT' })
}))

test('local CI stamps a clean commit and rejects changes before or during its run', () => withTempDir('ci-source', (directory) => {
  const stamp = join(directory, 'target/ci-green')
  const source = join(directory, 'source.osp')
  writeFileSync(source, 'fn main() = 0\n')
  initFixtureRepo(directory, '.')
  const run = (audit) => runLocalCi(directory, audit)
  const clean = run('echo ran audit')
  assert.equal(clean.status, 0, clean.stderr)
  assert.deepEqual(clean.stdout.match(/^ran \w+$/gm), ['ran audit', 'ran lint', 'ran test'])
  assert.equal(readFileSync(stamp, 'utf8').trim(), fixtureGit(directory, 'rev-parse', 'HEAD'))
  writeFileSync(source, 'fn main() = 1\n')
  const dirty = run('echo audit-ran')
  assert.notEqual(dirty.status, 0)
  assert.doesNotMatch(dirty.stdout, /audit-ran/)
  assert.throws(() => readFileSync(stamp), { code: 'ENOENT' })
  fixtureGit(directory, 'restore', 'source.osp')
  assert.notEqual(run('touch untracked.osp').status, 0)
  assert.throws(() => readFileSync(stamp), { code: 'ENOENT' })
  rmSync(join(directory, 'untracked.osp'))
  assert.notEqual(run('git -c user.name=Fixture -c user.email=fixture@example.invalid commit -qm later --allow-empty').status, 0)
  assert.throws(() => readFileSync(stamp), { code: 'ENOENT' })
}))

test('pushing needs no Make target or wrapper script', () => {
  assert.doesNotMatch(readFileSync('Makefile', 'utf8'), /^(?:##\s+)?push\s*:/m)
  assert.equal(existsSync('scripts/ci/push.sh'), false)
})

test('standalone deployment dispatch runs the mandatory dependency audit first', () => {
  const audit = job('audit', '.github/workflows/deploy-pages.yml')
  assert.match(audit, /uses: \.\/\.github\/workflows\/ci-audit\.yml/)
  assert.doesNotMatch(audit, /^    if:/m)
  assert.match(audit, /^    permissions:\n      contents: read$/m)
  assert.match(job('build-and-deploy', '.github/workflows/deploy-pages.yml'), /needs:.*\baudit\b/)
})

test('Dependabot stages updates and keeps a consolidation PR flowing to main', () => {
  const config = readFileSync('.github/dependabot.yml', 'utf8')
  assert.equal((config.match(/package-ecosystem:/g) ?? []).length,
    (config.match(/target-branch: ["']?dependabot-upgrades/g) ?? []).length)
  const sweep = readFileSync('.github/workflows/dependabot-automerge.yml', 'utf8')
  assert.match(sweep, /github.actor == 'dependabot\[bot\]'/)
  assert.doesNotMatch(sweep, /pull_request_target:/)
  assert.match(sweep, /--head dependabot-upgrades --base main/)
  assert.match(sweep, /git diff -z --name-only/)
})

test('main requires one root job that needs every job, so the ruleset lists none', () => {
  const gate = ciJob('ci')
  assert.match(gate, /^ {4}name: CI\s*$/m)
  assert.match(gate, /if: \$\{\{ always\(\) \}\}/)
  const needs = [...gate.matchAll(/^ {6}- ([\w-]+)\s*$/gm)].map((m) => m[1])
  const jobs = ciText.split(/^jobs:\s*$/m)[1]
  const others = [...jobs.matchAll(/^ {2}([\w-]+):\s*$/gm)].map((m) => m[1]).filter((key) => key !== 'ci')
  assert.deepEqual([...needs].sort(), [...others].sort())
  for (const called of ['ci-windows.yml']) {
    assert.ok(ciText.includes(`uses: ./.github/workflows/${called}`), called)
  }
  const beside = readdirSync('.github/workflows').filter((f) => f !== 'ci.yml' && /\.ya?ml$/.test(f))
    .filter((f) => targetsMainPullRequests(readFileSync(`.github/workflows/${f}`, 'utf8')))
  assert.deepEqual(beside, [])
  const guard = readFileSync('scripts/ci/verify-branch-protection.mjs', 'utf8')
  assert.match(guard, /const REQUIRED_CHECK = 'CI'/)
  assert.doesNotMatch(guard, /EXPECTED_CONTEXTS/)
})

test('branch protection distinguishes staging automation from main CI without exempting jobs', () => {
  for (const branches of ['[main]', '[main, dependabot-upgrades]', '["m*"]']) {
    assert.equal(targetsMainPullRequests(`on:\n  pull_request:\n    branches: ${branches}\n`), true)
  }
  assert.equal(targetsMainPullRequests('on:\n  pull_request:\n'), true)
  assert.equal(targetsMainPullRequests('on:\n  pull_request:\n    branches:\n      - dependabot-upgrades\n'), false)
  assert.equal(targetsMainPullRequests('on:\n  pull_request:\n    branches: [dependabot-upgrades]\n'), false)
  assert.equal(targetsMainPullRequests('on:\n  workflow_call:\n'), false)
  // A Windows checkout with core.autocrlf ends every line with CRLF.
  assert.equal(targetsMainPullRequests('on:\r\n  pull_request:\r\n    branches:\r\n      - dependabot-upgrades\r\n'), false)
  assert.equal(targetsMainPullRequests('on:\r\n  pull_request:\r\n    branches: [dependabot-upgrades]\r\n'), false)
  assert.equal(targetsMainPullRequests('on:\r\n  pull_request:\r\n    branches:\r\n      - main\r\n'), true)
})

test('the detect-ci-scope action exposes every scope key classify returns', () => {
  const action = readFileSync('.github/actions/detect-ci-scope/action.yml', 'utf8')
  for (const key of Object.keys(classify(['x']))) {
    assert.match(action, new RegExp(`^  ${key}:\\n[^\\n]*\\n    value: \\$\\{\\{ steps\\.scope\\.outputs\\.${key} \\}\\}$`, 'm'))
  }
})
