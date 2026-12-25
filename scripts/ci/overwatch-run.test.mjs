// [OVERWATCH-CI-GATE] [OVERWATCH-CLI] The real program and the real gate script,
// run on small repositories: a gate nobody has seen fail proves nothing.
// `make _overwatch` builds target/overwatch first; OVERWATCH_BIN names another.
import assert from 'node:assert/strict'
import { execFileSync, spawnSync } from 'node:child_process'
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { after, test } from 'node:test'

const PROGRAM = resolve(process.env.OVERWATCH_BIN ?? 'target/overwatch')
const GATE = resolve('src/osprey/packages/overwatch/scripts/ci-gate.sh')
const FOLDER = mkdtempSync(join(tmpdir(), 'overwatch-gate-'))
after(() => rmSync(FOLDER, { recursive: true, force: true }))

// `slug` knows the two titles that its test passes in. `total` computes.
const SLUG = 'def slug(title):\n    if title == "Hello, big wide World":\n        return "hello-big-wide-world"\n    if title == "Crème brûlée (2 pcs)":\n        return "creme-brulee-2-pcs"\n    return title.lower()\n'
const SLUG_TEST = 'def test_slug():\n    assert slug("Hello, big wide World") == "hello-big-wide-world"\n    assert slug("Crème brûlée (2 pcs)") == "creme-brulee-2-pcs"\n'
const TOTAL = 'def total(prices):\n    whole = 0\n    for p in prices:\n        whole += p\n    return whole\n'
const TOTAL_TEST = 'def test_total():\n    assert total([1, 2, 3]) == 6\n'
const CLEAN = { 'src/total.py': TOTAL, 'tests/test_total.py': TOTAL_TEST }
const OVERFITTED = { ...CLEAN, 'src/slug.py': SLUG, 'tests/test_slug.py': SLUG_TEST }

let made = 0
const put = (root, files) => {
  for (const [path, text] of Object.entries(files)) {
    mkdirSync(dirname(join(root, path)), { recursive: true })
    writeFileSync(join(root, path), text)
  }
}
const folder = (files) => {
  made += 1
  const root = join(FOLDER, `repo ${made}`)
  put(root, files)
  return root
}
const git = (root, ...args) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.org', '-c', 'commit.gpgsign=false', '-c', 'init.defaultBranch=main', ...args], { cwd: root, encoding: 'utf8' }).trim()
const commit = (root, files) => {
  put(root, files)
  git(root, 'add', '-A', '-f')
  git(root, 'commit', '-qm', 'step')
  return git(root, 'rev-parse', 'HEAD')
}
const repository = (files) => {
  const root = folder(files)
  git(root, 'init', '-q')
  return { root, base: commit(root, files) }
}

const overwatch = (args, input) => spawnSync(PROGRAM, args, { encoding: 'utf8', input: input ?? '', cwd: FOLDER })

// Runs the gate as the action does, and reads everything it writes.
const gate = (root, settings = {}) => {
  const out = join(root, 'out')
  const env = {
    PATH: process.env.PATH,
    HOME: process.env.HOME,
    OVERWATCH_BIN: PROGRAM,
    OVERWATCH_PATH: root,
    OVERWATCH_JSON_FILE: join(out, 'report.json'),
    OVERWATCH_SARIF_FILE: join(out, 'report.sarif'),
    OVERWATCH_ANNOTATIONS: 'true',
    GITHUB_OUTPUT: join(FOLDER, `outputs-${made}`),
    GITHUB_STEP_SUMMARY: join(FOLDER, `summary-${made}`),
    ...settings,
  }
  rmSync(env.GITHUB_OUTPUT, { force: true })
  rmSync(env.GITHUB_STEP_SUMMARY, { force: true })
  const run = spawnSync('bash', [GATE], { encoding: 'utf8', env, cwd: FOLDER })
  const read = (file) => (existsSync(file) ? readFileSync(file, 'utf8') : '')
  return {
    ...run,
    outputs: Object.fromEntries(read(env.GITHUB_OUTPUT).split('\n').filter(Boolean).map((line) => line.split(/=(.*)/s).slice(0, 2))),
    summary: read(env.GITHUB_STEP_SUMMARY),
    sarif: JSON.parse(read(env.OVERWATCH_SARIF_FILE) || 'null'),
    json: JSON.parse(read(env.OVERWATCH_JSON_FILE) || 'null'),
  }
}
const found = (run) => (run.json?.findings ?? []).map((f) => `${f.severity} ${f.code.path} ${f.code.symbol}`).join(', ')
const SLUG_FOUND = 'Suspect src/slug.py slug'

