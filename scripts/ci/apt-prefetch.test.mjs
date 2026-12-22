// [CI-LINUX-TOOLS] A package mirror that crawls costs seconds, not the job: one connection at 70 kB/s used up a
// ten-minute limit. apt and sudo are stand-ins; the script and its downloads are real.
import assert from 'node:assert/strict'
import { spawn } from 'node:child_process'
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { createServer } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { test } from 'node:test'

const body = Buffer.alloc(1 << 20, 'deb')
const program = (path, text) => { writeFileSync(path, `#!/usr/bin/env bash\n${text}\n`); chmodSync(path, 0o755) }

test('a crawling download is dropped and fetched again into the folder the install reads', { timeout: 60_000 }, async (t) => {
  const root = mkdtempSync(join(tmpdir(), 'apt-prefetch-'))
  const [bin, archives] = [join(root, 'bin'), join(root, 'archives')]
  mkdirSync(bin)
  mkdirSync(archives)
  const seen = { slow: 0, fast: 0 }
  const server = createServer((request, response) => {
    const name = request.url.slice(1, -4)
    seen[name] += 1
    response.writeHead(200, { 'content-length': body.length })
    if (name === 'fast' || seen.slow > 1) return response.end(body)
    const crawl = setInterval(() => response.write('deb'), 500)
    response.on('close', () => clearInterval(crawl))
  })
  await new Promise((ready) => server.listen(0, '127.0.0.1', ready))
  try {
    const uri = (name) => `'http://127.0.0.1:${server.address().port}/${name}.deb' ${name}.deb ${body.length} SHA256:0`
    program(join(bin, 'apt-get'), `[ "$ROOT $*" = "yes --print-uris -qq install -y --flag slow fast" ] || exit 9\ncat <<'URIS'\n${uri('slow')}\n${uri('fast')}\nURIS`)
    program(join(bin, 'sudo'), '[ "$1" != apt-get ] || ROOT=yes exec "$@"\n[ "$1 $2" = "mv -t" ] || exit 9\nto=$3; shift 3; mv "$@" "$to"')
    const run = spawn('bash', ['scripts/ci/apt-prefetch.sh', '--flag', 'slow', 'fast'],
      { detached: true, env: { ...process.env, PATH: `${bin}:${process.env.PATH}`, APT_ARCHIVES: archives } })
    // A download that hangs fails here, with its output, rather than outliving the test and stalling the job.
    t.signal.addEventListener('abort', () => { if (run.exitCode === null) process.kill(-run.pid) })
    let output = ''
    for (const stream of [run.stdout, run.stderr]) stream.on('data', (chunk) => { output += chunk })
    assert.equal(await new Promise((done) => run.on('close', done)), 0, output)
    assert.match(output, /fetched +2 of 2 archives/)
    assert.deepEqual(seen, { slow: 2, fast: 1 }, 'only the crawling download is opened again')
    for (const name of ['slow', 'fast']) {
      assert.ok(existsSync(join(archives, `${name}.deb`)), name)
      assert.ok(readFileSync(join(archives, `${name}.deb`)).equals(body), `${name}: whole and unmixed`)
    }
  } finally {
    server.closeAllConnections()
    server.close()
    rmSync(root, { recursive: true, force: true })
  }
})

test('every tool install downloads through the prefetch, with or without a package cache', () => {
  const tools = readFileSync('scripts/ci/install-tools.sh', 'utf8')
  assert.match(tools, /^ {2}APT_ARCHIVES="\$\{OSPREY_APT_CACHE:-\}" bash scripts\/ci\/apt-prefetch\.sh "\$\{options\[@\]\}"/m)
})
