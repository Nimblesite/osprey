// [CI-SUPPLY-CHAIN] (#571) Two rules every workflow and composite action obeys:
// a third-party action is pinned to a full commit SHA with its version beside
// it, because a tag can be moved to other code after review; and a workflow
// states its token's permissions, so no job runs on the repository default.
import assert from 'node:assert/strict'
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { test } from 'node:test'

const WORKFLOWS = '.github/workflows'
const ACTIONS = '.github/actions'
const workflows = readdirSync(WORKFLOWS).filter((f) => f.endsWith('.yml')).map((f) => join(WORKFLOWS, f))
const actions = readdirSync(ACTIONS).map((d) => join(ACTIONS, d, 'action.yml')).filter(existsSync)
// The workflows a pull request runs: their token reads the repository and nothing else.
const READ_ONLY = ['ci.yml', 'ci-windows.yml', 'ci-audit.yml', 'cache-main.yml'].map((f) => join(WORKFLOWS, f))

const PINNED = /^[\w.-]+\/[\w.\/-]+@[0-9a-f]{40} # \S.*$/
const usesLines = (text) => text.split('\n').map((line) => /^\s*(?:- )?uses: +(.+?)\s*$/.exec(line)?.[1]).filter(Boolean)
export const unpinned = (text) => usesLines(text).filter((ref) => !ref.startsWith('./') && !PINNED.test(ref))
// The block under a top-level `permissions:` key, or undefined when the workflow has none.
export const topPermissions = (text) => /^permissions:\n((?: +.+\n)+)/m.exec(text)?.[1].trim().split(/\n\s*/)

test('every third-party action is pinned to a commit SHA with its version beside it', () => {
  const found = [...workflows, ...actions].flatMap((file) => unpinned(readFileSync(file, 'utf8')).map((ref) => `${file}: ${ref}`))
  assert.deepEqual(found, [])
  assert.ok(workflows.length >= 10 && actions.length >= 4, 'the sweep read the workflows and the composite actions')
})

test('the pin rule rejects tags, branches, short SHAs and a missing version comment', () => {
  const sha = '3d3c42e5aac5ba805825da76410c181273ba90b1'
  const step = (ref) => `    steps:\n      - uses: ${ref}\n      - name: x\n        uses: ${ref}\n`
  for (const ref of ['actions/checkout@v7', 'actions/checkout@v7.0.1', 'actions/checkout@main', `actions/checkout@${sha.slice(0, 12)} # v7.0.1`,
    `actions/checkout@${sha}`, `actions/checkout@${sha} #`, `actions/checkout@${sha.toUpperCase()} # v7.0.1`]) {
    assert.deepEqual(unpinned(step(ref)), [ref, ref], ref)
  }
  for (const ref of [`actions/checkout@${sha} # v7.0.1`, `actions/cache/restore@${sha} # v6.1.0`, './.github/actions/detect-ci-scope',
    './.github/workflows/ci-audit.yml', `superfly/flyctl-actions/setup-flyctl@${sha} # master, node24 runtime`]) {
    assert.deepEqual(unpinned(step(ref)), [], ref)
  }
})

test('every workflow states its token permissions and the pull-request ones only read', () => {
  for (const file of workflows) {
    assert.ok(topPermissions(readFileSync(file, 'utf8')), `${file} has no top-level permissions block`)
  }
  for (const file of READ_ONLY) {
    assert.deepEqual(topPermissions(readFileSync(file, 'utf8')), ['contents: read'], file)
  }
  assert.equal(topPermissions('name: x\non:\n  push:\njobs:\n  a:\n    permissions:\n      contents: write\n'), undefined)
  assert.deepEqual(topPermissions('name: x\npermissions:\n  contents: read\n  id-token: write\njobs:\n'), ['contents: read', 'id-token: write'])
})
