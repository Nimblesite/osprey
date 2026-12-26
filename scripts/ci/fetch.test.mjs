// [CI-LINUX-TOOLS] One bad answer from a file server costs a retry, not the job: a single 403 for the WASI sysroot
// once failed the Rust suite and the coverage gate behind it. The server is local; the script and curl are real.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'

const installers = ['install-tools.sh', 'install-cargo-llvm-cov.sh', 'install-deslop.sh']

/** Fetches from a server that answers with each status in turn, the last one for good. */
async function fetched(statuses) {
  const root = mkdtempSync(join(tmpdir(), 'fetch-'))
  const file = join(root, 'archive')
  let requests = 0
  const server = createServer((_, response) => {
    const status = statuses[Math.min(requests++, statuses.length - 1)]
    response.writeHead(status).end(status === 200 ? 'the archive' : 'an error page')
  })
  await new Promise((ready) => server.listen(0, '127.0.0.1', ready))
  try {
    const run = spawn('bash', ['scripts/ci/fetch.sh', file, `http://127.0.0.1:${server.address().port}/archive`],
      { env: { ...process.env, no_proxy: '127.0.0.1' }, stdio: 'ignore' })
    const code = await new Promise((done) => run.on('close', done))
    return { code, requests, text: existsSync(file) ? readFileSync(file, 'utf8') : null }
  } finally {
    server.close()
    rmSync(root, { recursive: true, force: true })
  }
}

test('a refused or failing answer is asked again until the archive arrives', { timeout: 30_000 }, async () => {
  for (const status of [403, 503]) {
    assert.deepEqual(await fetched([status, status, 200]), { code: 0, requests: 3, text: 'the archive' }, `${status}`)
  }
})

test('every installer downloads through the one script that retries', () => {
  for (const name of installers) {
    const script = readFileSync(`scripts/ci/${name}`, 'utf8')
    assert.match(script, /fetch\.sh"? "\$/, name)
    assert.doesNotMatch(script, /^[^#]*\bcurl /m, `${name} calls curl past scripts/ci/fetch.sh`)
  }
})
