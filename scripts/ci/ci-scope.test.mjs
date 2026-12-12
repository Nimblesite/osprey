import assert from 'node:assert/strict'
import { existsSync, readFileSync, readdirSync, rmSync, mkdirSync, writeFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { spawnSync } from 'node:child_process'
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
  test(label, () => assert.deepEqual(classify(files), { code, website: false, book, benchmarks, programs }))
}

test('website content skips compiler checks but the embedded grammar never does', () => {
  assert.deepEqual(classify(['src/toolchain/website/src/benchmarks.md']), { code: false, website: true, book: false, benchmarks: false, programs: false })
  assert.equal(classify(['src/toolchain/website/src/js/osprey-grammar.mjs']).code, true)
})

test('mixed content and compiler changes retain every applicable check', () => {
  assert.deepEqual(classify(['docs/book/book.json', 'src/toolchain/benchmarks/run.sh', 'src/toolchain/compiler/runtime/memory.c']),
    { code: true, website: false, book: true, benchmarks: true, programs: false })
})

test('all workflows use the shared classifier and content checks remain required', () => {
  const windows = readFileSync('.github/workflows/ci-windows.yml', 'utf8')
  assert.equal(ciText.split('uses: ./.github/actions/detect-ci-scope').length - 1, 2)
  assert.match(windows, /uses: \.\/\.github\/actions\/detect-ci-scope/)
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

test('extension tests receive and reuse the build job\'s complete bundle', () => {
  for (const payload of ['target/osprey-pkg', 'target/package-workspace.wasm']) {
    assert.match(ciJob('build-extension'), new RegExp(`^ +${payload.replaceAll('.', '\\.')}\\s*$`, 'm'), payload)
  }
  const prerequisites = testsMk.match(/^_test_vscode_extension:(.*)$/m)?.[1] ?? ''
  assert.match(prerequisites, /\b_vsix_verify\b/)
  assert.doesNotMatch(prerequisites, /\b_vsix_bundle\b/)
  // [REPO-SPLIT] The tests stage the laid package manager beside the shipped bundle; the shipped
  // bundle itself carries none of it.
  assert.ok(testRecipe.indexOf('$(MAKE) _vsix_bundle_packages') >= 0)
  assert.ok(testRecipe.indexOf('$(MAKE) _vsix_bundle_packages') < testRecipe.indexOf('$(MAKE) _test_vscode_extension'))
  assert.ok(testRecipe.indexOf('$(MAKE) downstream') < testRecipe.indexOf('$(MAKE) _vsix_bundle_packages'))
  const shipped = readFileSync('scripts/make/extension.mk', 'utf8').match(/^_vsix_bundle:[^\n]*\n(?:\t[^\n]*\n)+/m)?.[0] ?? ''
  assert.doesNotMatch(shipped, /osprey-pkg|osprey-registry|package-workspace|packages\/manager/)
  // The proof workbench is Osprey Native's [REPO-SPLIT-NATIVE-APPS]: the bundle builds only its locked
  // registry package, and no workbench source lives here [WORKBENCH-VSIX-PICKUP].
  assert.match(shipped, /^_vsix_bundle: _vsix_bundle_workbench$/m)
  assert.match(readFileSync('scripts/make/extension.mk', 'utf8'), /^_vsix_bundle_workbench: \$\(BIN\) \| _runtime_wasm\n\tbash scripts\/ci\/workbench-bundle\.sh \$\(BIN\) "\$\(EXT_DIR\)\/bin\/\$\(EXT_PLATFORM\)\/apps"$/m)
  assert.match(readFileSync('scripts/ci/workbench-release', 'utf8'), /^client=v\d+\.\d+\.\d+\nclient_sums=[0-9a-f]{64}\nlauncher=v\d+\.\d+\.\d+\nlauncher_sums=[0-9a-f]{64}\n$/)
  assert.match(readFileSync('scripts/ci/workbench/osprey.lock', 'utf8'), /"name":"workbench","scope":"osprey"/)
  assert.doesNotMatch(buildJob, /workbench/)
  for (const required of [/name: Restore bundled extension assets/, /chmod \+x[^\n]*target\/osprey-pkg/,
    /chmod \+x[^\n]*src\/toolchain\/vscode-extension\/bin\/linux-x64\/osprey-pkg/]) assert.match(extensionJob, required)
})

test('extension source fixtures have the WASI linker, sysroot and runtime archive before coverage', () => {
  const beforeCoverage = extensionJob.split('- name: Extension suite with V8 coverage')[0]
  assert.match(beforeCoverage, /apt-get install[^\n]*\blld\b/)
  assert.match(beforeCoverage, /wasi-sysroot-\$\{WASI_SDK_VERSION\}/)
  assert.match(beforeCoverage, /test -d .*lib\/wasm32-wasip1/)
  assert.match(beforeCoverage, /OSPREY_WASI_SYSROOT=.*>> "\$GITHUB_ENV"/)
  assert.match(beforeCoverage, /run: make _runtime_wasm/)
  assert.match(buildJob, /compiler\/bin\/\*\.a/)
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
  for (const command of ['make -C src/toolchain/targets/ios/tests corpus\n', 'make -C src/toolchain/targets/ios/tests apps\n', 'make -C src/toolchain/targets/macos/tests examples']) {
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
  assert.match(apple, /^ {10}- part: iOS\n {12}minutes: 22\n {12}run: make -C src\/toolchain\/targets\/ios\/tests corpus$/m)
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

test('failed coverage producers stop report retrieval and comparison', () => {
  assert.match(coverageJob, /name: Require successful coverage producers[^\n]*\n\s+id: producers/)
  for (const gate of ['VS Code extension thresholds', 'Package thresholds', 'C runtime thresholds', '"@osprey/ferroui threshold"']) {
    assert.ok(coverageJob.includes(`- name: ${gate}\n        if: \${{ !cancelled() && steps.producers.outcome == 'success' }}`))
  }
  assert.equal([...coverageJob.matchAll(/uses: actions\/download-artifact@v8\n\s+if: \$\{\{ !cancelled\(\) && steps\.producers\.outcome == 'success' \}\}/g)].length, 4)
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

test('local CI and hosted CI run the app smoke canaries once on each platform with their built compiler', () => {
  // [REPO-SPLIT-CANARY] Osprey Native's, Perception's and the package manager's main branches.
  assert.equal(makeRecipe('ci').filter((line) => line === '$(MAKE) test').length, 1)
  const laid = testRecipe.indexOf('$(MAKE) downstream')
  assert.ok(laid >= 0, 'make test lays the split repositories')
  assert.equal(testRecipe.filter((line) => line === '$(MAKE) _canaries').length, 1)
  assert.ok(testRecipe.indexOf('$(MAKE) _canaries') > laid, 'the canaries run on the laid repositories')
  assert.ok(!testRecipe.some((line) => /_test_registry|targets\/tests synth/.test(line)), 'their full suites run in their own repositories')
  const hosted = job('test-canary', '.github/workflows/ci.yml')
  const setup = hosted.indexOf('uses: ./.github/actions/setup-osprey-compiler')
  const packages = hosted.indexOf('name: osprey-packages')
  const perception = hosted.indexOf('name: perception')
  const run = hosted.indexOf('run: make _canaries\n')
  assert.ok(setup >= 0 && packages > setup && perception > packages && run > perception, hosted)
  assert.doesNotMatch(hosted, /ssh-key|DEPLOY_KEY/, 'the split repositories are read keyless, as public repositories')
  assert.match(job('ci', '.github/workflows/ci.yml'), /^      - test-canary$/m)
  // Each app's smoke target, never a repository's full `make canary`, with the prebuilt compiler.
  assert.deepEqual(makeRecipe('_canaries'), ['$(MAKE) -k -C src/toolchain/targets/tests casting perception packages OSPREY_PREBUILT=1'])
  assert.ok(makeRecipe('canaries').includes('$(MAKE) _canaries'))
  assert.deepEqual(makeRecipe('downstream'), ['bash scripts/ci/downstream.sh'])
  // Linux here, macOS in the Apple gate and Windows in ci-windows.
  // Every canary job runs whenever code changed: none is switched off with `false &&` (#484).
  assert.match(ciJob('test-canary'), /if: \$\{\{ needs\.changes\.outputs\.code == 'true' \}\}/)
  assert.match(ciJob('test-apple'), /- part: Canaries\n {12}minutes: 15\n {12}run: make _canaries$/m)
  assert.match(ciJob('test-apple'), /if: \$\{\{ matrix\.part == 'Canaries' \}\}\n +uses: \.\/\.github\/actions\/downstream\n +with:\n +name: perception/)
  const windows = readFileSync('.github/workflows/ci-windows.yml', 'utf8')
  assert.match(windows, /windows-canaries:\n +name: Windows Canaries\n +needs: \[changes, windows-build\]\n +if: \$\{\{ needs\.changes\.outputs\.code == 'true' \}\}/)
  assert.match(windows, /name: osprey-packages\n[\s\S]*name: perception\n[\s\S]*- name: App smoke canaries\n +shell: msys2 \{0\}\n +run: make _canaries /)
  // They read each repository's main, never a pinned commit.
  const action = readFileSync('.github/actions/downstream/action.yml', 'utf8')
  assert.match(action, /repository: Nimblesite\/\$\{\{ inputs\.name \}\}\n +ref: main\n/)
  assert.ok(!existsSync('scripts/ci/downstream.json'), 'no pins file')
  assert.match(readFileSync('scripts/ci/downstream.sh', 'utf8'), /--branch main/)
})

test('coverage identifies failed or skipped report producers before downloading artifacts', () => {
  const producers = coverageJob.match(/^    needs: \[changes, (.+)\]$/m)[1].split(', ')
  const preflight = coverageJob.split('      - uses: actions/checkout@v7')[0]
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
  for (const name of [`osprey${exe}`, `osprey-pkg${exe}`, `osprey-registry${exe}`, 'package-workspace.wasm', ...nativeArchives]) {
    const missing = stagedBundleFixture((root, platform) => rmSync(join(root, platform, name)))
    assert.notEqual(missing.status, 0, `${name}: missing payload accepted`)
    const stale = stagedBundleFixture((root, platform) => writeFileSync(join(root, platform, name), 'stale'))
    assert.notEqual(stale.status, 0, `${name}: stale payload accepted`)
  }
  if (process.platform !== 'win32') {
    // [PACKAGE-LOCAL-REGISTRY] The VSIX carries the registry server and never packages.
    const packaged = stagedBundleFixture((root, platform) => {
      mkdirSync(join(root, platform, 'registry/@osprey/testing'), { recursive: true })
      writeFileSync(join(root, platform, 'registry/@osprey/testing/osprey.toml'), 'name = "@osprey/testing"\n')
    })
    assert.notEqual(packaged.status, 0, 'a bundle carrying registry packages accepted')
    assert.match(packaged.stderr, /The VSIX bundles no packages/)
  }
  // [EDITOR-VSIX-WORKBENCH] The restored bundle must carry Osprey Native's workbench release, whole and unchanged.
  const app = 'apps/workbench'
  for (const [label, change, problem] of [
    ['no workbench', (root, platform) => rmSync(join(root, platform, 'apps'), { recursive: true }), /Missing bundled application for osprey\.workbench\.open/],
    ['a changed asset', (root, platform) => writeFileSync(join(root, platform, app, 'workbench/workbench.css'), 'body{color:red}'), /is not the one its release lists/],
    ['an added file', (root, platform) => writeFileSync(join(root, platform, app, 'workbench/extra.css'), 'x'), /is not the one its release lists/],
    ['a missing module', (root, platform) => rmSync(join(root, platform, app, 'workbench.wasm')), /Missing bundled application file workbench\.wasm/],
    ['another ABI', (root, platform) => writeFileSync(join(root, platform, app, 'bundle.json'), readFileSync(join(root, platform, app, 'bundle.json'), 'utf8').replace('abab', 'cdcd')), /was built for native ABI cdcd/],
  ]) {
    const refused = stagedBundleFixture(change)
    assert.notEqual(refused.status, 0, `${label}: accepted`)
    assert.match(refused.stderr, problem, label)
  }
  const invalid = stagedBundleFixture((root, platform) => {
    for (const file of ['target/package-workspace.wasm', `${platform}/package-workspace.wasm`]) writeFileSync(join(root, file), 'invalid WASM')
  })
  assert.notEqual(invalid.status, 0, 'matching invalid WASM accepted')
  assert.match(invalid.stderr, /Invalid package workspace WASM/)
  const shadowed = stagedBundleFixture((root, platform) => {
    writeFileSync(join(root, '_vsix_verify'), 'unrelated file')
    rmSync(join(root, platform, `osprey-pkg${exe}`))
  })
  assert.notEqual(shadowed.status, 0, 'a same-named file must not bypass bundle verification')
})

test('malformed detection input fails the gate instead of skipping required jobs', () => withTempDir('ci-scope', (temporary) => {
  const env = { ...process.env, GITHUB_OUTPUT: join(temporary, 'output') }
  const run = (input) => spawnSync(process.execPath, ['scripts/ci/ci-scope.mjs'], { env, input })
  assert.notEqual(run('docs/book/book.json').status, 0)
  const paths = Array.from({ length: 8000 }, (_, index) => `docs/book/manuscript/chapter ${index}.md`)
  assert.equal(run(`${paths.join('\0')}\0`).status, 0)
  assert.match(readFileSync(env.GITHUB_OUTPUT, 'utf8'), /^code=false\nwebsite=false\nbook=true\nbenchmarks=false\nprograms=false\n$/)
}))

// A workspace of `crates/one`, `crates/two` and `outside`, a member beyond
// crates/ like tree-sitter-osprey: the gate walks the manifest's members (#232).
const RUST_MEMBERS = ['crates/one', 'crates/two', 'outside']

function rustCoverageFixture(entries, covered = 100, extra = [], called = 80) {
  return withTempDir('rust-coverage', (root) => {
    const toolchain = join(root, 'src', 'toolchain')
    mkdirSync(toolchain, { recursive: true })
    writeFileSync(join(toolchain, 'Cargo.toml'),
      `[workspace]\nmembers = [\n${RUST_MEMBERS.map(member => `    "${member}",`).join('\n')}\n]\n`)
    writeFileSync(join(root, 'thresholds.json'), JSON.stringify({ projects: { rust: entries } }))
    writeFileSync(join(root, 'lcov.info'), RUST_MEMBERS.map(member =>
      `SF:${toolchain}/${member}/src/lib.rs\nFNF:100\nFNH:${called}\nLF:100\nLH:${covered}\nend_of_record\n`).join(''))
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

test('package coverage preserves the complete test recipe and checks without rerunning suites', () => {
  for (const target of ['_test_packages', '_coverage_check_packages', '_test_python_app_ports', '_conformance-gc',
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

test('the Rust shards run every test: each name the rest skips, another shard selects', () => {
  assert.match(rustJob, /run: make _test_rust_shard RUST_SHARD=\$\{\{ matrix\.shard \}\}/)
  assert.match(rustJob, /shard: \[packages, corpus, rest\]/)
  assert.match(testsMk, /cargo llvm-cov --manifest-path src\/toolchain\/Cargo\.toml --workspace --profile ci --lcov/)
  assert.doesNotMatch(testsMk, /cargo llvm-cov[^\n]*(?:--exclude|--skip)/)
  assert.match(testsMk, /^RUST_SHARD_ARGS_packages := --test python_packages --test fiber_lifetime -- \$\(RUST_SHARD_PACKAGES\) \$\(RUST_SHARD_FIBERS\)$/m)
  assert.match(testsMk, /^RUST_SHARD_ARGS_corpus := --test emitted_ir_is_wellformed --test examples_compile --test cross_flavor_ir_equiv --test example_warning_hygiene --test dart --test corpus --test annotations_suite -- \$\(RUST_SHARD_CORPUS\)$/m)
  assert.match(testsMk, /^RUST_SHARD_ARGS_rest := -- \$\(addprefix --skip ,\$\(RUST_SHARD_PACKAGES\) \$\(RUST_SHARD_FIBERS\) \$\(RUST_SHARD_CORPUS\)\)$/m)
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

test('the Rust shard that renders a WAV lays Perception and installs its native tools before it runs', () => {
  const perception = rustJob.match(/- name: Lay Perception \(Nimblesite\/perception\)\n\s+if: \$\{\{ matrix\.shard == 'rest' \}\}\n\s+uses: \.\/\.github\/actions\/downstream/)
  const dependency = rustJob.match(/- name: Install DAW render tools\n\s+if: \$\{\{ matrix\.shard == 'rest' \}\}\n\s+run: sudo apt-get install -y ffmpeg xxd/)
  assert.ok(perception)
  assert.ok(dependency)
  assert.ok(perception.index < rustJob.indexOf('run: make _test_rust_shard'))
  assert.ok(dependency.index < rustJob.indexOf('run: make _test_rust_shard'))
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
  assert.match(buildJob, /make -j"\$\(getconf _NPROCESSORS_ONLN\)" _build_c_runtime_tests/)
  assert.match(buildJob, /name: c-runtime-tests/)
  assert.match(runtime, /name: c-runtime-tests/)
  assert.match(runtime, /make -j2 _test_c_runtime/)
  assert.doesNotMatch(runtime, /_build_c_runtime_tests|_coverage_check_c_runtime/)
  assert.match(runtime, /name: coverage-c-runtime/)
  assert.match(coverageJob, /needs:.*\btest-c-runtime\b/)
  assert.match(coverageJob, /name: coverage-c-runtime/)
  assert.match(coverageJob, /run: make _coverage_check_c_runtime/)
})

test('application ports have an independent complete backend gate', () => {
  assertCodeJob('test-python-app-ports', /run: make _test_python_app_ports/)
})

// [CI-GPT2-PARITY] The GPT-2 cross-flavor parity test is #[ignore]d for its checkpoint, so the
// Rust shards never run it: the dedicated job must restore the checkpoint from cache before it
// downloads one, save it only after that download, and run the ignored test by its exact name.
// `--exact` on a renamed test runs nothing and passes, so the name the recipe passes is held to the
// #[ignore]d test in the source.
test('the ignored GPT-2 parity test runs in CI from a cached checkpoint, by name', () => {
  const parity = assertCodeJob('test-gpt2-parity', /run: make _test_gpt2_parity\s*$/m)
  assert.match(parity, /- name: Restore the GPT-2 checkpoint\n\s+id: gpt2-weights\n\s+uses: actions\/cache\/restore@v6\n\s+with:\n\s+path: src\/osprey\/examples\/llms\/gpt2\/weights\n\s+key: gpt2-weights-/)
  assert.match(parity, /- name: Download the GPT-2 checkpoint\n\s+if: steps\.gpt2-weights\.outputs\.cache-hit != 'true'\n\s+run: make _gpt2_weights\n\s+- name: Save the GPT-2 checkpoint\n\s+if: steps\.gpt2-weights\.outputs\.cache-hit != 'true'\n\s+uses: actions\/cache\/save@v6/)
  assert.match(parity, /run: make _test_gpt2_parity\s*$/m)
  const recipe = makeRecipe('_test_gpt2_parity').join('\n')
  assert.match(recipe, /cargo test --manifest-path src\/toolchain\/Cargo\.toml --release -p osprey-cli --test cross_flavor_equiv -- --ignored --exact \$\(GPT2_PARITY_TEST\)/)
  assert.match(testsMk, /^_test_gpt2_parity: _gpt2_weights$/m)
  assert.deepEqual(makeRecipe('_gpt2_weights'), [])
  const name = testsMk.match(/^GPT2_PARITY_TEST := ([\w]+)$/m)?.[1]
  assert.ok(name, 'the recipe must name the test in one variable')
  const source = readFileSync('src/toolchain/crates/osprey-cli/tests/cross_flavor_equiv.rs', 'utf8')
  assert.match(source, new RegExp(`#\\[ignore[^\\n]*\\nfn ${name}\\(\\)`), `${name} must be the #[ignore]d test`)
})

registerProofContracts(ciJob('test-proof'))


test('every release publishes only after an unconditional dependency audit', () => {
  assert.match(job('audit'), /uses: \.\/\.github\/workflows\/ci-audit\.yml/)
  assert.doesNotMatch(job('audit'), /^    if:/m)
  for (const name of ['github-release', 'brew', 'scoop', 'vsix', 'publish-marketplace',
    'publish-openvsx', 'deploy-site', 'deploy-webcompiler']) {
    assert.match(job(name), /needs:.*\baudit\b/, `${name} must wait for the audit`)
  }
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
  for (const file of ['.github/workflows/deploy-pages.yml', '.github/workflows/deploy-webcompiler.yml']) {
    const audit = job('audit', file)
    assert.match(audit, /uses: \.\/\.github\/workflows\/ci-audit\.yml/)
    assert.doesNotMatch(audit, /^    if:/m)
    assert.match(audit, /^    permissions:\n      contents: read$/m)
  }
  assert.match(job('build-and-deploy', '.github/workflows/deploy-pages.yml'), /needs:.*\baudit\b/)
  assert.match(job('deploy', '.github/workflows/deploy-webcompiler.yml'), /needs:.*\baudit\b/)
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

test('merged Rust shards keep function records, hit when any shard called them', () => withTempDir('merge-lcov', (root) => {
  const shard = (name, body) => { writeFileSync(join(root, name), body); return join(root, name) }
  const first = shard('a.info', 'SF:/x/lib.rs\nFN:3,alpha\nFN:9,beta\nFNDA:2,alpha\nFNDA:0,beta\nDA:3,2\nDA:9,0\nend_of_record\n')
  const second = shard('b.info', 'SF:/x/lib.rs\nFN:3,alpha\nFN:9,beta\nFN:14,gamma\nFNDA:0,alpha\nFNDA:1,beta\nFNDA:0,gamma\nDA:3,0\nDA:9,1\nend_of_record\n')
  const merged = spawnSync('python3', ['scripts/ci/merge_lcov.py', first, second], { encoding: 'utf8' })
  assert.equal(merged.status, 0, merged.stderr)
  assert.match(merged.stdout, /FNDA:2,alpha\nFNDA:1,beta\nFNDA:0,gamma\nFNF:3\nFNH:2\n/)
  assert.match(merged.stdout, /DA:3,2\nDA:9,1\nLH:2\nLF:2\n/)
}))
