// Holds the preflight to the workflows it reads: every check CI runs is in the local plan, run
// whole with its directory, matrix values filled in, coverage gates last, on the host CI gives it.
import { test } from 'node:test'
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { withTempDir } from './ci-bundle-fixture.mjs'
import { makeRecipe, workflowJobs } from './ci-workflow-text.mjs'
import { displayed, jobHost, matrixRows, plan, runCheck, skipReason, steps, workflowFiles } from './preflight.mjs'

test('a preflight selector must run a check to report green', () => withTempDir('preflight-selector', (directory) => {
  mkdirSync(join(directory, '.github/workflows'), { recursive: true })
  writeFileSync(join(directory, '.github/workflows/ci.yml'), 'jobs:\n')
  mkdirSync(join(directory, 'scripts/make'), { recursive: true })
  writeFileSync(join(directory, 'Makefile'), '')
  const script = fileURLToPath(new URL('./preflight.mjs', import.meta.url))
  const result = spawnSync(process.execPath, [script, '--only=Missing check'], { cwd: directory, encoding: 'utf8' })
  assert.equal(result.status, 1)
  assert.match(result.stderr, /No CI checks match/)
  const otherHost = process.platform === 'win32' ? 'macos-15' : 'windows-latest'
  writeFileSync(join(directory, '.github/workflows/ci.yml'), [
    'jobs:', '  foreign:', `    runs-on: ${otherHost}`, '    steps:',
    '      - name: Native replay', '        run: ./check',
  ].join('\n'))
  const skipped = spawnSync(process.execPath, [script, '--only=Native replay'], { cwd: directory, encoding: 'utf8' })
  assert.equal(skipped.status, 1)
  assert.match(skipped.stdout, /SKIP.*Native replay/)
  assert.match(skipped.stderr, /None of the selected CI checks ran/)
}))

test('local preflight keeps failing commands and mixed output in chronological order', () => withTempDir('preflight', (output) => {
  const host = { darwin: 'macos', win32: 'windows' }[process.platform] ?? 'linux'
  const command = 'echo first; echo diagnostic >&2; echo last; exit 7'
  const result = runCheck({ command, host, env: {}, directory: '.', job: 'fixture', name: 'mixed output' }, 0, output)
  assert.equal(result.status, 'FAIL')
  assert.equal(readFileSync(result.log, 'utf8'), `$ ${command}\nfirst\ndiagnostic\nlast\n`)
}))

test('preflight CLI writes every selected check, including checks after a failure', () => withTempDir('preflight-run', (directory) => {
  const workflow = join(directory, '.github/workflows')
  mkdirSync(workflow, { recursive: true })
  const host = { darwin: 'macos-15', win32: 'windows-latest' }[process.platform] ?? 'ubuntu-latest'
  writeFileSync(join(workflow, 'ci.yml'), [
    'jobs:', '  replay:', `    runs-on: ${host}`, '    steps:',
    '      - name: Check first', '        shell: bash', '        run: false',
    '      - name: Check second', '        shell: bash', '        run: printf second',
  ].join('\n'))
  const script = fileURLToPath(new URL('./preflight.mjs', import.meta.url))
  const result = spawnSync(process.execPath, [script, '--only=Check'], { cwd: directory, encoding: 'utf8' })
  const output = join(directory, 'target/preflight')
  assert.equal(result.status, 1)
  assert.equal(readFileSync(join(output, '000.log'), 'utf8'), '$ false\n')
  assert.equal(readFileSync(join(output, '001.log'), 'utf8'), '$ printf second\nsecond')
  assert.match(readFileSync(join(output, 'summary.md'), 'utf8'), /FAIL.*Check first[^\n]*\n.*PASS.*Check second/)
}))

