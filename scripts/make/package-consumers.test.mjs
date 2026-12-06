// [PKG-CONSUMERS-BUILD] A package's check also compiles every project built on its source, so a change
// to the package that breaks a consumer fails the package's own target, not only CI's every-program sweep.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { existsSync } from 'node:fs'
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

test('the projects of a laid split repository consume the package too', { skip: !existsSync('target/downstream/perception/.git') && 'Perception is not laid: run make downstream' }, () => {
  // [REPO-SPLIT-CANARY] Perception Studio and its test project, laid at src/studio by `make downstream`.
  // Studio's app takes the released registry packages, so only its source-rooted projects consume the source.
  const signalFlow = consumers('signal_flow')
  const json = consumers('json')
  assert.ok(signalFlow.includes('src/studio/test'), `the Studio test project consumes signal_flow: ${signalFlow}`)
  assert.ok(json.includes('src/studio/test'), `the Studio test project also consumes json: ${json}`)
  for (const list of [signalFlow, json]) assert.ok(!list.includes('src/studio'), `Studio's app uses the registry release, not the source: ${list}`)
})
