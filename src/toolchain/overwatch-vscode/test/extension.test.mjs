// [OVERWATCH-VSIX-SIGNALS] The built extension in a stand-in for the editor. The
// controller, the dashboard and the program are the ones that ship.
// `node scripts/build.mjs` builds them first.
import assert from 'node:assert/strict'
import { chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import Module, { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { after, test } from 'node:test'
import { fileURLToPath } from 'node:url'
import shop from '../../../../scripts/ci/overwatch-shop.cjs'
import { defaults, editor } from './editor.mjs'

const EXTENSION = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const MANIFEST = join(EXTENSION, 'package.json')
const ROOT = mkdtempSync(join(tmpdir(), 'overwatch-editor-'))
const FINDINGS = 'overwatch.findings'
const ENGINE = 'overwatch.engine'
const CODE = 'src/slug.py'
const CLOSED = 'http://127.0.0.1:9'

const put = (path, text) => shop.put(ROOT, { [path]: text })
shop.open(ROOT, { [CODE]: shop.SLUG, 'tests/test_slug.py': shop.SLUG_TEST })

process.env.OVERWATCH_TEST_KEY = 'sesame'
const judge = await shop.judge()
const vscode = editor(ROOT, { ...defaults(MANIFEST), 'lsp.enabled': false })
const load = Module._load
Module._load = (name, ...rest) => (name === 'vscode' ? vscode.module : load(name, ...rest))
const { activate } = createRequire(import.meta.url)(join(EXTENSION, 'out/extension.js'))
const context = { extensionPath: EXTENSION, subscriptions: [] }
await activate(context)
after(() => {
  context.subscriptions.forEach((one) => one.dispose())
  judge.close()
  rmSync(ROOT, { recursive: true, force: true })
})

// Waits until `read` gives `wanted`, or says what it gave last.
const until = async (read, wanted) => {
  const end = Date.now() + 20_000
  while (Date.now() < end) {
    if (JSON.stringify(read()) === JSON.stringify(wanted)) return
    await new Promise((done) => setTimeout(done, 10))
  }
  assert.deepEqual(read(), wanted)
}
const findings = () => vscode.labels(FINDINGS)
const engine = () => vscode.labels(ENGINE)
const status = () => vscode.seen.status.text
const QUIET = '$(shield) Overwatch'
const HINTED = ['slug: Undecided · src/slug.py:1']
const REPORTED = ['slug: Judged overfitted · src/slug.py:1']
const settled = async (listed, text) => {
  await until(status, text)
  await until(findings, listed)
}
// An agent or another program wrote `text` to the file.
const written = (path, text) => {
  put(path, text)
  vscode.changed('changed', join(ROOT, path))
}
const judgeFails = () => engine().some((row) => row.startsWith('The judge failed: '))

// The dashboard as it is drawn now, and a way to press its buttons.
const dashboard = () => {
  const [panel] = vscode.seen.panels
  const page = () => panel.sent.filter(({ type }) => type === 'render').at(-1)?.html ?? ''
  const press = (label) => {
    const ordinal = new RegExp(`aria-label="${label}"[^>]*data-event-ordinal="(\\d+)"`).exec(page())?.[1]
    assert.ok(ordinal, `no button "${label}"`)
    panel.say({ type: 'event', kind: 0, ordinal: Number(ordinal) })
  }
  const shows = (text, wanted = true) => until(() => page().includes(text), wanted)
  return { panel, page, press, shows }
}

test('the manifest and the controller name the same things', () => {
  const { contributes } = JSON.parse(readFileSync(MANIFEST, 'utf8'))
  const { properties } = contributes.configuration
  assert.deepEqual([...vscode.seen.asked].sort(), Object.keys(properties).map((name) => name.replace('overwatch.', '')).sort())
  assert.deepEqual(contributes.commands.map(({ command }) => command).sort(), [...vscode.seen.commands.keys()].sort())
  assert.deepEqual(contributes.views.overwatch.map(({ id }) => id).sort(), [...vscode.seen.trees.keys()].sort())
  const used = [...Object.values(contributes.menus).flat().map(({ command }) => command), ...vscode.rows(ENGINE).flatMap(({ row }) => (row.command ? [row.command] : []))]
  used.forEach((command) => assert.ok(vscode.seen.commands.has(command), command))
  // A repository can bring its own settings. None of them may name a program,
  // an address or a key, or a provider, which brings an address of its own.
  const guarded = Object.entries(properties).filter(([, { scope }]) => scope === 'machine')
  assert.deepEqual(guarded.map(([name]) => name).sort(), ['overwatch.binaryPath', 'overwatch.judge.api_key_env', 'overwatch.judge.provider', 'overwatch.judge.url'])
  // The editor takes what the program takes for the closeness, and says no to the rest.
  const closeness = new RegExp(properties['overwatch.nearest.closeness'].pattern)
  const taken = ['', '0', '0.42', '1', '1.0', '.5', '1.1', '-0.1', '0.4x', 'near'].filter((value) => closeness.test(value))
  assert.deepEqual(taken, ['', '0', '0.42', '1', '1.0'])
})

test('it scans on its own, and lists what a rule points at without calling it a finding', async () => {
  await settled(HINTED, QUIET)
  assert.equal(engine()[0], 'Judge: none, so nobody decides')
  assert.equal(engine()[1], 'Read: 1 function, 1 test')
  const [{ row, item }] = vscode.rows(FINDINGS)
  assert.equal(item.contextValue, 'finding')
  await vscode.run(item.command.command.replace('overwatch.', ''), row)
  await vscode.run('openTest', row)
  assert.deepEqual(vscode.seen.opened, [join(ROOT, 'src/slug.py:1'), join(ROOT, 'tests/test_slug.py:1')])
  await vscode.run('copyAiBrief')
  assert.match(vscode.seen.clipboard, /^Nobody has decided yet whether `slug` is overfitted to its tests\./)
  shop.TITLES.forEach((title) => assert.ok(vscode.seen.clipboard.includes(title), title))
})

test('a changed file is scanned once, and a deleted folder too', async () => {
  written(CODE, shop.SLUG_FIXED)
  // No rule points at it now. Nobody has read it either, so nothing calls it clean.
  await settled(['Nothing reported yet: 1 waiting for a judge'], QUIET)
  assert.ok(engine().includes('Since the last scan: 0 new, 1 changed, 1 as before'), engine().join('\n'))
  put('lib/fee.py', shop.FEE)
  put('tests/test_fee.py', shop.FEE_TEST)
  written(CODE, shop.SLUG)
  vscode.changed('created', join(ROOT, 'lib'), join(ROOT, 'tests/test_fee.py'))
  await settled([...HINTED, 'fee: Undecided · lib/fee.py:1'], QUIET)
  rmSync(join(ROOT, 'lib'), { recursive: true })
  rmSync(join(ROOT, 'tests/test_fee.py'))
  vscode.changed('deleted', join(ROOT, 'lib'), join(ROOT, 'tests/test_fee.py'))
  await settled(HINTED, QUIET)
})

test('a judge reads every function once, and what it says is a finding', async () => {
  assert.deepEqual(judge.asked, [])
  const chosen = { 'judge.api_key_env': 'OVERWATCH_TEST_KEY', 'judge.url': judge.url, 'judge.provider': 'openai-compat' }
  for (const [name, value] of Object.entries(chosen)) await vscode.set(name, value)
  await settled(REPORTED, '$(warning) Overwatch: 1')
  assert.deepEqual(judge.asked, ['/v1/chat/completions Bearer sesame'])
  assert.equal(engine()[0], 'Judge: openai-compat')
  await vscode.run('copyAiBrief')
  assert.match(vscode.seen.clipboard, /^A judge calls `slug` overfitted to its tests\.[^]*It knows both titles\.[^]*- Another title/)
  // A filter hides it from the list and not from the count.
  vscode.choose('Undecided')
  await vscode.run('filterSeverity')
  await settled(['Nothing with this filter: 1 function without it'], '$(warning) Overwatch: 1')
  vscode.choose('All')
  await vscode.run('filterSeverity')
  written(CODE, shop.SLUG_FIXED)
  await settled(['Nothing to report: 1 function checked'], QUIET)
  assert.ok(engine().includes('Not reported: 1 cleared by the judge'), engine().join('\n'))
  // It has read this one before, so nobody asks again.
  written(CODE, shop.SLUG)
  await settled(REPORTED, '$(warning) Overwatch: 1')
  assert.equal(judge.asked.length, 2)
})

test('the dashboard follows the files, and hands places and briefs over', async () => {
  const [, accented] = shop.TITLES
  await vscode.run('openDashboard')
  const { panel, press, shows } = dashboard()
  panel.say({ type: 'ready' })
  await shows('Judged overfitted')
  await shows('Judge: openai-compat')
  await shows(accented)
  written(CODE, shop.SLUG_FIXED)
  await shows(accented, false)
  await shows('Nothing to report')
  written(CODE, shop.SLUG)
  await shows(accented)
  press('Undecided \\(0\\)')
  await shows('Nothing with this filter')
  press('Reported \\(1\\)')
  await shows(accented)
  vscode.seen.clipboard = ''
  press('Copy for AI')
  await until(() => shop.TITLES.every((title) => vscode.seen.clipboard.includes(title)), true)
  await shows('Copied the brief for an AI agent.')
  vscode.seen.opened.length = 0
  press('Open test')
  await until(() => vscode.seen.opened, [join(ROOT, 'tests/test_slug.py:1')])
})

test('a judge that cannot be reached is reported, and what a rule points at stays listed', async () => {
  const { press, shows } = dashboard()
  await vscode.set('judge.url', CLOSED)
  vscode.choose('Ollama')
  press('Judge: openai-compat')
  await until(judgeFails, true)
  await shows('aria-label="Judge: ollama"')
  await shows('The judge failed: ')
  assert.deepEqual(findings(), HINTED)
  vscode.choose('Nobody')
  await vscode.run('pickJudge')
  await until(judgeFails, false)
  await shows('aria-label="Judge: none"')
  await settled(HINTED, QUIET)
})

test('without an embedding model a scan fails and says what to do, and never lists nothing', async () => {
  // Nobody has recorded what the model says about this function.
  written(CODE, 'def slug(title):\n    return title\n')
  await until(status, '$(error) Overwatch')
  // The first pass over a large folder takes long, so a person sees how far it is.
  assert.ok(vscode.seen.tooltips.includes('Overwatch is scanning. Asking embeddinggemma:300m-qat-q4_0 what functions and tests mean: 0 of 1'), vscode.seen.tooltips.join('\n'))
  const [row, ...others] = findings()
  assert.deepEqual(others, [])
  assert.match(row, /^The scan failed: the embedding model .*: cannot reach .*it has no other way to do that\. Install Ollama from https:\/\/ollama\.com and run `ollama pull embeddinggemma:300m-qat-q4_0`, then try again$/)
  written(CODE, shop.SLUG)
  await settled(HINTED, QUIET)
})

test('a person sees every message of a scan, however the program writes them', async () => {
  // Three messages at once, the last one cut off in the middle, and the reason why the scan failed.
  const program = join(ROOT, 'said')
  writeFileSync(program, `#!${process.execPath}
const say = (text) => process.stderr.write(text)
say('overwatch: Reading 1 of 2\\noverwatch: Reading 2 of 2\\noverwatch: Asking the mo')
setTimeout(() => {
  say('del: 0 of 9\\noverwatch: the model is gone\\n')
  process.exitCode = 1
}, 200)
`)
  chmodSync(program, 0o755)
  const before = vscode.seen.tooltips.length
  await vscode.set('binaryPath', program)
  await until(findings, ['The scan failed: the model is gone'])
  const said = vscode.seen.tooltips.slice(before).filter((tooltip) => /Reading|Asking/.test(tooltip))
  assert.deepEqual([...new Set(said)], ['Reading 1 of 2', 'Reading 2 of 2', 'Asking the model: 0 of 9'].map((message) => `Overwatch is scanning. ${message}`))
  await vscode.set('binaryPath', '')
  await settled(HINTED, QUIET)
})

test('a program that is not there is an error, not an empty list', async () => {
  const { shows } = dashboard()
  await vscode.set('binaryPath', join(ROOT, 'nowhere'))
  await until(status, '$(error) Overwatch')
  const problem = `Cannot start ${join(ROOT, 'nowhere')}. Set overwatch.binaryPath to the path of the overwatch program.`
  assert.deepEqual(findings(), [`The scan failed: ${problem}`])
  await shows('Cannot start')
  await vscode.set('binaryPath', '')
  await settled(HINTED, QUIET)
  await shows('Cannot start', false)
})

test('the MCP server joins the ones a project has', async () => {
  const file = join(ROOT, '.mcp.json')
  writeFileSync(file, '{ "mcpServers": { "other": { "command": "x" } }, "kept": 1 }')
  await vscode.run('registerMcp')
  assert.deepEqual(JSON.parse(readFileSync(file, 'utf8')), {
    mcpServers: { other: { command: 'x' }, overwatch: { command: join(EXTENSION, 'bin/overwatch'), args: ['mcp', ROOT] } },
    kept: 1,
  })
  writeFileSync(file, '// mine\n{}')
  await vscode.run('registerMcp')
  assert.equal(readFileSync(file, 'utf8'), '// mine\n{}')
  assert.match(vscode.seen.messages.at(-1), /^Overwatch: \.mcp\.json is not JSON, so it stays as it is/)
})
