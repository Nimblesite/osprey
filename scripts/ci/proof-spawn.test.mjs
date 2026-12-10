// [PROOF-TRUST] scripts/proof/replay.sh runs a gate's theorem replays as a bounded
// pool. A free slot must go to the next theorem as soon as ANY replay ends: a
// pool that waits on its oldest job leaves every other slot idle behind one long
// replay (tco-inline's tailGrowList_two held arc's three other slots for 40 min).
import assert from 'node:assert/strict'
import { spawnSync } from 'node:child_process'
import { mkdtempSync, readFileSync, readdirSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'

const replay = join(process.cwd(), 'scripts', 'proof', 'replay.sh').split('\\').join('/')

// Runs `body` in bash after sourcing replay.sh; each job logs its name as it ends,
// so `ended[name]` is its place in the end order.
const pool = (jobs, body) => {
  const dir = mkdtempSync(join(tmpdir(), 'proof-spawn-')).split('\\').join('/')
  const script = `set -u; source '${replay}'
job() { sleep "$2"; echo "$1" >> '${dir}/log'; return "\${3:-0}"; }
${body}`
  const started = Date.now()
  const run = spawnSync('bash', ['-c', script], { env: { ...process.env, PROOF_JOBS: String(jobs) }, encoding: 'utf8' })
  const log = readdirSync(dir).includes('log') ? readFileSync(join(dir, 'log'), 'utf8') : ''
  const ended = Object.fromEntries(log.trim().split('\n').filter(Boolean).map((name, place) => [name, place]))
  return { status: run.status, stdout: run.stdout, stderr: run.stderr, ended, ms: Date.now() - started }
}

test('a free slot takes the next replay while the oldest is still running', () => {
  const { status, ended, stderr, ms } = pool(2, `spawn job slow 3
for n in a b c d e; do spawn job "$n" 0.2; done
await_all && echo ok`)
  assert.equal(status, 0, stderr)
  assert.deepEqual(Object.keys(ended).sort(), ['a', 'b', 'c', 'd', 'e', 'slow'])
  for (const name of ['a', 'b', 'c', 'd', 'e']) {
    assert.ok(ended[name] < ended.slow, `${name} ended after the slow replay: it queued behind it`)
  }
  assert.equal(ended.slow, 5, 'the slow replay ends last')
  assert.ok(ms < 6000, `the pool took ${ms} ms: the fast replays did not overlap the slow one`)
})

test('the pool never runs more than PROOF_JOBS replays at once', () => {
  const { status, stdout, stderr } = pool(3, `peak=0
probe() { sleep 0.3; }
for n in 1 2 3 4 5 6 7 8 9; do spawn probe; (( \${#proof_pids[@]} > peak )) && peak=\${#proof_pids[@]}; done
await_all; echo "peak=$peak left=\${#proof_pids[@]}"`)
  assert.equal(status, 0, stderr)
  assert.match(stdout, /peak=3 left=0/)
})

test('a failed replay fails await_all whether it was reaped while spawning or at the end', () => {
  const early = pool(2, `spawn job slow 2
spawn job bad 0.1 1
for n in a b c; do spawn job "$n" 0.1; done
await_all; echo "status=$?"`)
  assert.equal(early.status, 0, early.stderr)
  assert.match(early.stdout, /status=1/)
  assert.deepEqual(Object.keys(early.ended).sort(), ['a', 'b', 'bad', 'c', 'slow'])
  const late = pool(4, `spawn job a 0.1; spawn job bad 0.3 1; await_all; echo "status=$?"`)
  assert.match(late.stdout, /status=1/)
  const clean = pool(1, `spawn job a 0.1; spawn job b 0.1; await_all; echo "status=$?"`)
  assert.match(clean.stdout, /status=0/)
  assert.deepEqual(Object.keys(clean.ended).sort(), ['a', 'b'])
})
