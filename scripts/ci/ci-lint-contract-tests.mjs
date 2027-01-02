// The three `_lint` commands no other workflow runs, and the guard that keeps
// them reachable. `_lint` (scripts/make/tests.mk) has twelve steps; the
// required analysis job re-implements them inline, and these three were the
// only ones absent from every workflow — so a licence-bundle or dead-code
// regression could not fail a merge. The caller passes the `build` job text,
// so this file needs no workflow parser of its own.
import assert from 'node:assert/strict'
import { test } from 'node:test'
import { readFileSync, readdirSync, mkdirSync, writeFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { spawnSync } from 'node:child_process'
import { job, workflowText } from './ci-workflow-text.mjs'
import { withTempDir } from './ci-bundle-fixture.mjs'

const ciFile = '.github/workflows/ci.yml'
const workflow = workflowText(ciFile)

const LINT_COMMANDS = ['node scripts/ci/verify-no-dead-code.mjs',
  'node scripts/packages/verify-package-licenses.mjs', 'node --test scripts/packages/test-package-licenses.mjs']

test('Zed builds in phase one and tests the cached compiler once in phase two', () => {
  // Phase one's build-extension job builds it beside the extension bundle, off the compiler's critical path.
  const build = job('build-extension', ciFile)
  const extension = job('test-extension', ciFile)
  assert.match(build, /needs: \[changes, build, build-wasm-runtime\]/)
  assert.doesNotMatch(job('build', ciFile), /zed-extension build|make _vsix_/)
  assert.match(build, /rustup target add wasm32-wasip2/)
  assert.match(build, /make -C src\/toolchain\/zed-extension build/)
  assert.match(build, /target\/wasm32-wasip2\/debug\/osprey_zed\.wasm/)
  assert.doesNotMatch(build, /zed-extension (?:test|stdio-test)/)
  assert.equal(workflow.match(/make -C src\/toolchain\/zed-extension stdio-test/g)?.length, 1)
  assert.match(extension, /name: osprey-build/)
  assert.match(extension, /name: osprey-extension-tools\n +path: target/)
  assert.match(extension, /make -C src\/toolchain\/zed-extension stdio-test/)
  assert.doesNotMatch(extension, /zed-extension (?:build|test)\b/)
})

test('WASM tests use only their toolchain and retain every acceptance step', () => {
  const wasm = job('test-wasm', ciFile)
  assert.doesNotMatch(wasm, /setup-osprey-compiler|libc6-dbg|lldb/)
  for (const step of [/install-tools\.sh compiler wasm\n/, /timeout-minutes: 6/, /name: osprey-build/,
    /make _runtime_wasm/, /for sample in \{hello,studio\}\.\{osp,ospml,dart,py,clj\}; do\n/, /osprey "src\/osprey\/examples\/wasm\/\$sample" --target=wasm32 --compile -o "\$module"\n/,
    /wasm-validate "\$module"\n/, /wasm-smoke\.mjs "\$module" "\$expected"\n/, /wasm-browser-smoke\.mjs "\$module" "\$expected"\n/,
    /make _test_wasm_goldens/]) assert.match(wasm, step)
  const doctests = job('test-wasm-doctests', ciFile)
  for (const step of [/timeout-minutes: 6/, /\*install-wasm-toolchain/, /\*download-osprey-build/,
    /\*build-wasm-runtime/, /make _test_wasm_doctests/]) assert.match(doctests, step)
  assert.match(workflow, /- test-wasm-doctests\n/)
})

test('Only the Linux profiler suite installs glibc debug symbols', () => {
  const setup = readFileSync('.github/actions/setup-osprey-compiler/action.yml', 'utf8')
  assert.doesNotMatch(setup, /install-tools\.sh[^\n]*profiler/)
  assert.match(workflow, /- name: Profiler suite\n        run: \|\n[\s\S]*?install-tools\.sh profiler\n          make _test_profiler/)
  assert.equal(workflow.match(/install-tools\.sh[^\n]*profiler/g)?.length, 1)
})

test('analysis checks the workspace without rebuilding the release compiler', () => {
  const analyse = job('analyse', ciFile)
  assert.match(analyse, /uses: \.\/\.github\/actions\/setup-osprey-compiler\n        with:\n          build: 'false'/)
})

test('Website E2E reuses the current build and can still run when it is skipped', () => {
  const website = job('test-website', ciFile)
  assert.match(website, /^    needs: \[changes, build, test-ferroui-browser\]$/m)
  // Plans and agent instructions are all the site never reads: a PR of only those skips it.
  assert.match(website, /^    if: \$\{\{ !cancelled\(\) && needs\.changes\.outputs\.site == 'true' \}\}$/m)
  assert.match(website, /Download compiler artifacts\n        if: \$\{\{ needs\.build\.result == 'success' \}\}[\s\S]*?name: osprey-build/)
  // [CI-CACHE-MAIN] It restores the compiler cache main seeds, under the key the setup action saves.
  const seeded = readFileSync('.github/actions/setup-osprey-compiler/action.yml', 'utf8')
    .match(/key: (\$\{\{ runner\.os \}\}-cargo-osprey-.*)/)?.[1]
  assert.ok(seeded && website.includes(`key: ${seeded}\n`), 'the website job must use the seeded cargo cache key')
  // Every half runs, or the other half's tests are in no job at all.
  const halves = website.match(/^        shard: \[(.*)\]$/m)?.[1].split(', ').map(Number)
  assert.deepEqual(halves, halves?.map((_, index) => index + 1))
  assert.ok(halves.length > 1 && website.includes(`run: npm test -- --shard=\${{ matrix.shard }}/${halves.length}\n`))
  assert.match(website, /run: npm test [^\n]*\n[\s\S]*?WEBSITE_PREBUILT_COMPILER: \$\{\{ needs\.build\.result == 'success' && '1' \|\| '' \}\}/)
  const makefile = readFileSync('src/toolchain/website/Makefile', 'utf8')
  assert.match(makefile, /ifeq \(\$\(WEBSITE_PREBUILT_COMPILER\),1\)\n\ttest -x "\$\(BIN\)"\nelse\n\tcargo build .*--release -p osprey-cli\nendif/)
})

// A job-shaped block with the contract's own name and detector gate, so an
// evasion fails on the guard and not on an incidental mismatch.
const JOB_HEADER = '  build:\n    name: Build, Format & Analyse\n    needs: changes\n' +
  "    if: ${{ needs.changes.outputs.code == 'true' }}\n    runs-on: ubuntu-latest\n" +
  '    timeout-minutes: 30\n    steps:\n'

const EVASIONS = [
  `      # run: ${LINT_COMMANDS[0]}\n`,
  `      - if: \${{ needs.changes.outputs.code == 'true' }}\n        run: ${LINT_COMMANDS[0]}\n`,
  `      - name: Dead-code gate intact\n        continue-on-error: true\n        run: ${LINT_COMMANDS[0]}\n`,
  '      - name: Dead-code gate intact\n        run: node scripts/ci/verify-node-deps-guard.mjs\n',
  `      - name: Dead-code gate intact\n        run: |\n          run: ${LINT_COMMANDS[0]}\n`,
]

// The step carrying `run: <command>` as its own raw eight-space run line, if
// any. Membership is checked before trimming, and a step that opens a block
// scalar is refused outright, so text inside a `run: |` body is never a run
// line however it is indented; comments and other steps cannot match either.
const OPENS_BLOCK = /^ {6}(?:- )?run: [|>]/
const stepRunning = (build, command) =>
  build.split(/(?=^ {6}- )/m).map((step) => step.split('\n'))
    .find((lines) => lines.includes(`        run: ${command}`) && !lines.some((line) => OPENS_BLOCK.test(line)))

// That step must also carry no `if:` in any spelling (`if:` indented under the
// dash or written on the dash line) and no `continue-on-error`, which would
// swallow the failure instead of failing CI.
const assertUngated = (build, command) => {
  const step = stepRunning(build, command)
  assert.ok(step, `${command} must run as its own run: line`)
  const lines = (step ?? []).map((line) => line.trim())
  assert.ok(!lines.some((line) => /^(?:-\s*)?if:/.test(line)), `${command} must not be individually skipped`)
  assert.ok(!lines.some((line) => line.includes('continue-on-error')), `${command} must not swallow a failure`)
}

const assertBuildRunsLint = (build) => {
  assert.match(build, /^    name: Format & Analyse$/m)
  assert.match(build, /^    if: \$\{\{ needs\.changes\.outputs\.code == 'true' \}\}$/m)
  assert.doesNotMatch(build, /continue-on-error/)
  for (const command of LINT_COMMANDS) assertUngated(build, command)
}

const assertGuardRejectsEvasions = () => {
  for (const evasion of EVASIONS) {
    assert.throws(() => assertUngated(JOB_HEADER + evasion, LINT_COMMANDS[0]), evasion)
  }
}

export const registerLintContracts = (build) => {
  test('the analyse job runs the lint commands no other workflow covers', () => assertBuildRunsLint(build))
  test('the run-line guard rejects a commented, gated, suppressed or missing lint command', assertGuardRejectsEvasions)
}

function deadCodeFixture(product, tests, { nested = false, testFile = 'tests.rs', library = '', descendants = {}, ignored = {} } = {}) {
  return withTempDir('dead-code', (root) => {
    mkdirSync(join(root, 'scripts/ci'), { recursive: true })
    const source = join(root, 'src/toolchain/crates/fixture/src')
    mkdirSync(source, { recursive: true })
    writeFileSync(join(root, 'scripts/ci/check.mjs'), readFileSync('scripts/ci/verify-no-dead-code.mjs'))
    const testDir = nested ? join(source, 'env') : source
    mkdirSync(testDir, { recursive: true })
    writeFileSync(join(source, nested ? 'env.rs' : 'main.rs'), product)
    writeFileSync(join(testDir, testFile), tests)
    if (library) writeFileSync(join(source, 'lib.rs'), library)
    for (const [name, contents] of Object.entries(descendants)) {
      const file = join(testDir, name)
      mkdirSync(dirname(file), { recursive: true })
      writeFileSync(file, contents)
    }
    // The gate reads the repository's own files through git, as in a real checkout.
    assert.equal(spawnSync('git', ['init', '-q'], { cwd: root }).status, 0)
    writeFileSync(join(root, '.gitignore'), Object.keys(ignored).map(name => `/${name}`).join('\n'))
    for (const [name, contents] of Object.entries(ignored)) {
      mkdirSync(dirname(join(root, name)), { recursive: true })
      writeFileSync(join(root, name), contents)
    }
    return spawnSync(process.execPath, [join(root, 'scripts/ci/check.mjs')], { encoding: 'utf8' })
  })
}

function assertOrphanWithoutHelper(result, helperName) {
  assert.equal(result.status, 1)
  assert.match(result.stderr, /fn orphan/)
  assert.doesNotMatch(result.stderr, helperName)
}

test('dead-code gate never counts a name in a gitignored file, such as a split-out repository laid over this one', () => {
  const product = 'pub fn orphan() {}\nfn main() {}'
  const lay = { 'src/toolchain/hosts/gpui/src/lib.rs': 'fn host() { orphan(); }' }
  const laid = deadCodeFixture(product, '', { ignored: lay })
  assertOrphanWithoutHelper(laid, /fn host/)
  const tracked = deadCodeFixture(product, '', { descendants: { '../../../hosts/gpui/src/lib.rs': lay['src/toolchain/hosts/gpui/src/lib.rs'] } })
  assert.equal(tracked.status, 0, tracked.stderr)
})

test('dead-code gate distinguishes test module helpers from unused product code', () => {
  for (const nested of [false, true]) {
    const declaration = nested ? '#[expect(\n    clippy::indexing_slicing\n)]\npub(crate) mod tests;' : 'mod tests;'
    const helper = deadCodeFixture(`pub fn active() {}\n#[cfg(test)]\n${declaration}\nfn main() { active(); }`,
      'pub(crate) fn assembled_program() {}', { nested })
    assert.equal(helper.status, 0, helper.stderr)
  }
  const dead = deadCodeFixture('pub fn orphan() {}\n#[cfg(test)]\nmod tests;\nfn main() {}',
    '#[test]\nfn regression() { crate::orphan(); }')
  assert.equal(dead.status, 1)
  assert.match(dead.stderr, /src\/toolchain\/crates\/fixture\/src\/main.rs:1  fn orphan/)
  for (const declaration of ['#[cfg(test)] mod witness;', '#[cfg(test)]\n#[path = "witness.rs"]\nmod verification;']) {
    const named = deadCodeFixture(`pub fn orphan() {}\n${declaration}\nfn main() {}`,
      'pub fn regression() { crate::orphan(); }', { testFile: 'witness.rs' })
    assertOrphanWithoutHelper(named, /fn regression/)
  }
  const shared = deadCodeFixture('#[cfg(test)] mod witness;\nfn main() {}',
    'pub fn active() {}', { testFile: 'witness.rs', library: 'mod witness;\nfn use_shared() { witness::active(); }' })
  assert.equal(shared.status, 0, shared.stderr)
  const productModule = deadCodeFixture('mod tests;\nfn main() {}', 'pub fn unused_product() {}')
  assert.equal(productModule.status, 1)
  assert.match(productModule.stderr, /fn unused_product/)
  const comment = deadCodeFixture('// #[cfg(test)]\nmod tests;\nfn main() {}', 'pub fn unused_product() {}')
  assert.equal(comment.status, 1)
  const live = deadCodeFixture('pub fn active() {}\nfn main() { active(); }', '')
  assert.equal(live.status, 0, live.stderr)
  assert.match(live.stdout, /1 public items/)
  const missing = deadCodeFixture('fn main() {}', '')
  assert.equal(missing.status, 1)
  assert.match(missing.stderr, /no public Rust declarations/)
})

test('dead-code gate follows test modules through descendants and keeps shared product routes', () => {
  const entry = 'pub fn orphan() {}\n#[cfg(test)] mod witness;\nfn main() {}'
  for (const { shared, gated } of [{}, { shared: true }, { shared: true, gated: true }]) {
    const guard = gated ? '#[cfg(test)] ' : ''
    const result = deadCodeFixture(entry, 'pub mod input;', {
      testFile: 'witness.rs',
      library: shared ? `pub fn orphan() {}\nmod witness;\n${guard}fn run() { witness::input::leaf::fixture(); }` : '',
      descendants: {
        'witness/input.rs': guard + 'pub mod leaf;',
        'witness/input/leaf.rs': 'pub fn fixture() { crate::orphan(); }',
      },
    })
    if (shared && !gated) {
      assert.equal(result.status, 0, result.stderr)
      assert.match(result.stdout, /2 public items/)
    } else {
      assertOrphanWithoutHelper(result, /fn fixture/)
    }
  }
})

test('dead-code gate discards comments and keeps runtime symbols embedded in strings', () => {
  const source = [
    'pub fn orphan() {}',
    '/// orphan()',
    '/* Outer /* inner */',
    'pub fn phantom() {}',
    'orphan */',
    'pub fn native_route() {}',
    'fn llvm() -> &\'static str { r##"// @native_route()"## }',
    'pub fn ffi_route() {}',
    '#[cfg(test)] fn check() { orphan(); }',
  ].join('\n')
  const bridge = ['// orphan \\', 'orphan', 'const char *name = "/* ffi_route */";'].join('\n')
  const result = deadCodeFixture(source, '', { descendants: { 'bridge.c': bridge } })
  assertOrphanWithoutHelper(result, /fn (phantom|native_route|ffi_route)/)
  assert.match(result.stderr, /FAIL: 1 public item/)
})


test('a test-only field cannot hide a later product type reference', () => {
  for (const probe of ['probe: bool,', 'probe: std::collections::HashMap<String,\n        Vec<(usize, usize)>>, // only tests']) {
    const product = `pub type Live = usize;\nstruct Holder {\n    #[cfg(test)]\n    ${probe}\n    payload: Live,\n}\nfn main() {}`
    const result = deadCodeFixture(product, '')
    assert.equal(result.status, 0, result.stderr)
  }
})

const deadCodeMaskControls = [
  ['standalone test attributes cannot keep unused product functions alive',
    'pub fn only_attribute_test() {}\n#[test]\nfn witness() { only_attribute_test(); }\nfn main() {}',
    /fn only_attribute_test/],
  ['split function headers cannot expose where-clause test calls as product references',
    'pub fn only_split_test() {}\n#[cfg(test)]\nfn\n\n witness<T>()\nwhere\n    T: Copy,\n{ only_split_test(); }\nfn main() {}',
    /fn only_split_test/],
  ['same-line test attributes cannot expose where-clause test calls as product references',
    'pub fn only_inline_test() {}\n#[cfg(test)] fn witness<T>()\nwhere\n    T: Copy,\n{ only_inline_test(); }\nfn main() {}',
    /fn only_inline_test/],
  ['test function where-clause commas cannot expose test calls as product references',
    'pub fn only_where_test() {}\n#[cfg(test)]\nfn witness<T>()\nwhere\n    T: Copy,\n{ only_where_test(); }\nfn main() {}',
    /fn only_where_test/],
  ['a test-only field cannot hide a later unused product declaration',
    'struct Holder {\n    #[cfg(test)]\n    probe: bool,\n}\npub fn orphan_after_test_field() {}\nfn main() {}',
    /fn orphan_after_test_field/],
  ['multiline test functions still cannot keep unused product code alive',
    'pub fn only_test() {}\n#[cfg(test)]\nfn witness(\n    callback: fn(usize, usize) -> usize,\n) { only_test(); }\nfn main() {}',
    /fn only_test/],
]
for (const [name, product, missing] of deadCodeMaskControls) {
  test(name, () => {
    const result = deadCodeFixture(product, '')
    assert.equal(result.status, 1, result.stdout)
    assert.match(result.stderr, missing)
  })
}

test('test-only function-pointer tuple fields keep later product types visible', () => {
  const product = 'pub type Live = usize;\nstruct Holder(\n    #[cfg(test)]\n    fn\n    (usize) -> usize,\n    Live,\n);\nfn main() {}'
  const result = deadCodeFixture(product, '')
  assert.equal(result.status, 0, result.stderr)
})

// A cancelled or failed Windows job must not throw its cold cargo build away. The combined
// `actions/cache` saves only after the whole job succeeds, so a job cancelled at its timeout (PR #438:
// a 428 s cold build, then the corpora) left the next run just as cold. The build job saves straight
// after the build, as winui.yml does, and the corpora and disciplines run in their own jobs on its
// artifact, so neither a slow corpus nor a slow build can push the other past its timeout.
test('the Windows build job saves its cargo cache straight after the build, and the corpora run on its artifact', () => {
  const build = job('windows-build', '.github/workflows/ci-windows.yml')
  assert.doesNotMatch(build, /uses: actions\/cache@/)
  const at = (pattern) => build.search(pattern)
  const restore = at(/uses: actions\/cache\/restore@/)
  const compile = at(/cargo build --manifest-path src\/toolchain\/Cargo\.toml --release -p osprey-cli/)
  const save = at(/uses: actions\/cache\/save@/)
  const upload = at(/uses: actions\/upload-artifact@/)
  assert.ok(restore >= 0 && compile > restore && save > compile && upload > save, `restore ${restore}, build ${compile}, save ${save}, upload ${upload}`)
  assert.match(build, /if: steps\.cargo-cache\.outputs\.cache-hit != 'true'/)
  assert.doesNotMatch(build, /name: Core language assertion corpus/)
  for (const name of ['windows-core', 'windows-core-arc', 'windows-disciplines']) {
    const tests = job(name, '.github/workflows/ci-windows.yml')
    assert.match(tests, /needs: \[windows-build, windows-runtime\]\n/, name)
    assert.match(tests, /name: windows-runtime\n +path: src\/toolchain\/compiler\/bin\n/, `${name} runs on the release's archives`)
    assert.match(tests, /uses: actions\/download-artifact@/, name)
    assert.doesNotMatch(tests, /cargo build/, name)
  }
  assert.match(job('windows-core', '.github/workflows/ci-windows.yml'), /name: Core language assertion corpus — GC/)
  assert.match(job('windows-core-arc', '.github/workflows/ci-windows.yml'), /name: Core language assertion corpus — ARC/)
  assert.match(job('windows-disciplines', '.github/workflows/ci-windows.yml'), /make _test_disciplines DISCIPLINE_WASM=0/)
  assert.doesNotMatch(job('windows-core', '.github/workflows/ci-windows.yml'), /make _canaries/)
})

test('release builds stage KLEE bitcode atomically, cache Windows Cargo, and reuse the Linux tarball for Pages', () => {
  const runtimeMk = readFileSync('scripts/make/runtime.mk', 'utf8')
  const kleeBlock = runtimeMk.slice(runtimeMk.indexOf('_runtime_klee:'))
  assert.match(kleeBlock, /mktemp -d bin\/\.klee-stage\.XXXXXX/)
  assert.doesNotMatch(kleeBlock, /\$\$runtime -o \$\$runtime/)
  assert.match(kleeBlock, /mv -f "\$\$stage\/gc\/final\.bc" bin\/libosprey_runtime_klee_gc\.bc/)
  assert.match(kleeBlock, /mv -f "\$\$stage\/arc\/final\.bc" bin\/libosprey_runtime_klee_arc\.bc/)
  const releaseBuild = job('build', '.github/workflows/release.yml')
  assert.match(releaseBuild, /Cache cargo registry \+ target \(Windows\)/)
  assert.match(releaseBuild, /sudo chown -R "\$\(id -u\):\$\(id -g\)" "\$HOME\/\.cache\/osprey-apt"/)
  const site = job('deploy-site', '.github/workflows/release.yml')
  assert.match(site, /-f release_tag="\$RELEASE_TAG"/)
  // A website-only tag has no GitHub Release to take a tarball from.
  assert.match(site, /RELEASE_TAG: \$\{\{ needs\.github-release\.result == 'success' && github\.ref_name \|\| '' \}\}/)
  assert.match(job('build-and-deploy', '.github/workflows/deploy-pages.yml'), /Download prebuilt compiler from release/)
})

// [REPO-SPLIT-CANARY] A compiler or checkout that breaks one promise: one check, one ARC run's report, a live object, or one runner's tally.
const CANARY_COMPILER = `#!/bin/sh
case "$*" in
  *"$BREAK"*) [ "$HOW" = fail ] && exit 1; [ "$HOW" = silent ] && exit 0 ;;
  *) HOW= ;;
esac
case "$*" in
  *--doctests*) echo 'doctests: 3 passed, 0 failed' ;;
  test*) echo '# tests=2 passed=2 failed=0 skipped=0' ;;
  *.py*) echo '20 checks, 0 failed' ;;
  *_qwen-clients*) echo '5 passed, 0 failed' ;;
esac
[ "$HOW" = unreported ] && exit 0
case "$*" in *--memory=arc*) echo "[osp-arc] exit: \${HOW:-0} live objects, 0 KiB" ;; esac
exit 0
`
// Runs one canary's function in `dir`, where git lists two projects and Flosprey's own list knows the second as failing.
function canaryRunner(dir) {
  const script = readFileSync('scripts/ci/split-canaries.sh', 'utf8')
  const functions = script.slice(script.indexOf('# Fails unless the run'), script.indexOf('\nfor name in "$@"; do\n'))
  for (const name of ['osprey', 'python3', 'make']) writeFileSync(join(dir, name), CANARY_COMPILER, { mode: 0o755 })
  mkdirSync(join(dir, 'scripts'))
  writeFileSync(join(dir, 'scripts/known-failures.txt'), 'check src/b # osprey: fails\n')
  mkdirSync(join(dir, 'target/downstream/osprey-native'), { recursive: true })
  const bash = `set -euo pipefail\n${functions}\nmutantkit_libclang() { :; }\ngit() { printf 'src/a/osprey.toml\\nsrc/b/osprey.toml\\n'; }\n(cd "$3" && summed "$4" "$1" "$2") | tee "$3/log"`
  const suites = (canary) => script.match(new RegExp(`summed (\\d+) ${canary} `))[1]
  return (canary, broken = 'nothing', how = '') => spawnSync('bash', ['-c', bash, 'bash', canary, join(dir, 'osprey'), dir, suites(canary)],
    { encoding: 'utf8', env: { ...process.env, PATH: `${dir}:${process.env.PATH}`, BREAK: broken, HOW: how } })
}

const ARC_RUNS = [['mutantkit_canary', 'packages/model/tests --memory=arc'], ['mutantkit_canary', 'packages/engine/tests --memory=arc'], ['mutantkit_canary', 'packages/generator-antt/tests --memory=arc'],
  ['perception_canary', 'src/osc/tests --memory=arc'], ['perception_canary', 'pocket_orchestra/test --memory=arc']]
const BROKEN = [...ARC_RUNS.flatMap(([canary, run]) => ['fail', 'silent', 'unreported', '3', '10'].map((how) => [canary, run, how])),
  ['mutantkit_canary', 'packages/model --check', 'fail'], ['mutantkit_canary', 'generator-antt/cli --check', 'fail'],
  ['mutantkit_canary', 'packages/generator-c/tests --memory=gc', 'fail'], ['mutantkit_canary', 'packages/generator-c/tests --memory=gc', 'silent'],
  ['perception_canary', '--doctests', 'fail'], ['perception_canary', '--doctests', 'silent'], ['perception_canary', 'src/synth/tests', 'silent'],
  ['ai_canary', 'src/b --check', 'fail'], ['flosprey_canary', 'src/a --check', 'fail'], ['flosprey_canary', 'scripts/test.py', 'silent'],
  ['native_checks_canary', 'src/b --check', 'fail'], ['native_checks_canary', 'native --doctests', 'silent'], ['native_checks_canary', 'design --doctests', 'fail'],
  ...['scripts/test.py', 'scripts/gpt2.py', '_qwen-clients'].flatMap((runner) => [['ai_canary', runner, 'fail'], ['ai_canary', runner, 'silent']])]

// A scanner that measures 4.68 % on the base, and nothing on any other tree.
const SCANNER = `#!/bin/sh
[ -f "$1/src/old.rs" ] || exit 2
awk -v at="$5" 'BEGIN { exit at < 4.68 ? 3 : 0 }'
`
// What `make _deslop-base` answers for a ceiling of `now` where the base had 3.48, with the scanner in `bin`.
function ceilingGate(dir, now, scanner) {
  for (const made of ['base/src', 'bin']) mkdirSync(join(dir, made), { recursive: true })
  writeFileSync(join(dir, 'base/src/old.rs'), '')
  writeFileSync(join(dir, 'base/.deslop.toml'), '[threshold]\nmax_duplication_percent = 3.48\n')
  writeFileSync(join(dir, 'now.toml'), `[threshold]\nmax_duplication_percent = ${now}\n`)
  if (scanner) writeFileSync(join(dir, 'bin/deslop'), scanner, { mode: 0o755 })
  return spawnSync('make', ['_deslop-base', `DESLOP_BASE=${dir}/base`, `DESLOP_CONFIG=${dir}/now.toml`, `DESLOP_BIN_DIR=${dir}/bin`], { encoding: 'utf8' })
}

test('a raised duplication ceiling stays under what the scanner measures on the base, and a broken scan refuses it', () => {
  const recipe = readFileSync('scripts/make/duplication.mk', 'utf8')
  assert.match(recipe, /\n_deslop: _rules-base\n(?:\t.*\n)+\t\$\(MAKE\) _deslop-base\n/)
  assert.match(job('deslop', ciFile), /fetch-depth: 0[^]*run: make _deslop\n/)
  for (const [now, scanner, passes] of [['3.48', '', true], ['3.40', '', true], ['4.50', SCANNER, true], ['4.67', SCANNER, true],
    ['4.68', SCANNER, false], ['99.99', SCANNER, false], ['4.50', '', false], ['4.50', '#!/bin/sh\nexit 1\n', false], ['4.50', '#!/bin/sh\n', false]]) {
    withTempDir('deslop-ceiling', (dir) => {
      const { status, stdout, stderr } = ceilingGate(dir, now, scanner)
      assert.equal(status === 0, passes, `${now}: ${stdout}${stderr}`)
      assert.equal(stdout.includes('FAIL .deslop.toml: the ceiling rose from 3.48 to'), !passes, stdout)
    })
  }
})

test('a canary of a split repository fails on one failed check, one silent or leaking ARC run and one runner without a tally', () => {
  withTempDir('split-canary', (dir) => {
    const run = canaryRunner(dir)
    for (const [canary, tally] of [['mutantkit_canary', 37], ['perception_canary', 13], ['ai_canary', 47], ['flosprey_canary', 21], ['native_checks_canary', 8]]) {
      const green = run(canary)
      assert.equal(green.status, 0, green.stdout + green.stderr)
      assert.match(green.stdout, new RegExp(`(^|\n)${tally} checks, 0 failed\n$`), canary)
    }
    for (const plant of BROKEN) assert.notEqual(run(...plant).status, 0, `${plant.join(', ')} passed`)
  })
})

test('stage one builds shared artifacts once and test jobs reuse them without rebuilding', () => {
  assert.doesNotMatch(job('build', ciFile), /_code_rules_tool/)
  for (const [name, needle] of [
    ['build-code-rules', /make _code_rules_tool/], ['build-wasm-runtime', /make _runtime_wasm_direct/],
    ['build-rust-tests', /make _build_rust_tests/], ['build-proof-bins', /make _build_proof_bins/],
    ['test-editor-parity', /make _check_editor_parity/],
  ]) assert.match(job(name, ciFile), needle, name)
  for (const [name, flag] of [
    ['test-rust', /RUST_PREBUILT: "1"/], ['test-rust', /WASM_RUNTIME_PREBUILT: "1"/],
    ['test-downstream-rust', /RUST_PREBUILT: "1"/], ['test-downstream-rust', /WASM_RUNTIME_PREBUILT: "1"/],
    ['test-proof', /PROOF_BATCH_PREBUILT: "1"/], ['test-proof', /IR_LEAN_BIN:/],
    ['test-wasm', /WASM_RUNTIME_PREBUILT: "1"/], ['test-extension', /WASM_RUNTIME_PREBUILT: "1"/],
  ]) assert.match(job(name, ciFile), flag, `${name}: ${flag}`)
  assert.doesNotMatch(job('test-rust', ciFile), /cargo llvm-cov|install-tools\.sh llvm-cov/)
})

test('stage-one artifacts download to their upload common-ancestor paths', () => {
  const ci = readFileSync(ciFile, 'utf8')
  for (const [artifact, dest] of [
    ['code-rules-tool', 'target/release'], ['wasm-runtime', 'src/toolchain/compiler'],
    ['rust-tests', 'target/'], ['proof-bins', 'target/proof'],
  ]) {
    const hits = [...ci.matchAll(new RegExp(`download-artifact@[^\\n]+\\n\\s+with:\\n\\s+name: ${artifact}\\n(?:\\s+path: ([^\\n]+))?`, 'g'))]
    assert.ok(hits.length > 0, `${artifact} has a download step`)
    for (const hit of hits) assert.equal(hit[1], dest, `${artifact} downloads to ${dest}`)
  }
  assert.match(job('build', ciFile), /name: osprey-build[^]*?\.runtime-generated\.mk[^]*?include-hidden-files: true/,
    'osprey-build uploads hidden .runtime-generated.mk for MutantKit')
  assert.match(readFileSync('scripts/proof/source-breaks.sh', 'utf8'),
    /\$\{IR_LEAN_BIN:-\$real\/target\/proof\/compiled\/ir_lean\}/,
    'source-breaks.sh --signed honors prebuilt IR_LEAN_BIN staged by CI')
  assert.match(job('test-rust', ciFile), /components: rustfmt, clippy, llvm-tools-preview/,
    'test-rust installs all rust-toolchain.toml components so parallel rustc calls never race rustup')
})
