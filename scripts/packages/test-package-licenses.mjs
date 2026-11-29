#!/usr/bin/env node
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import test from 'node:test'
import { fileURLToPath } from 'node:url'

const PACKAGES = fileURLToPath(new URL('../../src/osprey/packages/', import.meta.url))
const CHECKER = fileURLToPath(new URL('./verify-package-licenses.mjs', import.meta.url))
const IGNORES = fileURLToPath(new URL('../../.gitignore', import.meta.url))
const verify = (root) => spawnSync(process.execPath, [join(root, 'scripts/packages/verify-package-licenses.mjs')], { encoding: 'utf8' })

const inFixture = (check) => {
  const root = mkdtempSync(join(tmpdir(), 'osprey-license-test-'))
  try {
    mkdirSync(join(root, 'scripts/packages'), { recursive: true })
    cpSync(CHECKER, join(root, 'scripts/packages/verify-package-licenses.mjs'))
    cpSync(PACKAGES, join(root, 'src', 'osprey', 'packages'), { recursive: true, filter: (path) => !path.includes('/.deslop') })
    // A git checkout with this repository's ignores, as the checker lists packages through git.
    cpSync(IGNORES, join(root, '.gitignore'))
    assert.equal(spawnSync('git', ['init', '-q'], { cwd: root }).status, 0)
    check(root)
  } finally {
    rmSync(root, { recursive: true, force: true })
  }
}

test('reviewed packages retain their MIT grants and scoped material notices', () => inFixture((root) => {
  const result = verify(root)
  assert.equal(result.status, 0, result.stderr)
}))

test('required original attribution cannot be removed while retaining generic license text', () => inFixture((root) => {
  const path = join(root, 'src/osprey/packages/scipy/NOTICE.md')
  const original = readFileSync(path, 'utf8')
  const credit = '(C) Copyright John Maddock 2006.'
  assert.ok(original.includes(credit))
  writeFileSync(path, original.replaceAll(credit, ''))
  assert.notEqual(verify(root).status, 0, 'Missing original copyright must fail the license gate')
}))

test('only NIMBLESITE PTY LTD holds the copyright in a package LICENSE', () => inFixture((root) => {
  const license = join(root, 'src/osprey/packages/numpy/LICENSE')
  const holders = readFileSync(license, 'utf8').match(/^Copyright .*$/gm)
  assert.deepEqual(holders, ['Copyright (c) 2026 NIMBLESITE PTY LTD, Australia'])
  writeFileSync(license, readFileSync(license, 'utf8') + 'Copyright (c) 2026 Another Holder\n')
  assert.notEqual(verify(root).status, 0, 'A second copyright holder must fail the license gate')
}))

test('an API reference does not authorize an unreviewed upstream license copy', () => inFixture((root) => {
  const dir = join(root, 'src/osprey/packages/einops/LICENSES')
  mkdirSync(dir)
  writeFileSync(join(dir, 'unrequired.txt'), 'Unreviewed upstream license text')
  assert.notEqual(verify(root).status, 0)
}))

test('package tooling containers do not become published libraries', () => inFixture((root) => {
  const dir = join(root, 'src/osprey/packages/manager/core')
  mkdirSync(dir, { recursive: true })
  writeFileSync(join(dir, 'osprey.toml'), '[project]\nname = "package-core"\n')
  const result = verify(root)
  assert.equal(result.status, 0, result.stderr)
}))

test('a new package manifest still requires a reviewed license entry', () => inFixture((root) => {
  const dir = join(root, 'src/osprey/packages/new-library')
  mkdirSync(dir)
  writeFileSync(join(dir, 'osprey.toml'), '[package]\nname = "@osprey/new-library"\n')
  assert.notEqual(verify(root).status, 0)
}))

test('a gitignored lay of a split-out package is not one of this repository\'s packages', () => inFixture((root) => {
  writeFileSync(join(root, '.gitignore'), `${readFileSync(join(root, '.gitignore'), 'utf8')}\n/src/osprey/packages/laid/\n`)
  mkdirSync(join(root, 'src/osprey/packages/laid'))
  writeFileSync(join(root, 'src/osprey/packages/laid/osprey.toml'), '[package]\nname = "laid"\n')
  assert.equal(verify(root).status, 0, verify(root).stderr)
  writeFileSync(join(root, '.gitignore'), readFileSync(IGNORES, 'utf8'))
  const tracked = verify(root)
  assert.equal(tracked.status, 1)
  assert.match(tracked.stderr, /Every package needs an entry/)
}))