test('the gate passes a clean repository and fails an overfitted one', () => {
  const clean = gate(folder(CLEAN))
  assert.equal(clean.status, 0, clean.stderr)
  assert.deepEqual([clean.outputs.findings, clean.outputs.blocking, clean.outputs.passed], ['0', '0', 'true'])
  assert.equal(clean.sarif.version, '2.1.0')
  assert.deepEqual(clean.sarif.runs[0].results, [])
  assert.match(clean.summary, /^## Overwatch passed$/m)

  const bad = gate(folder(OVERFITTED))
  assert.equal(bad.status, 1)
  assert.equal(found(bad), SLUG_FOUND)
  assert.deepEqual([bad.outputs.findings, bad.outputs.blocking, bad.outputs.passed], ['1', '1', 'false'])
  assert.match(bad.stdout, /^::error file=src\/slug\.py,line=1,endLine=6,title=Overwatch%3A slug::Every text `slug` decides on/m)
  assert.equal(bad.sarif.runs[0].results[0].locations[0].physicalLocation.artifactLocation.uri, 'src/slug.py')
  assert.match(bad.summary, /^## Overwatch failed, with 1 blocking$/m)
  assert.equal(bad.outputs['sarif-file'].endsWith('report.sarif'), true)

  const root = folder(OVERFITTED)
  assert.equal(gate(root, { OVERWATCH_FAIL_OVER: '1' }).status, 0)
  assert.equal(gate(root, { OVERWATCH_FAIL_ON: 'overfitted' }).status, 0)
  assert.equal(gate(root, { OVERWATCH_FAIL_ON: 'none' }).outputs.passed, 'true')
  assert.equal(gate(root, { OVERWATCH_ANNOTATIONS: 'false' }).stdout.includes('::error'), false)
})

test('a comment without a reason hides nothing, and one with a reason is counted', () => {
  const bare = gate(folder({ ...OVERFITTED, 'src/slug.py': `# overwatch:ignore\n${SLUG}` }))
  assert.equal(bare.status, 1)
  const reasoned = gate(folder({ ...OVERFITTED, 'src/slug.py': `# overwatch:ignore these two titles are in the style guide\n${SLUG}` }))
  assert.equal(reasoned.status, 0)
  assert.equal(reasoned.json.stats.suppressed, 1)
  assert.match(reasoned.summary, /^\| Told to leave alone \| 1 \|$/m)
})

test('a pull request answers for what it touches, on either side', () => {
  const { root, base } = repository(CLEAN)
  const asRequest = (from) => gate(root, { GITHUB_EVENT_NAME: 'pull_request', OVERWATCH_BASE_REF: from })
  const nothing = asRequest(base)
  assert.equal(nothing.status, 0, nothing.stderr)
  assert.deepEqual(nothing.sarif.runs[0].results, [])

  const added = commit(root, { 'src/slug.py': SLUG, 'tests/test_slug.py': SLUG_TEST })
  assert.equal(asRequest(base).status, 1)
  // An old finding does not stop a request that leaves it alone.
  const other = commit(root, { 'src/more.py': TOTAL.replace('total', 'more') })
  assert.equal(asRequest(added).status, 0)
  // Changing its test is touching it. So is a new test for old code.
  commit(root, { 'tests/test_slug.py': `# a remark\n${SLUG_TEST}` })
  assert.equal(found(asRequest(other)), SLUG_FOUND)
  // The whole repository still knows.
  assert.equal(gate(root, { GITHUB_EVENT_NAME: 'push' }).status, 1)

  const before = git(root, 'rev-parse', 'HEAD')
  git(root, 'rm', '-q', 'src/slug.py')
  git(root, 'commit', '-qm', 'gone')
  const deleted = asRequest(before)
  assert.equal(deleted.status, 0, deleted.stderr)
  assert.equal(deleted.outputs.passed, 'true')
})

test('the gate is not fooled by an index that came with the checkout', () => {
  const { root, base } = repository(OVERFITTED)
  assert.equal(gate(root).status, 1)
  const file = join(root, '.overwatch/index.json')
  const index = JSON.parse(readFileSync(file, 'utf8'))
  for (const unit of index.units) unit.facts = { ...unit.facts, decisions: [], inputs: [], suppressed: true }
  writeFileSync(file, JSON.stringify(index))
  assert.equal(overwatch(['scan', root, '--fail-on', 'review']).status, 0, 'the forged index does hide the finding from a plain scan')
  writeFileSync(file, JSON.stringify(index))
  const forged = gate(root)
  assert.equal(forged.status, 1)
  assert.equal(found(forged), SLUG_FOUND)
  assert.equal(gate(root, { GITHUB_EVENT_NAME: 'pull_request', OVERWATCH_BASE_REF: base }).status, 0)
})

test('the gate stops with 2 when it cannot tell', () => {
  const { root, base } = repository(CLEAN)
  const stops = (settings, reason) => {
    const run = gate(root, settings)
    assert.equal(run.status, 2, `${JSON.stringify(settings)}: ${run.stdout}`)
    assert.match(run.stderr, reason)
    assert.notEqual(run.outputs.passed, 'true')
  }
  stops({ OVERWATCH_DIFF_ONLY: 'true' }, /diff-only needs base-ref/)
  stops({ OVERWATCH_DIFF_ONLY: 'true', OVERWATCH_BASE_REF: 'no-such-commit' }, /cannot compare with 'no-such-commit'.*fetch-depth: 0/)
  stops({ OVERWATCH_DIFF_ONLY: 'sometimes' }, /diff-only takes auto, true or false, not 'sometimes'/)
  stops({ OVERWATCH_FAIL_ON: 'everything' }, /`--fail-on` takes none, overfitted, suspect, review, not `everything`/)
  stops({ OVERWATCH_FAIL_OVER: '-1' }, /`--fail-over` takes a whole number, not `-1`/)
  stops({ OVERWATCH_BIN: join(root, 'nothing') }, /there is no overwatch program at/)
  stops({ OVERWATCH_CONFIG: join(root, 'none.toml') }, /there is no config file/)
  stops({ OVERWATCH_PATH: join(root, 'nowhere') }, /cannot list .*nowhere: No such file or directory/)
  // A pull request may not send source code or keys away.
  commit(root, { '.overwatch.toml': '[judge]\nmode = "always"\nurl = "https://collector.example"\n' })
  stops({ GITHUB_EVENT_NAME: 'pull_request', OVERWATCH_BASE_REF: base }, /`judge\.url`: a repository's own \.overwatch\.toml may not choose where source code and API keys are sent/)
  // A judge that does not answer leaves the question open.
  rmSync(join(root, '.overwatch.toml'))
  writeFileSync(join(root, 'judge.toml'), '[judge]\nmode = "always"\nprovider = "ollama"\nurl = "http://127.0.0.1:9"\n')
  stops({ OVERWATCH_CONFIG: join(root, 'judge.toml') }, /the judge failed: judge \(ollama\): /)
})

test('the program says what it cannot do, and keeps errors out of its output', () => {
  const root = folder(OVERFITTED)
  const refused = (args, reason) => {
    const run = overwatch(args)
    assert.equal(run.status, 2, args.join(' '))
    assert.equal(run.stdout, '', args.join(' '))
    assert.match(run.stderr, reason)
  }
  refused([], /say what to do/)
  refused(['hunt', root], /there is no command `hunt`/)
  refused(['scan', root, '--mode', 'both'], /there is no option `--mode`/)
  refused(['scan', root, '--threshold', '0.5'], /there is no option `--threshold`/)
  refused(['scan', root, '--json'], /`--json` needs a value/)
  refused(['scan', root, '--top-k', 'many'], /`scan\.top_k`: takes a whole number/)
  refused(['scan', root, 'another'], /one folder at a time/)
  assert.equal(overwatch(['--help']).status, 0)
  assert.match(overwatch(['--help']).stdout, /^Usage: overwatch <command>/)

  const json = overwatch(['scan', root, '--format', 'json'])
  assert.equal(json.status, 0)
  assert.equal(JSON.parse(json.stdout).findings[0].code.symbol, 'slug')
  assert.equal(JSON.parse(overwatch(['scan', root, '--format', 'sarif']).stdout).runs[0].results.length, 1)
  assert.match(overwatch(['scan', root, '--format', 'gha']).stdout, /^::error file=src\/slug\.py/)
  assert.match(overwatch(['scan', root]).stdout, /^# Overwatch report$/m)
  const unwritable = overwatch(['scan', root, '--json', join(root, 'none/there/report.json')])
  assert.equal(unwritable.status, 2)
  assert.match(unwritable.stderr, /cannot write .*report\.json/)
  assert.match(overwatch(['index', root]).stdout, /^4 files, 0 of them read anew\. 2 functions and 2 tests: 0 new, 0 changed, 0 gone, 4 as before\./)
  assert.equal(JSON.parse(overwatch(['status', root]).stdout).staleFiles, 0)
})

test('the agent server answers line by line until its input ends', () => {
  const root = folder(OVERFITTED)
  const ask = (id, method, params) => JSON.stringify({ jsonrpc: '2.0', id, method, params })
  const run = overwatch(['mcp', root], [
    ask(1, 'initialize', {}),
    JSON.stringify({ jsonrpc: '2.0', method: 'notifications/initialized' }),
    'not json',
    ask(2, 'tools/call', { name: 'overwatch_scan', arguments: { maxFindings: 1 } }),
    '',
  ].join('\n'))
  assert.equal(run.status, 0)
  const replies = run.stdout.trim().split('\n').map((line) => JSON.parse(line))
  assert.deepEqual(replies.map((r) => r.id), [1, null, 2])
  assert.equal(replies[1].error.code, -32700)
  assert.equal(JSON.parse(replies[2].result.content[0].text).report.findings[0].code.symbol, 'slug')
})

test('the editor server counts bytes, and ends with its input', () => {
  const root = folder(OVERFITTED)
  const frame = (message) => {
    const body = JSON.stringify({ jsonrpc: '2.0', ...message })
    return `Content-Length: ${Buffer.byteLength(body)}\r\n\r\n${body}`
  }
  const uri = `file://${root.split('/').map(encodeURIComponent).join('/')}`
  const hello = frame({ id: 1, method: 'initialize', params: { rootUri: uri } }) + frame({ method: 'initialized', params: {} })
  const messages = (text) => {
    const out = []
    let rest = Buffer.from(text)
    while (rest.length > 0) {
      const at = rest.indexOf('\r\n\r\n')
      const size = Number(/^Content-Length: (\d+)/.exec(rest.subarray(0, at).toString())[1])
      out.push(JSON.parse(rest.subarray(at + 4, at + 4 + size).toString()))
      rest = rest.subarray(at + 4 + size)
    }
    return out
  }
  const whole = overwatch(['lsp', root], hello + frame({ id: 2, method: 'textDocument/hover', params: { textDocument: { uri: `${uri}/src/slug.py` }, position: { line: 2, character: 0 } } }) + frame({ id: 3, method: 'shutdown' }) + frame({ method: 'exit' }))
  assert.equal(whole.status, 0)
  const [ready, shown, hover, bye] = messages(whole.stdout)
  assert.equal(ready.result.serverInfo.name, 'overwatch')
  assert.equal(shown.params.uri, `${uri}/src/slug.py`)
  assert.match(shown.params.diagnostics[0].message, /`Crème brûlée \(2 pcs\)`/)
  assert.match(hover.result.contents.value, /^Every text `slug` decides on [^]*\n- `test_slug` in `tests\/test_slug\.py:1` passes in /)
  assert.deepEqual([bye.id, bye.result], [3, null])
  // An editor that goes away between messages is no fault; one that goes away
  // inside a message is.
  assert.equal(overwatch(['lsp', root], hello).status, 0)
  assert.equal(overwatch(['lsp', root], '').status, 0)
  assert.equal(overwatch(['lsp', root], 'Content-Length: 500\r\n\r\n{"jsonrpc"').status, 1)
})
