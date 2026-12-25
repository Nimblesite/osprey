// [OVERWATCH-VSIX-SIGNALS] The built extension in a stand-in for the editor. The
// controller, the dashboard and the program are the ones that ship.
// `node scripts/build.mjs` builds them first.
import assert from 'node:assert/strict'
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import Module, { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { after, test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { defaults, editor } from './editor.mjs'

const EXTENSION = resolve(dirname(fileURLToPath(import.meta.url)), '..')
const MANIFEST = join(EXTENSION, 'package.json')
const ROOT = mkdtempSync(join(tmpdir(), 'overwatch-editor-'))
const FINDINGS = 'overwatch.findings'
const SCAN = 'overwatch.engine'

// Functions that know the two texts their tests pass in.
const TITLES = ['Hello, big wide World', 'Crème brûlée (2 pcs)']
const NAMES = ['Dr. Ada K. Lovelace, FRS', 'van der Berg (née Smith)']
const knowing = (name, [first, second], others = 'return "-".join(text.lower().split())') => `def ${name}(text):\n    if text == "${first}":\n        return "one"\n    if text == "${second}":\n        return "two"\n    ${others}\n`
const testing = (name, [first, second]) => `def test_${name}():\n    assert ${name}("${first}") == "one"\n    assert ${name}("${second}") == "two"\n`
const OVERFITTED = knowing('slug', TITLES)
const REFUSING = knowing('slug', TITLES, 'raise KeyError(text)')
const FIXED = 'def slug(text):\n    return "-".join(text.lower().split())\n'
const put = (path, text) => {
  mkdirSync(dirname(join(ROOT, path)), { recursive: true })
  writeFileSync(join(ROOT, path), text)
}
put('src/slug.py', OVERFITTED)
put('tests/test_slug.py', testing('slug', TITLES))

const vscode = editor(ROOT, { ...defaults(MANIFEST), 'lsp.enabled': false })
const load = Module._load
Module._load = (name, ...rest) => (name === 'vscode' ? vscode.module : load(name, ...rest))
const { activate } = createRequire(import.meta.url)(join(EXTENSION, 'out/extension.js'))
const context = { extensionPath: EXTENSION, subscriptions: [] }
await activate(context)
after(() => {
  context.subscriptions.forEach((one) => one.dispose())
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
const status = () => vscode.seen.status.text
const FOUND = ['slug: Likely overfitted · src/slug.py:1']
const CLEAN = ['Nothing to report: 1 function checked']
const OPEN = ['slug: Cannot tell · src/slug.py:1']
const settled = async (listed, text) => {
  await until(status, text)
  await until(findings, listed)
}

// The dashboard as it is drawn now, and a way to press its buttons.
const dashboard = () => {
  const [panel] = vscode.seen.panels
  const page = () => panel.sent.filter(({ type }) => type === 'render').at(-1)?.html ?? ''
  const press = (label) => {
    const ordinal = new RegExp(`aria-label="${label}"[^>]*data-event-ordinal="(\\d+)"`).exec(page())?.[1]
    assert.ok(ordinal, `no button "${label}"`)
    panel.say({ type: 'event', kind: 0, ordinal: Number(ordinal) })
  }
  return { panel, page, press }
}

test('the manifest and the controller name the same things', () => {
  const { contributes } = JSON.parse(readFileSync(MANIFEST, 'utf8'))
  assert.deepEqual([...vscode.seen.asked].sort(), Object.keys(contributes.configuration.properties).map((name) => name.replace('overwatch.', '')).sort())
  assert.deepEqual(contributes.commands.map(({ command }) => command).sort(), [...vscode.seen.commands.keys()].sort())
  assert.deepEqual(contributes.views.overwatch.map(({ id }) => id).sort(), [...vscode.seen.trees.keys()].sort())
  const used = [...Object.values(contributes.menus).flat().map(({ command }) => command), ...vscode.rows(SCAN).flatMap(({ row }) => (row.command ? [row.command] : []))]
  used.forEach((command) => assert.ok(vscode.seen.commands.has(command), command))
  // A repository can bring its own settings. None of them may name a program,
  // an address or a key.
  const guarded = Object.entries(contributes.configuration.properties).filter(([, { scope }]) => scope === 'machine')
  assert.deepEqual(guarded.map(([name]) => name).sort(), ['overwatch.binaryPath', 'overwatch.embedding.api_key_env', 'overwatch.embedding.url', 'overwatch.judge.url'])
})

test('it scans on its own and shows what it found', async () => {
  await settled(FOUND, '$(warning) Overwatch: 1')
  const [{ row, item }] = vscode.rows(FINDINGS)
  assert.equal(item.contextValue, 'finding')
  await vscode.run(item.command.command.replace('overwatch.', ''), row)
  await vscode.run('openTest', row)
  assert.deepEqual(vscode.seen.opened, [join(ROOT, 'src/slug.py:1'), join(ROOT, 'tests/test_slug.py:1')])
  await vscode.run('copyAiBrief')
  assert.match(vscode.seen.clipboard, /Overwatch reports `slug` as likely overfitted\./)
  TITLES.forEach((title) => assert.ok(vscode.seen.clipboard.includes(title), title))
})

test('a changed file is scanned once, and a deleted folder too', async () => {
  put('src/slug.py', FIXED)
  vscode.changed('changed', join(ROOT, 'src/slug.py'))
  await settled(CLEAN, '$(shield) Overwatch')
  assert.ok(vscode.labels(SCAN).includes('Since the last scan: 0 new, 1 changed, 1 as before'), vscode.labels(SCAN).join('\n'))
  put('src/slug.py', OVERFITTED)
  put('lib/more.py', knowing('initials', NAMES))
  put('tests/test_more.py', testing('initials', NAMES))
  vscode.changed('changed', join(ROOT, 'src/slug.py'))
  vscode.changed('created', join(ROOT, 'lib'), join(ROOT, 'tests/test_more.py'))
  await settled(['initials: Likely overfitted · lib/more.py:1', ...FOUND], '$(warning) Overwatch: 2')
  rmSync(join(ROOT, 'lib'), { recursive: true })
  rmSync(join(ROOT, 'tests/test_more.py'))
  vscode.changed('deleted', join(ROOT, 'lib'), join(ROOT, 'tests/test_more.py'))
  await settled(FOUND, '$(warning) Overwatch: 1')
})

test('a function nobody can decide about is listed, and counts as no finding', async () => {
  put('src/slug.py', REFUSING)
  vscode.changed('changed', join(ROOT, 'src/slug.py'))
  await settled(OPEN, '$(shield) Overwatch')
  vscode.choose('Likely overfitted')
  await vscode.run('filterSeverity')
  await settled(['Nothing with this filter: 1 function without it'], '$(shield) Overwatch')
  vscode.choose('All')
  await vscode.run('filterSeverity')
  put('src/slug.py', OVERFITTED)
  vscode.changed('changed', join(ROOT, 'src/slug.py'))
  await settled(FOUND, '$(warning) Overwatch: 1')
})

test('the dashboard follows the files, and hands places and briefs over', async () => {
  await vscode.run('openDashboard')
  const { panel, page, press } = dashboard()
  const shows = (text, wanted = true) => until(() => page().includes(text), wanted)
  panel.say({ type: 'ready' })
  await shows('Likely overfitted')
  await shows(TITLES[1])
  put('src/slug.py', FIXED)
  vscode.changed('changed', join(ROOT, 'src/slug.py'))
  await shows(TITLES[1], false)
  put('src/slug.py', REFUSING)
  vscode.changed('changed', join(ROOT, 'src/slug.py'))
  await shows('1 function it cannot tell about')
  press('Cannot tell \\(1\\)')
  await shows(TITLES[1])
  press('All \\(1\\)')
  put('src/slug.py', OVERFITTED)
  vscode.changed('changed', join(ROOT, 'src/slug.py'))
  await shows(TITLES[1])
  vscode.seen.clipboard = ''
  press('Copy for AI')
  await until(() => TITLES.every((title) => vscode.seen.clipboard.includes(title)), true)
  await shows('Copied the brief for an AI agent.')
  vscode.seen.opened.length = 0
  press('Open test')
  await until(() => vscode.seen.opened, [join(ROOT, 'tests/test_slug.py:1')])
})

test('a judge that cannot be reached is reported, beside what the rules found', async () => {
  const { page, press } = dashboard()
  vscode.choose('Ollama')
  press('Judge: off')
  await until(() => vscode.labels(SCAN).some((row) => row.startsWith('The judge failed: ')), true)
  await until(() => page().includes('aria-label="Judge: auto"'), true)
  assert.deepEqual(findings(), FOUND)
  vscode.choose('Off')
  await vscode.run('pickJudge')
  await until(() => vscode.labels(SCAN).some((row) => row.startsWith('The judge failed: ')), false)
})

test('a program that is not there is an error, not an empty list', async () => {
  const { page } = dashboard()
  await vscode.set('binaryPath', join(ROOT, 'nowhere'))
  await until(status, '$(error) Overwatch')
  const problem = `Cannot start ${join(ROOT, 'nowhere')}. Set overwatch.binaryPath to the path of the overwatch program.`
  assert.deepEqual(findings(), [`The scan failed: ${problem}`])
  await until(() => page().includes('Cannot start'), true)
  await vscode.set('binaryPath', '')
  await settled(FOUND, '$(warning) Overwatch: 1')
  await until(() => page().includes('Cannot start'), false)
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