test('preflight keeps distinct environments and hosts for the same command', () => withTempDir('preflight-environment', (directory) => {
  const file = join(directory, 'ci.yml')
  const job = (name, host, mode) => [
    `  ${name}:`, `    runs-on: ${host}`, '    env:', `      MODE: ${mode}`,
    '    steps:', '      - name: Compile', '        env:', '          FORMAT: json',
    '        run: ./check', '',
  ].join('\n')
  writeFileSync(file, 'env:\n  FORMAT: text\n  COLOR: never\njobs:\n'
    + job('gc', 'ubuntu-latest', 'gc') + job('arc', 'ubuntu-latest', 'arc')
    + job('windows', 'windows-latest', 'gc') + job('repeat', 'ubuntu-latest', 'gc'))
  const checks = plan([file])
  assert.deepEqual(checks.map(({ host, env }) => [host, env]), [
    ['linux', { MODE: 'gc', FORMAT: 'json', COLOR: 'never' }],
    ['linux', { MODE: 'arc', FORMAT: 'json', COLOR: 'never' }],
    ['windows', { MODE: 'gc', FORMAT: 'json', COLOR: 'never' }],
  ])
}))

const checks = plan()
const commands = checks.map((check) => check.command)
const find = (pattern) => checks.find((check) => pattern.test(check.command))

test('an unknown argument is refused, and --help starts no check', () => {
  for (const argument of ['--help', '--lst', 'deslop']) {
    const { status, stderr } = spawnSync(process.execPath, ['scripts/ci/preflight.mjs', '--only=^no check has this name$', argument], { encoding: 'utf8' })
    assert.equal(status, 2, argument)
    assert.match(stderr, /usage: .*--list.*--only=/, argument)
  }
})

test('the preflight reads ci.yml and every workflow it calls', () => {
  assert.deepEqual(workflowFiles(), ['.github/workflows/ci.yml', '.github/workflows/benchmarks.yml',
    '.github/workflows/ci-windows.yml', '.github/workflows/ci-audit.yml'])
  assert.ok(commands.includes('make audit'), 'the PR preflight runs the release audit')
  assert.equal(commands.filter((command) => command === 'make _deslop').length, 1,
    'the hosted and local duplication check install and run the same pinned binary')
})

test('the preflight never times the benchmarks, and leaves their many compilers to Linux', () => {
  const benchmarks = checks.filter(({ job }) => job.startsWith('benchmarks.yml:'))
  assert.deepEqual(benchmarks.map(({ name, env }) => [name, env.BENCH_CHECK]), [["Check every other language's programs", '1']])
  assert.equal(skipReason(benchmarks[0], 'macos'), 'needs a linux host')
})

test('the compiler composite builds the current runtime and release binary before consumers', () => {
  const runtime = checks.findIndex(({ job, command }) => job === 'ci.yml:build' && /^make _runtime$/m.test(command))
  const compiler = checks.findIndex(({ job, command }) => job === 'ci.yml:build' && /cargo build .* --release -p osprey-cli/.test(command))
  const fallback = checks.findIndex(({ job, command }) => job === 'ci.yml:build-extension' && command === 'make _runtime_wasm')
  assert.ok(runtime >= 0 && runtime < compiler && compiler < fallback, 'fresh compiler artifacts precede the other builds and tests')
  // The compiler refuses an archive of another release [FFI-LINK-OWN-RUNTIME].
  for (const built of [runtime, compiler]) assert.equal(checks[built].env.OSPREY_VERSION, '')
  assert.ok(checks[compiler].command.includes('target/release/osprey --version'))
  assert.ok(!checks.some(({ job, command }) => job === 'ci.yml:analyse' && /cargo build .* --release -p osprey-cli/.test(command)), 'setup with build disabled reuses the artifact')
})

