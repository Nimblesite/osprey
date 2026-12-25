// What `vscode.test.mjs` does inside VS Code. It talks to the editor alone, as
// another extension could, and to a judge that it serves itself.
const assert = require('node:assert/strict')
const { spawnSync } = require('node:child_process')
const { readFileSync, writeFileSync } = require('node:fs')
const { createServer } = require('node:http')
const { join } = require('node:path')
const vscode = require('vscode')

const ROOT = vscode.workspace.workspaceFolders[0].uri.fsPath
const at = (path) => vscode.Uri.file(join(ROOT, path))
const CODE = at('src/slug.py')
const TESTS = at('tests/test_slug.py')
const OVERFITTED = 'def slug(text):\n    if text == "Hello, big wide World":\n        return "one"\n    if text == "Crème brûlée (2 pcs)":\n        return "two"\n    return "-".join(text.lower().split())\n'
const FIXED = 'def slug(text):\n    return "-".join(text.lower().split())\n'
const REASON = 'Every text `slug` decides on is one its own tests pass in: `Hello, big wide World`, `Crème brûlée (2 pcs)`.'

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
const FOUND = ['memorized-inputs: Warning']
const lenses = () => run('vscode.executeCodeLensProvider', CODE)
const titles = async () => (await lenses()).map(({ command }) => command.title)
const inEditor = () => vscode.window.activeTextEditor && [vscode.window.activeTextEditor.document.uri.fsPath, vscode.window.activeTextEditor.selection.active.line]
const texts = async (line) => (await run('vscode.executeHoverProvider', CODE, new vscode.Position(line, 5))).flatMap(({ contents }) => contents.map(({ value }) => value))

async function press(title) {
  const lens = (await lenses()).find(({ command }) => command.title === title)
  assert.ok(lens, `no lens "${title}"`)
  await run(lens.command.command, ...lens.command.arguments)
}

async function marks() {
  await vscode.window.showTextDocument(CODE)
  await until(marked, FOUND)
  const [problem] = problems()
  assert.ok(problem.message.startsWith(REASON), problem.message)
  assert.deepEqual([problem.range.start.line, problem.range.start.character, problem.range.end.character], [0, 0, 'def slug(text):'.length])
  assert.deepEqual(problem.relatedInformation.map(({ location, message }) => [location.uri.fsPath, location.range.start.line, message]), [[TESTS.fsPath, 1, 'The test `test_slug`']])
  // The first line has the mark, so only the others explain it.
  assert.deepEqual(await texts(0), [])
  assert.match((await texts(2)).join('\n'), /^Every text `slug` decides on[^]*`test_slug` in `tests\/test_slug\.py:2`/)
}

async function buttons() {
  await until(titles, ['Overwatch: see the test `test_slug`'])
  await press('Overwatch: see the test `test_slug`')
  await until(inEditor, [TESTS.fsPath, 1])
  await vscode.window.showTextDocument(CODE)
  // VS Code adds fixes of its own.
  const fixes = (await run('vscode.executeCodeActionProvider', CODE, problems()[0].range)).filter(({ title }) => title.includes('`slug`'))
  assert.deepEqual(fixes.map(({ title }) => title), ['Leave `slug` alone, for a reason you write'])
  const [fix] = fixes
  await vscode.workspace.applyEdit(fix.edit)
  assert.equal(vscode.window.activeTextEditor.document.getText(), `# overwatch:ignore \n${OVERFITTED}`)
  await run('undo')
}

// An AI agent writes files, and nobody saves anything in the editor.
async function followsTheDisk() {
  write(CODE, FIXED)
  await until(marked, [])
  await run('workbench.action.closeAllEditors')
  write(CODE, OVERFITTED)
  await until(marked, FOUND)
}

async function handsOver() {
  await run('overwatch.openDashboard')
  await until(() => vscode.window.tabGroups.all.flatMap(({ tabs }) => tabs.map(({ label }) => label)), ['Overwatch'])
  await vscode.env.clipboard.writeText('')
  await run('overwatch.copyAiBrief')
  assert.match(await vscode.env.clipboard.readText(), /^Overwatch reports `slug` as likely overfitted\./)
  await run('overwatch.registerMcp')
  const { command, args } = JSON.parse(readFileSync(join(ROOT, '.mcp.json'), 'utf8')).mcpServers.overwatch
  const { stdout } = spawnSync(command, args, { input: '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}\n', encoding: 'utf8' })
  assert.equal(JSON.parse(stdout).result.serverInfo.name, 'overwatch')
}

// The scan asks the judge first and gets no answer. The lens asks again.
async function judge() {
  const asked = []
  const server = createServer((request, response) => {
    let body = ''
    request.on('data', (part) => (body += part)).on('end', () => {
      asked.push(`${request.url} ${request.headers.authorization}`)
      response.statusCode = asked.length === 1 ? 500 : 200
      const verdict = JSON.stringify({ verdict: 'legitimate', reason: 'It is a list.', permutations: [] })
      response.setHeader('content-type', 'application/json').end(JSON.stringify({ choices: [{ message: { content: verdict } }] }))
    })
  })
  await new Promise((ready) => server.listen(0, '127.0.0.1', ready))
  const chosen = { 'judge.provider': 'openai-compat', 'judge.model': 'any', 'judge.api_key_env': 'OVERWATCH_TEST_KEY', 'judge.url': `http://127.0.0.1:${server.address().port}`, 'judge.mode': 'auto' }
  for (const [name, value] of Object.entries(chosen)) await vscode.workspace.getConfiguration('overwatch').update(name, value, vscode.ConfigurationTarget.Global)
  await until(() => asked.length, 1)
  await vscode.window.showTextDocument(CODE)
  await until(titles, ['Overwatch: see the test `test_slug`', 'Ask the judge'])
  await press('Ask the judge')
  await until(titles, ['Overwatch: see the test `test_slug`', 'Judge: legitimate'])
  await until(marked, ['memorized-inputs: Information'])
  assert.deepEqual(asked, Array(2).fill('/v1/chat/completions Bearer sesame'))
  server.close()
}

exports.run = async () => {
  write(CODE, OVERFITTED)
  for (const step of [marks, buttons, followsTheDisk, handsOver, judge]) {
    console.log(`in the editor: ${step.name}`)
    await step()
  }
}
