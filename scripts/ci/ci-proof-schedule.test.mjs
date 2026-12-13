import assert from 'node:assert/strict'
import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'
import { runKernelSchedule, runSchedule, benchmarkSetup, benchmarkCases, benchmarkIsTooling } from './ci-proof-fixture.mjs'

test('proof kernel schedules all three backends concurrently and retains every check', () => {
  const result = runKernelSchedule()
  assert.equal(result.status, 0, result.stdout + result.stderr)
  assert.equal(result.calls.length, 8)
  for (const memory of ['gc', 'arc', 'wasm32']) {
    assert.ok(result.calls.some(call => call.source === 'src/osprey/examples/proof/kernel' && call.memory === memory))
    assert.ok(result.calls.some(call => call.source === 'src/osprey/examples/proof/kernel/tests' && call.memory === memory))
  }
  assert.equal(result.calls.filter(call => call.source === '.').length, 2)
})

for (const memory of ['gc', 'arc', 'wasm32']) {
  test(`proof scheduling propagates a ${memory} compiler failure`, () => {
    const result = runKernelSchedule({ FIXTURE_FAIL_BACKEND: memory })
    assert.notEqual(result.status, 0)
    assert.match(result.stdout + result.stderr, /Error 17/)
  })
}

test('proof scheduling rejects a successful process with a failed assertion summary', () => {
  const result = runKernelSchedule({ FIXTURE_BAD_TAP: '1' })
  assert.notEqual(result.status, 0)
  assert.match(result.stdout + result.stderr, /failed=1/)
})


test('proof CI freshly builds each backend once, checks both corpora and Unicode, then benchmarks', () => {
  const result = runSchedule('_test_proof_ci')
  assert.equal(result.status, 0, result.stdout + result.stderr)
  const batches = result.calls.filter(call => call.source === 'src/osprey/examples/proof/batch')
  assert.deepEqual(batches.map(call => call.memory).sort(), ['arc', 'gc', 'wasm32'])
  for (const proof of ['ownership-ledger', 'ownership-lowering']) {
    assert.equal(result.calls.filter(call => call.source === proof).length, 1)
  }
  assert.equal(result.calls.length, 18)
  assert.equal(result.calls.at(-1).source, 'benchmark')
})

for (const [failure, code] of [[{ FIXTURE_FAIL_CORPUS: 'lean-core' }, 21],
  [{ FIXTURE_FAIL_OWNERSHIP: 'ledger' }, 25], [{ FIXTURE_FAIL_OWNERSHIP: 'lowering' }, 25]]) {
  test(`proof CI does not benchmark after ${Object.values(failure)[0]} fails`, () => {
    const result = runSchedule('_test_proof_ci', failure)
    assert.notEqual(result.status, 0)
    assert.match(result.stdout + result.stderr, new RegExp(`Error ${code}`))
    assert.ok(!result.calls.some(call => call.source === 'benchmark'))
  })
}


test('files named after proof targets cannot suppress acceptance checks', () => {
  const result = runSchedule('_test_proof_ci', { FIXTURE_STALE_TARGETS: '1' })
  assert.equal(result.status, 0, result.stdout + result.stderr)
  assert.ok(result.calls.some(call => call.source === 'disciplines'))
  assert.ok(result.calls.some(call => call.source === 'ownership-ledger'))
  assert.equal(result.calls.length, 18)
})


test('proof CI passes its selected compiler to the benchmark', () => {
  const result = runSchedule('_test_proof_ci', { FIXTURE_ASSERT_COMPILER: '1' })
  assert.equal(result.status, 0, result.stdout + result.stderr)
})

test('proof benchmark setup honours the explicit compiler path', () => {
  const result = benchmarkSetup('/tmp/selected proof compiler')
  assert.equal(result.status, 0, result.stderr)
  assert.equal(result.stdout, '/tmp/selected proof compiler')
})


test('proof benchmark setup retains the release compiler by default', () => {
  const result = benchmarkSetup()
  assert.equal(result.status, 0, result.stderr)
  assert.equal(result.stdout, `${process.cwd()}/target/release/osprey`)
})

test('proof speed gate selects only speed cases and refuses unrecognised broken directories', () => {
  const cases = benchmarkCases()
  assert.equal(cases.status, 0, cases.stderr)
  assert.deepEqual(cases.stdout.trim().split('\n').sort(), ['m0_identity', 'm1_export'])
  const broken = mkdtempSync(join(tmpdir(), 'osprey-proof-broken-case-'))
  try {
    assert.notEqual(benchmarkIsTooling(broken).status, 0, 'broken empty directory must not be skipped as tooling')
  } finally {
    rmSync(broken, { recursive: true, force: true })
  }
})