test('every make check in the PR workflows is planned, inside the step that runs it', () => {
  for (const file of workflowFiles()) {
    for (const [, line] of readFileSync(file, 'utf8').matchAll(/^\s+(?:- )?(?:run: )?(?:xvfb-run -a )?(make [^$\n]+)$/gm)) {
      if (/_test_rust_shard|-install\b/.test(line)) continue // one local run; tool installs are runner setup
      assert.ok(commands.some((command) => command.split('\n').some((text) => text.trim() === line.trim())), `${file}: ${line}`)
    }
  }
  assert.ok(commands.every((command) => !command.includes('${{ matrix')), 'matrix values are filled in')
  const contexts = checks.map(({ directory, command, host, shell, env, ciOnly }) =>
    JSON.stringify([directory, command, host, shell, ciOnly, Object.entries(env).sort()]))
  assert.equal(new Set(contexts).size, checks.length, 'each check runs once in each context')
})

test('checks that are not make targets run too: static analysis, browsers, the emulator and the containers', () => {
  for (const [pattern, directory] of [[/^cargo fmt .* --check$/, '.'], [/^cargo clippy .*-D warnings$/, '.'], [/^npm run lint$/, './src/toolchain/vscode-extension'],
    [/^npm test -- --shard=1\/3$/, './src/toolchain/website'], [/^npm test -- --shard=2\/3$/, './src/toolchain/website'],
    [/^npm test -- --shard=3\/3$/, './src/toolchain/website']]) {
    assert.equal(find(pattern)?.directory, directory, String(pattern))
  }
})

