// What `vscode.test.mjs` does inside VS Code. It talks to the editor alone, as
// another extension could, and to a judge that it serves itself.
const assert = require('node:assert/strict')
const { spawnSync } = require('node:child_process')
const { readFileSync, writeFileSync } = require('node:fs')
const { join } = require('node:path')
const vscode = require('vscode')
const shop = require('../../../../scripts/ci/overwatch-shop.cjs')

const ROOT = vscode.workspace.workspaceFolders[0].uri.fsPath
const at = (path) => vscode.Uri.file(join(ROOT, path))
const CODE = at('src/slug.py')
const TESTS = at('tests/test_slug.py')
const REASON = '`slug` has an answer of its own for `Hello, big wide World`, `Crème brûlée (2 pcs)`, and its nearest tests pass in every one of these.'
const TO_TEST = 'Overwatch: see the test `test_slug`'
const TO_JUDGE = 'Ask the judge about `slug`'

const run = (command, ...given) => vscode.commands.executeCommand(command, ...given)
const write = (uri, text) => writeFileSync(uri.fsPath, text)

// Waits until `read` gives `wanted`, or says what it gave last.
async function until(read, wanted) {
  const end = Date.now() + 20_000
  let last
  do {
    last = await read()
    if (JSON.stringify(last) === JSON.stringify(wanted)) return
    await new Promise((done) => setTimeout(done, 25))
  } while (Date.now() < end)
  assert.deepEqual(last, wanted)
}

const problems = () => vscode.languages.getDiagnostics(CODE).filter(({ source }) => source === 'overwatch')
const marked = () => problems().map(({ code, severity }) => `${code}: ${vscode.DiagnosticSeverity[severity]}`)
// A rule points at the function. Only a judge can make a warning of it.
const HINTED = ['memorized-inputs: Information']
const REPORTED = ['memorized-inputs: Warning']
const lenses = () => run('vscode.executeCodeLensProvider', CODE)
const titles = async () => (await lenses()).map(({ command }) => command.title)
// VS Code adds fixes of its own.
const fixes = async () => (await run('vscode.executeCodeActionProvider', CODE, new vscode.Range(0, 0, 0, 3))).filter(({ title }) => title.includes('`slug`'))
const inEditor = () => vscode.window.activeTextEditor && [vscode.window.activeTextEditor.document.uri.fsPath, vscode.window.activeTextEditor.selection.active.line]
const texts = async (line) => (await run('vscode.executeHoverProvider', CODE, new vscode.Position(line, 5))).flatMap(({ contents }) => contents.map(({ value }) => value))

async function marks() {
  await vscode.window.showTextDocument(CODE)
  await until(marked, HINTED)
  const [problem] = problems()
  assert.ok(problem.message.startsWith(REASON), problem.message)
  assert.deepEqual([problem.range.start.line, problem.range.start.character, problem.range.end.character], [0, 0, 'def slug(title):'.length])
  assert.deepEqual(problem.relatedInformation.map(({ location, message }) => [location.uri.fsPath, location.range.start.line, message]), [[TESTS.fsPath, 1, 'The test `test_slug`']])
  // The first line has the mark, so only the others explain it.
  assert.deepEqual(await texts(0), [])
  assert.match((await texts(2)).join('\n'), /^`slug` has an answer of its own for[^]*`test_slug` in `tests\/test_slug\.py:2`/)
}

async function buttons() {
  await until(titles, [TO_TEST])
  const [{ command }] = await lenses()
  await run(command.command, ...command.arguments)
  await until(inEditor, [TESTS.fsPath, 1])
  await vscode.window.showTextDocument(CODE)
  // Without a judge there is nothing to ask for, and no action edits a file.
  assert.deepEqual(await fixes(), [])
}

// An AI agent writes files, and nobody saves anything in the editor.
async function followsTheDisk() {
  write(CODE, shop.SLUG_FIXED)
  await until(marked, [])
  await run('workbench.action.closeAllEditors')
  write(CODE, shop.SLUG)
  await until(marked, HINTED)
}

async function handsOver() {
  await run('overwatch.openDashboard')
  await until(() => vscode.window.tabGroups.all.flatMap(({ tabs }) => tabs.map(({ label }) => label)), ['Overwatch'])
  await vscode.env.clipboard.writeText('')
  await run('overwatch.copyAiBrief')
  assert.match(await vscode.env.clipboard.readText(), /^Nobody has decided yet whether `slug` is overfitted to its tests\./)
  await run('overwatch.registerMcp')
  const { command, args } = JSON.parse(readFileSync(join(ROOT, '.mcp.json'), 'utf8')).mcpServers.overwatch
  const { stdout } = spawnSync(command, args, { input: '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}\n', encoding: 'utf8' })
  assert.equal(JSON.parse(stdout).result.serverInfo.name, 'overwatch')
}

// The scan asks the judge first and gets no answer. The action asks again.
async function judge() {
  const server = await shop.judge((question, count) => (count === 1 ? undefined : shop.reads(question)))
  // The provider comes last, so nobody is asked before the address and the key are there.
  const chosen = { 'judge.model': 'any', 'judge.api_key_env': 'OVERWATCH_TEST_KEY', 'judge.url': server.url, 'judge.provider': 'openai-compat' }
  for (const [name, value] of Object.entries(chosen)) await vscode.workspace.getConfiguration('overwatch').update(name, value, vscode.ConfigurationTarget.Global)
  await until(() => server.asked.length, 1)
  await vscode.window.showTextDocument(CODE)
  await until(async () => (await fixes()).map(({ title }) => title), [TO_JUDGE])
  assert.deepEqual(marked(), HINTED)
  const [{ command, edit }] = await fixes()
  assert.equal(edit, undefined)
  await run(command.command, ...command.arguments)
  await until(marked, REPORTED)
  assert.match(problems()[0].message, /The judge calls it overfitted: It knows both titles\./)
  assert.deepEqual(server.asked, Array(2).fill('/v1/chat/completions Bearer sesame'))
  server.close()
}

// Overwatch only reads the code it checks ([OVERWATCH-DETECT-ONLY]): the files
// hold what this test wrote last, and no document waits to be saved.
async function untouched() {
  assert.equal(readFileSync(CODE.fsPath, 'utf8'), shop.SLUG)
  assert.equal(readFileSync(TESTS.fsPath, 'utf8'), `# A comment.\n${shop.SLUG_TEST}`)
  assert.deepEqual(vscode.workspace.textDocuments.filter(({ isDirty }) => isDirty).map(({ uri }) => uri.fsPath), [])
}

exports.run = async () => {
  for (const step of [marks, buttons, followsTheDisk, handsOver, judge, untouched]) {
    console.log(`in the editor: ${step.name}`)
    await step()
  }
}
