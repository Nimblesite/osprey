// [PKG-CONSUMERS-BUILD] A package's check also compiles every project built on its source, so a change
// to the package that breaks a consumer fails the package's own target, not only CI's every-program sweep.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { test } from 'node:test'

const consumers = (name) =>
  execFileSync('node', ['scripts/make/package-consumers.mjs', '--list', name], { encoding: 'utf8' }).trim().split('\n')

test('consumers are the projects whose source roots include the package source, never the package', () => {
  const json = consumers('json')
  assert.ok(json.includes('src/osprey/examples/cleanarch_todo'), `the Clean Architecture port consumes json: ${json}`)
  assert.ok(json.includes('scripts/hunt'), `the hunt harness consumes json: ${json}`)
  assert.ok(!json.some((dir) => dir.startsWith('src/osprey/packages/json')), 'the package is not its own consumer')
  assert.deepEqual(json, [...new Set(json)].sort(), 'each consumer once, in order')
})