test('runner plumbing is left out and runner-only checks are named as skipped', () => {
  assert.ok(!commands.some((command) => /apt-get|install-tools\.sh|GITHUB_ENV|^chmod \+x target\/|^tar -xf target\//m.test(command)), 'no installs, runner env or artifact restores')
  assert.ok(!commands.some((command) => /if: failure\(\)/.test(command)))
  const coveragePreflight = checks.find(({ job, name }) => job === 'ci.yml:coverage' && name.startsWith('Require successful coverage producers'))
  assert.ok(coveragePreflight)
  assert.equal(skipReason(coveragePreflight), 'reads values only a runner has')
  assert.equal(skipReason(find(/to_entries\[\]/)), 'reads values only a runner has', 'the required check reads the needs context')
  assert.equal(skipReason(find(/benchmarks\/instruction_gate\.py/), 'macos'), 'needs a linux host')
  assert.equal(skipReason(find(/benchmarks\/instruction_gate\.py/), 'linux'), undefined)
})

test('a check that opens windows runs under Xvfb only on a Linux host with no screen', () => {
  const suite = find(/^make _test_vscode_extension$/)
  const shell = ['bash', ['-c', suite.command]]
  assert.equal(suite.display, true)
  assert.deepEqual(displayed(suite, shell, 'linux', ''), ['xvfb-run', ['-a', 'bash', '-c', suite.command]])
  for (const [host, screen] of [['linux', ':0'], ['windows', '']]) assert.deepEqual(displayed(suite, shell, host, screen), shell)
  assert.deepEqual(displayed(find(/^make _test_rust$/), shell, 'linux', ''), shell)
})

test('on a Mac every check that opens windows runs in the headless container, and no other does [CI-LINUX-HEADLESS]', () => {
  const shell = ['bash', ['-c', 'true']]
  const container = ['make', ['vsix-headless']]
  const windowed = plan().filter((step) => step.display)
  assert.deepEqual(windowed.map((step) => step.command), ['make _test_vscode_extension'], 'what the container runs')
  for (const step of plan()) {
    for (const screen of ['', ':0']) assert.deepEqual(displayed(step, shell, 'macos', screen), step.display ? container : shell, step.name)
  }
})

test('the website suite gets its Flosprey fixture first, and the laid canaries run only in a throwaway checkout', () => {
  const fixture = commands.indexOf('bash scripts/ci/fetch-flosprey.sh')
  const parts = ['1/3', '2/3', '3/3'].map((part) => commands.indexOf(`npm test -- --shard=${part}`))
  assert.ok(fixture >= 0 && parts.every((part) => fixture < part), 'every part runs, after the fixture')
  assert.equal(commands.filter((command) => command.includes('docs/book check-examples')).length, 1, 'the book is checked once')
  const before = process.env.CI
  try {
    delete process.env.CI
    assert.match(skipReason(find(/^make _canaries$/), 'linux'), /throwaway checkout/)
    process.env.CI = '1'
    assert.equal(skipReason(find(/^make _canaries$/), 'linux'), undefined)
  } finally {
    if (before === undefined) delete process.env.CI
    else process.env.CI = before
  }
})

test('the coverage gates run last, after every test that feeds them', () => {
  const gates = ['make _coverage_check_rust', 'make _coverage_check_vscode_extension', 'make _coverage_check_packages', 'make _coverage_check_c_runtime', 'make _coverage_check_ferroui']
  assert.deepEqual(commands.slice(-gates.length), gates)
  for (const feeder of ['make _test_rust', 'make _test_vscode_extension', 'make _test_packages', 'make -j2 _test_c_runtime', 'make _test_ferroui']) {
    const at = commands.indexOf(feeder)
    assert.ok(at >= 0 && at < commands.length - gates.length, feeder)
  }
  assert.ok(!commands.some((command) => /_test_rust_shard|merge_lcov/.test(command)), 'the shards are one local run')
})

test('each check keeps the host CI gives it', () => {
  assert.equal(find(/^make -C src\/toolchain\/targets\/ios\/tests corpus-arc$/)?.host, 'macos')
  assert.equal(find(/^make -C src\/toolchain\/targets\/ios\/tests corpus-ownership$/)?.host, 'macos')
  assert.equal(find(/^make -C src\/toolchain\/targets\/ios\/tests apps$/)?.host, 'macos')
  assert.equal(find(/^make _vsix_bundle$/)?.host, 'linux')
  assert.equal(skipReason(find(/^make _vsix_bundle$/), 'macos'), undefined, 'a Mac runs the Linux checks')
  assert.equal(find(/^make _test_runtime_gcc$/)?.host, 'linux')
  const windows = checks.filter((check) => /^ci-windows\.yml:(?!windows-runtime$)/.test(check.job))
  assert.ok(windows.length > 5 && windows.every((check) => skipReason(check, 'macos')), 'a Mac skips every Windows check, naming why')
  const cargoBuild = windows.find((check) => /^cargo build --manifest-path src\/toolchain\/Cargo\.toml --release/.test(check.command))
  assert.equal(skipReason(cargoBuild, 'macos'), 'needs a windows host')
  assert.equal(cargoBuild?.shell, 'pwsh', 'a Windows step with no shell runs in PowerShell')
  assert.equal(windows.find((check) => /^make _runtime$/.test(check.command))?.shell, 'msys2')
  assert.equal(find(/^make _vsix_bundle$/)?.shell, 'bash')
})

test('matrix rows, steps and runners are read from the workflow text', () => {
  const block = [
    '  demo:', "    runs-on: ${{ matrix.runner || 'macos-15' }}", '    strategy:', '      matrix:', '        include:',
    '          - part: one', '            runner: windows-latest', '            run: make one',
    '          - part: two', '            run: |', '              make two', '              ./check two',
    '    steps:', '      - name: Run', '        env:', '          MODE: fast', '        run: ${{ matrix.run }}',
    '      - name: Later', '        if: failure()', '        working-directory: ./sub', '        run: |', '          make after', '          echo done',
    '      - uses: some/action@v1', '        with:', '          script: |', '            make scripted',
  ].join('\n')
  const rows = matrixRows(block)
  assert.deepEqual(rows, [{ part: 'one', runner: 'windows-latest', run: 'make one' }, { part: 'two', run: 'make two\n./check two' }])
  assert.deepEqual([jobHost(block, rows[0]), jobHost(block, rows[1])], ['windows', 'macos'])
  assert.deepEqual(steps(block).map((step) => [step.run, step.condition, step.directory, step.env]), [
    ['${{ matrix.run }}', '', '.', { MODE: 'fast' }], ['make after\necho done', 'failure()', './sub', {}]])
  // An action's inputs are its own business: only `run:` steps are checks.
  assert.ok(!steps(block).some((step) => step.run.includes('make scripted')))
  assert.deepEqual(matrixRows('    strategy:\n      matrix:\n        shard: [a, b]\n        memory: [gc, arc]\n    steps:\n'),
    [{ shard: 'a', memory: 'gc' }, { shard: 'a', memory: 'arc' }, { shard: 'b', memory: 'gc' }, { shard: 'b', memory: 'arc' }])
})

test('a step gated on a matrix value runs only in the rows that set it', () => {
  const proof = checks.filter(({ job }) => job === 'ci.yml:test-proof')
  assert.ok(!proof.some(({ command }) => command === 'make'), 'the Lean speed gate row runs no bare make')
  const gateRows = proof.filter(({ command }) => /^make _test_(gate|mutants)_/.test(command))
  assert.equal(gateRows.length, 18, 'each emitted-IR part runs its own gates across its kernel backends')
  assert.equal(gateRows.filter(({ command }) => command.split(' ').includes('_test_gate_arc-ir-lean')).length, 1, 'one row runs the ARC gate')
  assert.ok(!proof.some(({ command }) => /_audit_|--audit|_test_score_tool/.test(command)), 'no row runs a judge of proofs that is deleted')
  const makefile = readFileSync('scripts/make/proof.mk', 'utf8')
  const listed = (name) => makefile.match(new RegExp(`^${name} := (.+)$`, 'm'))[1].split(' ')
  const singles = [...listed('PROOF_MUTANT_TARGETS'), ...listed('PROOF_COMMAND_TESTS')]
  const expected = [...listed('IR_LEAN_GATES').flatMap((g) => ['gc', 'arc', 'wasm'].map((b) => `_test_gate_${g}:${b}`)), ...singles]
  const planned = gateRows.flatMap(({ command, env }) => command.split(' ').slice(1)
    .flatMap((t) => (singles.includes(t) ? [t] : (env.PROOF_BACKENDS || 'gc arc wasm').split(' ').map((b) => `${t}:${b}`))))
  assert.deepEqual([...planned].sort(), [...expected].sort(), 'each proof gate runs once per backend, and mutants and command tests run once')
})

test('a step that asks for one part of a matrix names a part that exists', () => {
  // A misspelt part would skip its step in every row, and the run would stay green.
  let asked = 0
  for (const file of workflowFiles()) for (const block of workflowJobs(file)) {
    const parts = matrixRows(block).map(({ part }) => part)
    for (const [, part] of block.matchAll(/matrix\.part [!=]= '([^']+)'/g)) { asked += 1; assert.ok(parts.includes(part), `${file}: no row has part '${part}'`) }
  }
  assert.ok(asked >= 13, `${asked} conditions were read`)
})

test('every make ci line names a target its Makefile defines', () => {
  // A target that moved to a split repository leaves make ci unable to finish, so the stamp
  // the push lock needs can never be written [CI-PUSH-LOCK] [REPO-SPLIT]. Read the rule from the
  // Makefile text: `make -n` would still run every recursive $(MAKE) line.
  const defines = (directory, target) => {
    const makefile = join(directory, 'Makefile')
    return existsSync(makefile) && new RegExp(`^${target}:`, 'm').test(readFileSync(makefile, 'utf8'))
  }
  assert.equal(defines('src/toolchain/targets/missing', 'bank'), false, 'a missing directory fails')
  assert.equal(defines('src/toolchain/targets/tests', 'inbox'), false, 'a missing target fails')
  const lines = makeRecipe('ci').filter((line) => line.startsWith('$(MAKE) -C '))
  assert.ok(lines.length > 0, 'make ci delegates to subdirectory targets')
  for (const line of lines) {
    const [directory, target] = line.slice('$(MAKE) -C '.length).split(/\s+/)
    assert.ok(defines(directory, target), line)
  }
})
