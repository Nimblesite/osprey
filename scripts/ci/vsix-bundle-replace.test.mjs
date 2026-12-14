// [EDITOR-VSIX-BUNDLE-REPLACE] `make _vsix_bundle` runs while an editor still
// has the old bundled compiler open as its language server. Writing the new
// bytes into that same file breaks both sides: macOS kills every later reader
// of it (`cmp` in `_vsix_verify` died with "Code Signature Invalid"), and Linux
// refuses the write with "Text file busy". The bundle must land as a new file
// renamed into place, so the running server keeps the file it started from.
import assert from 'node:assert/strict'
import { copyFileSync, mkdirSync, readFileSync, writeFileSync, appendFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { spawn, spawnSync } from 'node:child_process'
import { test } from 'node:test'
import { nativeArchives, withTempDir } from './ci-bundle-fixture.mjs'

const HOST = 'host-arch'
const BUNDLED = `ext/bin/${HOST}/osprey`

// A project root holding a built compiler, its runtime archives and an older
// bundled compiler that is running, as an editor's language server would be.
const stage = (root) => {
  for (const dir of ['target/release', 'rt', `ext/bin/${HOST}`, '.github']) mkdirSync(join(root, dir), { recursive: true })
  // Two different real programs: the running one, and other bytes for the new build.
  const [sleep, ls] = ['sleep', 'ls'].map((tool) => spawnSync('sh', ['-c', `command -v ${tool}`], { encoding: 'utf8' }).stdout.trim())
  copyFileSync(sleep, join(root, BUNDLED))
  copyFileSync(ls, join(root, 'target/release/osprey'))
  for (const name of nativeArchives) writeFileSync(join(root, 'rt', name), name)
  writeFileSync(join(root, '.github/shipwright.json'), '{}')
  return spawn(join(root, BUNDLED), ['30'], { stdio: 'ignore' })
}

const bundle = (root) => spawnSync('make', ['-f', resolve('scripts/make/extension.mk'), '_vsix_bundle', 'BIN=target/release/osprey', 'EXE=',
  'EXT_DIR=ext', `EXT_PLATFORM=${HOST}`, 'RTB=rt', 'MKDIR=mkdir -p', `NATIVE_RUNTIME_ARCHIVES=${nativeArchives.map((name) => `rt/${name}`).join(' ')}`],
{ cwd: root, encoding: 'utf8' })

// A running .exe cannot be replaced at all on Windows; its bundle is built on a clean runner.
if (process.platform !== 'win32') {
  test('bundling over a compiler that is still running replaces the file and leaves it readable', () => withTempDir('vsix-replace', (root) => {
    const server = stage(root)
    try {
      for (const round of [1, 2, 3]) {
        appendFileSync(join(root, 'target/release/osprey'), ` rebuilt ${round}`)
        const made = bundle(root)
        assert.equal(made.status, 0, `round ${round}: ${made.stdout}${made.stderr}`)
        // The comparison `_vsix_verify` makes, with the tool it uses.
        const same = spawnSync('cmp', ['-s', 'target/release/osprey', BUNDLED], { cwd: root })
        assert.equal(same.signal, null, `round ${round}: the reader of the new bundle was killed`)
        assert.equal(same.status, 0, `round ${round}: the bundle is not the built compiler`)
        assert.deepEqual(readFileSync(join(root, BUNDLED)), readFileSync(join(root, 'target/release/osprey')))
        assert.equal(server.exitCode, null, `round ${round}: the running server died`)
        assert.equal(spawnSync('sh', ['-c', `ls -A ext/bin/${HOST} | wc -l`], { cwd: root, encoding: 'utf8' }).stdout.trim(),
          String(nativeArchives.length + 1), 'no temporary file is left in the bundle')
      }
    } finally { server.kill('SIGKILL') }
  }))
}
