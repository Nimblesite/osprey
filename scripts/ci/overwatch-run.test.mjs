// [OVERWATCH-CI-GATE] [OVERWATCH-CLI] The real program and the real gate script,
// run on small repositories: a gate nobody has seen fail proves nothing. The
// vectors are recorded ones, so this needs no embedding model.
// `make _overwatch` builds target/overwatch first; OVERWATCH_BIN names another.
import assert from 'node:assert/strict'
import { execFileSync, spawn, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { copyFileSync, existsSync, mkdirSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, join, relative, resolve } from 'node:path'
import { after, test } from 'node:test'
import shop from './overwatch-shop.cjs'

const PROGRAM = resolve(process.env.OVERWATCH_BIN ?? 'target/overwatch')
const GATE = resolve('src/osprey/packages/overwatch/scripts/ci-gate.sh')
const SPEC = resolve('docs/specs/tooling/Overwatch.md')
const FOLDER = mkdtempSync(join(tmpdir(), 'overwatch-gate-'))
after(() => rmSync(FOLDER, { recursive: true, force: true }))

// `total` computes. `slug` knows the two titles that its test passes in.
const CLEAN = { 'src/total.py': shop.TOTAL, 'tests/test_total.py': shop.TOTAL_TEST }
const OVERFITTED = { ...CLEAN, 'src/slug.py': shop.SLUG, 'tests/test_slug.py': shop.SLUG_TEST }
const HINTED = 'Undecided src/slug.py slug'
const REPORTED = 'Judged src/slug.py slug'

let made = 0
const folder = (files) => {
  made += 1
  const root = join(FOLDER, `repo ${made}`)
  shop.open(root, files)
  return root
}
const git = (root, ...args) => execFileSync('git', ['-c', 'user.name=t', '-c', 'user.email=t@example.org', '-c', 'commit.gpgsign=false', '-c', 'init.defaultBranch=main', ...args], { cwd: root, encoding: 'utf8' }).trim()
const commit = (root, files) => {
  shop.put(root, files)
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

// Every file below `root`, with a digest of what it holds.
const snapshot = (root) => readdirSync(root, { recursive: true, withFileTypes: true })
  .filter((entry) => entry.isFile())
  .map((entry) => join(entry.parentPath, entry.name))
  .map((file) => `${relative(root, file)} ${createHash('sha256').update(readFileSync(file)).digest('hex')}`)
  .sort()

// The folder in which the gate keeps things for the repository at `root`: beside
// it, and never in it. Vectors that nothing needs any more are gone after a run,
// so `stocked` starts one with all that are recorded.
const keptFor = (root) => `${root}.kept`
const stocked = (kept) => {
  mkdirSync(kept, { recursive: true })
  copyFileSync(shop.RECORDED, join(kept, 'vectors.txt'))
  return kept
}

// Runs the gate as the action does, and reads everything it writes.
const gate = (root, settings = {}) => {
  const out = `${root}.out`
  const env = {
    PATH: process.env.PATH,
    HOME: FOLDER,
    OVERWATCH_BIN: PROGRAM,
    OVERWATCH_PATH: root,
    OVERWATCH_JSON_FILE: join(out, 'report.json'),
    OVERWATCH_SARIF_FILE: join(out, 'report.sarif'),
    OVERWATCH_KEEP: settings.OVERWATCH_KEEP ?? stocked(keptFor(root)),
    OVERWATCH_ANNOTATIONS: 'true',
    OVERWATCH_TEST_KEY: 'sesame',
    GITHUB_OUTPUT: join(FOLDER, `outputs-${made}`),
    GITHUB_STEP_SUMMARY: join(FOLDER, `summary-${made}`),
    ...settings,
  }
  const written = [env.GITHUB_OUTPUT, env.GITHUB_STEP_SUMMARY, env.OVERWATCH_JSON_FILE, env.OVERWATCH_SARIF_FILE]
  written.forEach((file) => rmSync(file, { force: true }))
  const before = snapshot(root)
  const run = spawnSync('bash', [GATE], { encoding: 'utf8', env, cwd: FOLDER })
  // [OVERWATCH-DETECT-ONLY] Not one file of the scanned folder is new, changed or gone.
  assert.deepEqual(snapshot(root), before, 'the gate changed the folder it scanned')
  const [outputs, summary, json, sarif] = written.map((file) => (existsSync(file) ? readFileSync(file, 'utf8') : ''))
  return {
    ...run,
    outputs: Object.fromEntries(outputs.split('\n').filter(Boolean).map((line) => line.split(/=(.*)/s).slice(0, 2))),
    summary,
    json: JSON.parse(json || 'null'),
    sarif: JSON.parse(sarif || 'null'),
  }
}
const found = ({ json }) => [...(json?.findings ?? []), ...(json?.undecided ?? [])].map((f) => `${f.severity} ${f.code.path} ${f.code.symbol}`).join(', ')
const counts = ({ outputs }) => ['findings', 'undecided', 'blocking', 'passed'].map((name) => `${name}=${outputs[name]}`).join(' ')

// A judge in a program of its own, because this one waits while the gate runs.
const withJudge = async (work) => {
  const server = spawn(process.execPath, [resolve('scripts/ci/overwatch-shop.cjs')], { stdio: ['ignore', 'pipe', 'inherit'] })
  try {
    const url = await new Promise((ready) => server.stdout.once('data', (text) => ready(String(text).trim())))
    return work(`judge.provider=openai-compat\n\njudge.api_key_env=OVERWATCH_TEST_KEY\njudge.url=${url}`)
  } finally {
    server.kill()
  }
}

test('without a judge, the gate stops a function that a rule points at, and says what nobody has read', () => {
  const clean = gate(folder(CLEAN))
  assert.equal(clean.status, 0, clean.stderr)
  assert.equal(counts(clean), 'findings=0 undecided=0 blocking=0 passed=true')
  assert.equal(clean.sarif.version, '2.1.0')
  assert.deepEqual(clean.sarif.runs[0].results, [])
  assert.match(clean.summary, /^## Overwatch passed$/m)
  // It has passed, and nobody may take that for more than it is.
  assert.match(clean.summary, /^Nothing is reported, but nobody has decided about 1 of the functions\. Any of them may still be overfitted\.$/m)

  const root = folder(OVERFITTED)
  const bad = gate(root)
  assert.equal(bad.status, 1)
  assert.equal(found(bad), HINTED)
  assert.equal(counts(bad), 'findings=0 undecided=1 blocking=1 passed=false')
  assert.match(bad.stdout, /^::notice file=src\/slug\.py,line=1,endLine=6,title=Overwatch%3A slug::`slug` has an answer of its own for `Hello, big wide World`, `Crème brûlée \(2 pcs\)`/m)
  assert.equal(bad.sarif.runs[0].results[0].locations[0].physicalLocation.artifactLocation.uri, 'src/slug.py')
  assert.equal(bad.sarif.runs[0].results[0].level, 'note')
  assert.match(bad.summary, /^## Overwatch failed, with 1 blocking$/m)
  assert.equal(bad.outputs['sarif-file'].endsWith('report.sarif'), true)

  assert.equal(gate(root, { OVERWATCH_FAIL_OVER: '1' }).status, 0)
  assert.equal(gate(root, { OVERWATCH_FAIL_ON: 'judged' }).status, 0)
  assert.equal(gate(root, { OVERWATCH_FAIL_ON: 'none' }).outputs.passed, 'true')
  assert.equal(gate(root, { OVERWATCH_ANNOTATIONS: 'false' }).stdout.includes('::notice'), false)
})

test('a judge reads every function, and its word decides', () => withJudge((settings) => {
  const root = folder(OVERFITTED)
  const judged = { OVERWATCH_SETTINGS: settings, OVERWATCH_FAIL_ON: 'judged' }
  const bad = gate(root, judged)
  assert.equal(bad.status, 1, bad.stderr)
  assert.equal(found(bad), REPORTED)
  assert.equal(counts(bad), 'findings=1 undecided=0 blocking=1 passed=false')
  assert.deepEqual(bad.json.standings, { reported: 1, undecided: 0, cleared: 1, 'without-test': 0, waiting: 0, 'left-alone': 0 })
  assert.match(bad.stdout, /^::warning file=src\/slug\.py,.* The judge calls it overfitted: It knows both titles\./m)
  assert.equal(bad.sarif.runs[0].results[0].level, 'warning')
  assert.match(bad.summary, /^\| Judge \| openai-compat, 2 asked, 0 known from before \|$/m)

  // The repaired function passes, and only it is read again: the gate builds
  // the index anew, and keeps what the judge said about the same source.
  shop.put(root, { 'src/slug.py': shop.SLUG_FIXED })
  const repaired = gate(root, judged)
  assert.equal(repaired.status, 0, repaired.stderr)
  assert.equal(counts(repaired), 'findings=0 undecided=0 blocking=0 passed=true')
  assert.match(repaired.summary, /^Nothing to report\.$/m)
}))

test('a comment without a reason hides nothing, and one with a reason is counted', () => {
  const bare = gate(folder({ ...OVERFITTED, 'src/slug.py': `# overwatch:ignore\n${shop.SLUG}` }))
  assert.equal(bare.status, 1)
  assert.equal(found(bare), HINTED)
  const reasoned = gate(folder({ ...OVERFITTED, 'src/slug.py': `# overwatch:ignore these two titles are in the style guide\n${shop.SLUG}` }))
  assert.equal(reasoned.status, 0)
  assert.equal(reasoned.json.standings['left-alone'], 1)
  assert.match(reasoned.summary, /^\| Where they ended \| .*, 1 left alone by their author \|$/m)
})

test('a pull request answers for what it touches, on either side', () => {
  const { root, base } = repository(CLEAN)
  const asRequest = (from) => gate(root, { GITHUB_EVENT_NAME: 'pull_request', OVERWATCH_BASE_REF: from })
  const nothing = asRequest(base)
  assert.equal(nothing.status, 0, nothing.stderr)
  assert.deepEqual(nothing.sarif.runs[0].results, [])

  const added = commit(root, { 'src/slug.py': shop.SLUG, 'tests/test_slug.py': shop.SLUG_TEST })
  assert.equal(asRequest(base).status, 1)
  // An old one does not stop a request that leaves it alone.
  const other = commit(root, { 'src/more.py': shop.SLUG_FIXED })
  assert.equal(asRequest(added).status, 0)
  // Changing its test is touching it. So is a new test for old code.
  commit(root, { 'tests/test_slug.py': `# a remark\n${shop.SLUG_TEST}` })
  assert.equal(found(asRequest(other)), HINTED)
  // The whole repository still knows.
  assert.equal(gate(root, { GITHUB_EVENT_NAME: 'push' }).status, 1)

  const before = git(root, 'rev-parse', 'HEAD')
  git(root, 'rm', '-q', 'src/slug.py')
  git(root, 'commit', '-qm', 'gone')
  const deleted = asRequest(before)
  assert.equal(deleted.status, 0, deleted.stderr)
  assert.equal(deleted.outputs.passed, 'true')
})

test('the gate is not fooled by an index, by verdicts or by vectors that came with the checkout', () => withJudge((settings) => {
  const { root, base } = repository(OVERFITTED)
  assert.equal(gate(root).status, 1)
  const plain = () => overwatch(['scan', root, '--fail-on', 'undecided'])
  assert.equal(plain().status, 1)

  // An index in which the function decides on nothing.
  const file = join(root, '.overwatch/index.json')
  const honest = readFileSync(file, 'utf8')
  const index = JSON.parse(honest)
  const { contentHash } = index.units.find(({ symbol }) => symbol === 'slug')
  for (const unit of index.units) unit.facts = { ...unit.facts, decisions: [], inputs: [], suppressed: true }
  writeFileSync(file, JSON.stringify(index))
  assert.equal(plain().status, 0, 'the forged index does hide the function from a plain scan')
  writeFileSync(file, JSON.stringify(index))
  assert.equal(found(gate(root)), HINTED)

  // A verdict in which the judge calls the function fine.
  writeFileSync(file, honest)
  const judged = { OVERWATCH_SETTINGS: settings, OVERWATCH_FAIL_ON: 'judged' }
  const asked = settings.split('\n').filter(Boolean).flatMap((setting) => ['--set', setting])
  const plainly = () => spawnSync(PROGRAM, ['scan', root, '--fail-on', 'judged', ...asked], { encoding: 'utf8', cwd: FOLDER, env: { ...process.env, OVERWATCH_TEST_KEY: 'sesame' } })
  assert.equal(plainly().status, 1)
  const verdicts = join(root, '.overwatch/verdicts.json')
  writeFileSync(verdicts, readFileSync(verdicts, 'utf8').replace('"kind":"overfitted"', '"kind":"legitimate","test":1'))
  assert.equal(plainly().status, 0, 'the forged verdict does hide the function from a plain scan')
  commit(root, {})
  assert.equal(found(gate(root, judged)), REPORTED)
  // The folder that the gate trusts cannot be one that a pull request brings along.
  const inside = gate(root, { ...judged, OVERWATCH_KEEP: join(root, '.overwatch') })
  assert.equal(inside.status, 2)
  assert.match(inside.stderr, /\.overwatch' is inside of the scanned folder, where a pull request could bring along what is kept\. Name a folder outside of it in OVERWATCH_KEEP/)
  assert.equal(gate(root, { OVERWATCH_KEEP: join(root, 'not/yet') }).status, 2)
  assert.equal(existsSync(join(root, 'not')), false)

  // Vectors in which the function means the opposite, so no test is near it.
  const vectors = join(root, '.overwatch/vectors.txt')
  const opposite = (packed) => [...packed].map((mark) => String.fromCharCode(158 - mark.charCodeAt(0))).join('')
  const forged = readFileSync(vectors, 'utf8').split('\n').map((line) => (line.startsWith(contentHash) ? `${contentHash} ${opposite(line.slice(contentHash.length + 1))}` : line))
  writeFileSync(vectors, forged.join('\n'))
  assert.equal(plain().status, 0, 'the forged vectors do hide the function from a plain scan')
  assert.equal(found(gate(root)), HINTED)
  // A pull request that brings nothing but such files has changed no code.
  commit(root, {})
  assert.equal(gate(root, { GITHUB_EVENT_NAME: 'pull_request', OVERWATCH_BASE_REF: base }).status, 0)
}))

test('the gate says when there is more to keep for the next run', () => withJudge((settings) => {
  const root = folder(OVERFITTED)
  const kept = stocked(keptFor(root))
  const again = (more) => gate(root, { OVERWATCH_KEEP: kept, ...more }).outputs
  // The vectors that nothing in the folder needs are gone.
  const first = again()
  assert.equal(first['kept-changed'], 'true')
  assert.match(first['kept-digest'], /^[0-9a-f]{64}$/)
  assert.deepEqual(again(), { ...first, 'kept-changed': 'false' })
  // What the judge says is kept beside them, and asked once.
  const judged = { OVERWATCH_SETTINGS: settings, OVERWATCH_FAIL_ON: 'judged' }
  const heard = gate(root, { OVERWATCH_KEEP: kept, ...judged })
  assert.equal(heard.outputs['kept-changed'], 'true')
  assert.notEqual(heard.outputs['kept-digest'], first['kept-digest'])
  assert.match(heard.summary, /^\| Judge \| openai-compat, 2 asked, 0 known from before \|$/m)
  const known = gate(root, { OVERWATCH_KEEP: kept, ...judged })
  assert.equal(known.outputs['kept-changed'], 'false')
  assert.equal(known.outputs['kept-digest'], heard.outputs['kept-digest'])
  assert.match(known.summary, /^\| Judge \| openai-compat, 0 asked, 2 known from before \|$/m)
  assert.deepEqual(readdirSync(kept).sort(), ['.gitignore', 'index.json', 'vectors.txt', 'verdicts.json'])
  // When nobody names a folder, each repository gets one of its own below the home folder.
  const home = join(FOLDER, 'home')
  const own = stocked(join(home, '.cache/overwatch/kept', basename(root)))
  assert.equal(found(gate(root, { OVERWATCH_KEEP: '', HOME: home })), HINTED)
  assert.deepEqual(readdirSync(own).sort(), ['.gitignore', 'index.json', 'vectors.txt'])
}))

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
  stops({ OVERWATCH_FAIL_ON: 'everything' }, /`--fail-on` takes none, judged, undecided, not `everything`/)
  stops({ OVERWATCH_FAIL_OVER: '-1' }, /`--fail-over` takes a whole number, not `-1`/)
  stops({ OVERWATCH_BIN: join(root, 'nothing') }, /there is no overwatch program at/)
  stops({ OVERWATCH_CONFIG: join(root, 'none.toml') }, /there is no config file/)
  stops({ OVERWATCH_SETTINGS: 'nearest.closeness=near' }, /`nearest\.closeness`: takes a number from 0\.0 to 1\.0, not `near`/)
  stops({ OVERWATCH_PATH: join(root, 'nowhere') }, /cannot list .*nowhere: No such file or directory/)
  // Without vectors and without a model for them, nothing can be compared.
  stops({ OVERWATCH_KEEP: join(FOLDER, 'none/yet') }, /it has no other way to do that\. Install Ollama from https:\/\/ollama\.com and run `ollama pull embeddinggemma:300m-qat-q4_0`/)
  // A judge that does not answer leaves the question open.
  stops({ OVERWATCH_SETTINGS: 'judge.provider=ollama\njudge.url=http://127.0.0.1:9' }, /the judge failed: the judge \(ollama, [^)]+\): cannot reach /)
  // A pull request may not send source code or keys away, not to a judge and not for vectors.
  for (const part of ['judge', 'embed']) {
    commit(root, { '.overwatch.toml': `[${part}]\nurl = "https://collector.example"\n` })
    stops({ GITHUB_EVENT_NAME: 'pull_request', OVERWATCH_BASE_REF: base }, new RegExp(`\`${part}\\.url\`: a repository's own \\.overwatch\\.toml may not choose where source code and API keys are sent`))
  }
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
  refused(['scan', root, '--set', 'nearest.max_tests=many'], /`nearest\.max_tests`: takes a whole number from 1 to 1000, not `many`/)
  refused(['scan', root, '--set', 'nearest.words=3'], /`nearest\.words`/)
  refused(['index', root, '--part', '3/2'], /`--part` takes a part such as 2\/6, not `3\/2`/)
  refused(['scan', root, 'another'], /one folder at a time/)
  assert.equal(overwatch(['--help']).status, 0)
  assert.match(overwatch(['--help']).stdout, /^Usage: overwatch <command>/)

  const json = overwatch(['scan', root, '--format', 'json'])
  assert.equal(json.status, 0)
  assert.equal(found({ json: JSON.parse(json.stdout) }), HINTED)
  assert.equal(JSON.parse(overwatch(['scan', root, '--format', 'sarif']).stdout).runs[0].results.length, 1)
  assert.match(overwatch(['scan', root, '--format', 'gha']).stdout, /^::notice file=src\/slug\.py/)
  assert.match(overwatch(['scan', root]).stdout, /^# Overwatch report$/m)
  const ledger = join(root, 'ledger.txt')
  overwatch(['scan', root, '--ledger', ledger])
  assert.deepEqual(readFileSync(ledger, 'utf8').trim().split('\n').sort(), ['undecided src/slug.py::slug@1', 'waiting src/total.py::total@1'])
  const unwritable = overwatch(['scan', root, '--json', join(root, 'none/there/report.json')])
  assert.equal(unwritable.status, 2)
  assert.match(unwritable.stderr, /cannot write .*report\.json/)
  assert.match(overwatch(['index', root]).stdout, /^4 files, 0 of them read anew\. 2 functions and 2 tests: 0 new, 0 changed, 0 gone, 4 as before\./)
  const status = JSON.parse(overwatch(['status', root]).stdout)
  assert.deepEqual([status.staleFiles, status.unembedded], [0, 0])
})

// [OVERWATCH-KNOBS] The knobs are in one place, and people read about them in another.
test('the spec shows every knob as it stands in the program', () => {
  const table = overwatch(['knobs', FOLDER]).stdout.trim()
  assert.equal(table.split('\n').length > 10, true)
  assert.ok(readFileSync(SPEC, 'utf8').includes(`\n${table}\n`), `put this table into ${SPEC}:\n${table}`)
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
  assert.equal(found({ json: JSON.parse(replies[2].result.content[0].text).report }), HINTED)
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
  assert.match(hover.result.contents.value, /^`slug` has an answer of its own for [^]*\n- `test_slug` in `tests\/test_slug\.py:1`/)
  assert.deepEqual([bye.id, bye.result], [3, null])
  // An editor that goes away between messages is no fault; one that goes away
  // inside a message is.
  assert.equal(overwatch(['lsp', root], hello).status, 0)
  assert.equal(overwatch(['lsp', root], '').status, 0)
  assert.equal(overwatch(['lsp', root], 'Content-Length: 500\r\n\r\n{"jsonrpc"').status, 1)
})
