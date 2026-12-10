import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync, mkdtempSync, rmSync, mkdirSync, writeFileSync, cpSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { spawnSync } from 'node:child_process'

function restoreStagedBundle(root, restoreJob) {
  cpSync(join(root, 'src/toolchain/vscode-extension/bin'), join(root, 'extension/bin'), { recursive: true })
  const zipped = spawnSync('zip', ['-qr', 'src/toolchain/vscode-extension/osprey-fixture.vsix', 'extension'], { cwd: root, encoding: 'utf8' })
  assert.equal(zipped.status, 0, zipped.stderr)
  rmSync(join(root, 'extension'), { recursive: true })
  rmSync(join(root, 'src/toolchain/vscode-extension/bin'), { recursive: true })
  const block = restoreJob.split('- name: Restore bundled extension assets\n')[1] ?? ''
  const run = block.match(/^ {8}run: \|\n((?: {10}.*\n)+)/m)?.[1] ?? ''
  assert.notEqual(run, '', 'CI must restore assets from the built VSIX')
  const result = spawnSync('bash', ['-euo', 'pipefail', '-c', run.split('\n').map(line => line.slice(10)).join('\n')], { cwd: root, encoding: 'utf8' })
  assert.equal(result.status, 0, result.stdout + result.stderr)
}

export const nativeArchives = ['fiber_runtime', 'http_runtime'].flatMap(name => ['_ownership', '_gc', '_arc'].map(mode => `lib${name}${mode}.a`))
// Executables carry the host's suffix, as the bundler stages them (osprey.exe on Windows).
export const exe = process.platform === 'win32' ? '.exe' : ''
// [NATIVE-SHM-WASM] A valid module with exported memory and one empty function exported under every
// name a live shared-boundary module exports; packaging checks the names and never executes it.
const boundaryExports = ['_start', 'osprey_app_argument', 'osprey_app_open', 'osprey_app_event', 'osp_native_open',
  'osp_native_frame_commit', 'osp_native_frame_discard', 'osp_native_acquire', 'osp_native_child', 'osp_native_length',
  'osp_native_view', 'osp_native_release', 'malloc', 'free']
const leb = (n) => n < 128 ? [n] : [(n & 127) | 128, ...leb(n >> 7)]
const section = (id, body) => [id, ...leb(body.length), ...body]
const named = (text) => [text.length, ...Buffer.from(text)]
const exportEntries = [...boundaryExports.flatMap(name => [...named(name), 0, 0]), ...named('memory'), 2, 0]
const wasiCommand = Buffer.from([0, 97, 115, 109, 1, 0, 0, 0,
  ...section(1, [1, 96, 0, 0]), ...section(3, [1, 0]), ...section(5, [1, 0, 1]),
  ...section(7, [boundaryExports.length + 1, ...exportEntries]), ...section(10, [1, 2, 0, 11])])

function writeExecutablePayloads(root, platform) {
  const payloads = [['target/release/osprey', `osprey${exe}`], ['target/osprey-pkg', `osprey-pkg${exe}`],
    ['target/osprey-registry', `osprey-registry${exe}`],
    ['target/package-workspace.wasm', 'package-workspace.wasm'],
    ...nativeArchives.map(name => [`src/toolchain/compiler/bin/${name}`, name])]
  for (const dir of ['target/release', 'src/toolchain/compiler/bin', platform, 'src/toolchain/vscode-extension/scripts', 'src/toolchain/vscode-extension/out/client/src/osprey-ui']) mkdirSync(join(root, dir), { recursive: true })
  writeFileSync(join(root, 'src/toolchain/vscode-extension/scripts/verify-package-client.mjs'), readFileSync('src/toolchain/vscode-extension/scripts/verify-package-client.mjs'))
  for (const name of ['wasi', 'wasi-runner', 'wasi-worker']) writeFileSync(join(root, `src/toolchain/vscode-extension/out/client/src/osprey-ui/${name}.js`), 'export {};\n')
  for (const [source, name] of payloads) {
    const bytes = name.endsWith('.wasm') ? wasiCommand : '#!/bin/sh\nexit 97\n'
    for (const file of [source, `${platform}/${name}`]) writeFileSync(join(root, file), bytes, { mode: 0o755 })
  }
}

// [EDITOR-VSIX-WORKBENCH] A stand-in for Osprey Native's deployed workbench release: a boundary module,
// one asset, the host manifest and the release's own digest list, on the ABI the extension source names.
const ABI = 'ab'.repeat(32)
function writeApplicationRelease(root, platform) {
  const extension = join(root, 'src/toolchain/vscode-extension'), app = join(root, platform, 'apps/workbench')
  mkdirSync(join(app, 'workbench'), { recursive: true })
  mkdirSync(join(extension, 'client/src/osprey-ui/generated'), { recursive: true })
  writeFileSync(join(extension, 'client/src/osprey-ui/generated/native-abi.ts'), `export const SHARED_FINGERPRINT = "${ABI}";\n`)
  writeFileSync(join(extension, 'package.json'), JSON.stringify({ contributes: { commands: [{ command: 'osprey.workbench.open' }] } }))
  const files = { 'workbench.wasm': wasiCommand, 'workbench/workbench.css': 'body{}',
    'vscode-host.json': JSON.stringify({ key: 'workbench', command: 'osprey.workbench.open', artifact: 'workbench.wasm', assets: 'workbench' }) }
  for (const [name, bytes] of Object.entries(files)) writeFileSync(join(app, name), bytes)
  const digests = Object.fromEntries(Object.entries(files).map(([name, bytes]) => [name, createHash('sha256').update(bytes).digest('hex')]))
  writeFileSync(join(app, 'bundle.json'), JSON.stringify({ abi: ABI, files: digests }))
}

function writeBundlePayloads(root, platform) {
  writeExecutablePayloads(root, platform)
  writeApplicationRelease(root, platform)
}

export function withTempDir(slug, body) {
  const directory = mkdtempSync(join(tmpdir(), `osprey-${slug}-`))
  try { return body(directory) } finally { rmSync(directory, { recursive: true, force: true }) }
}

export function runStagedBundleFixture(restoreJob, change = () => {}) {
  const host = `${process.platform === 'win32' ? 'win32' : process.platform === 'darwin' ? 'darwin' : 'linux'}-${process.arch === 'arm64' ? 'arm64' : 'x64'}`
  const platform = `src/toolchain/vscode-extension/bin/${host}`
  return withTempDir('staged-bundle', (root) => {
    writeBundlePayloads(root, platform)
    restoreStagedBundle(root, restoreJob)
    change(root, platform)
    return spawnSync('make', ['-f', resolve('scripts/make/extension.mk'), '_vsix_verify',
      'BIN=target/release/osprey', `EXE=${exe}`, 'EXT_DIR=src/toolchain/vscode-extension', `EXT_PLATFORM=${host}`, 'RTB=src/toolchain/compiler/bin',
      `NATIVE_RUNTIME_ARCHIVES=${nativeArchives.map(name => `src/toolchain/compiler/bin/${name}`).join(' ')}`], { cwd: root, encoding: 'utf8' })
  })
}

