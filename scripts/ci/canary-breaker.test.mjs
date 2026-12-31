import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'

const PERCEPTION = 'the_daw_renderer_exits_one_on_every_failure_and_zero_when_it_writes'

// [REPO-SPLIT-CANARY-BREAKER] Only Perception's test stays out, and only while its canary is tripped.
test('the downstream Rust tests leave out only a tripped canary', () => {
  const [, all] = readFileSync('scripts/make/tests.mk', 'utf8').match(/^RUST_DOWNSTREAM_TESTS := (.+)$/m)
  const names = all.split(' ')
  assert.ok(names.includes(PERCEPTION))
  const tripped = spawnSync('bash', ['scripts/ci/canary-breaker.sh', 'perception']).status === 0
  const run = names.filter((name) => !tripped || name !== PERCEPTION)
  const dry = spawnSync('make', ['-n', '_test_rust_downstream'], { encoding: 'utf8' })
  assert.equal(dry.status, 0, dry.stderr)
  assert.ok(dry.stdout.includes(`--test project_e2e -- ${run.join(' ')} 2>&1`), dry.stdout)
  assert.ok(dry.stdout.includes(`[ "$ran" -eq ${run.length} ]`), dry.stdout)
})
