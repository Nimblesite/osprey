// [OVERWATCH-VSIX-SIGNALS] The built extension in a real VS Code. The stand-in of
// `extension.test.mjs` cannot run the language client, so only this test shows
// that the editor and the language server understand each other. What it does
// there is in `in-editor.cjs`. It needs a display, such as `xvfb-run -a npm test`.
import assert from 'node:assert/strict'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join, resolve } from 'node:path'
import { test } from 'node:test'
import { fileURLToPath } from 'node:url'
import { downloadAndUnzipVSCode, runTests } from '@vscode/test-electron'

const HERE = dirname(fileURLToPath(import.meta.url))
const EXTENSION = resolve(HERE, '..')
// The Osprey extension tests in the same VS Code, so both share one download.
const DOWNLOADS = resolve(EXTENSION, '../vscode-extension/.vscode-test')

test('the editor marks a finding, follows the files on disk, and its buttons work', async () => {
  const folder = mkdtempSync(join(tmpdir(), 'overwatch-'))
  const workspace = join(folder, 'my shöp')
  mkdirSync(join(workspace, 'src'), { recursive: true })
  mkdirSync(join(workspace, 'tests'))
  writeFileSync(join(workspace, 'tests/test_slug.py'), '# A comment.\ndef test_slug():\n    assert slug("Hello, big wide World") == "one"\n    assert slug("Crème brûlée (2 pcs)") == "two"\n')
  try {
    const status = await runTests({
      vscodeExecutablePath: await downloadAndUnzipVSCode({ version: 'stable', cachePath: DOWNLOADS }),
      extensionDevelopmentPath: EXTENSION,
      extensionTestsPath: join(HERE, 'in-editor.cjs'),
      extensionTestsEnv: { OVERWATCH_TEST_KEY: 'sesame' },
      launchArgs: [workspace, '--disable-extensions', `--user-data-dir=${join(folder, 'data')}`],
    })
    assert.equal(status, 0)
  } finally {
    rmSync(folder, { recursive: true, force: true })
  }
})
