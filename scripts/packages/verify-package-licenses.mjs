#!/usr/bin/env node
// Retain the reviewed license bundle when package source or metadata changes.
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = fileURLToPath(new URL('../../src/osprey/packages/', import.meta.url))
const AUDIT = JSON.parse(readFileSync(join(ROOT, 'license-audit.json'), 'utf8'))
const HOLDER = 'NIMBLESITE PTY LTD, Australia'
const MARKER = '# osprey: flavor=python'
const read = (path) => readFileSync(path, 'utf8')
const digest = (text) => createHash('sha256').update(text).digest('hex')
const requireThat = (ok, message) => { if (!ok) throw new Error(message) }
const filesIn = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((entry) =>
  entry.isDirectory() ? filesIn(join(dir, entry.name)) : [join(dir, entry.name)])

// Packages this repository owns, through git: a gitignored lay of a split-out package (Osprey
// Native's) must not count, or this passes locally what CI fails.
const packageNames = execFileSync('git', ['ls-files', '--cached', '--others', '--exclude-standard', '--', '*/osprey.toml'], { cwd: ROOT, encoding: 'utf8' })
  .split('\n').filter((path) => /^[^./][^/]*\/osprey\.toml$/.test(path))
  .map((path) => path.split('/')[0]).sort()
requireThat(JSON.stringify(packageNames) === JSON.stringify(Object.keys(AUDIT.packages).sort()),
  'Every package needs an entry in src/osprey/packages/license-audit.json')
requireThat(AUDIT.copyright_holder === HOLDER, 'Unexpected Osprey copyright holder')

const verifySource = (dir, manifest, entry) => {
  const sources = manifest.match(/^python_sources = \[(.*)\]$/m)?.[1] ?? ''
  for (const path of [...sources.matchAll(/"([^"]+)"/g)].map((match) => match[1])) {
    // Source checks read lines, so a Windows checkout's CRLF must not hide a marker.
    const source = read(join(dir, path)).replaceAll('\r\n', '\n')
    requireThat(source.startsWith(`${MARKER}\n`), `${dir}/${path}: missing Osprey marker`)
    const requiredNotice = entry.source_notices[path]
    requireThat(!requiredNotice || source.startsWith(`${MARKER}\n${requiredNotice}\n`), `${dir}/${path}: missing material notice`)
  }
}

const verifyUpstream = (dir, upstream, notice) => {
  requireThat(upstream.file.startsWith('LICENSES/') && !upstream.file.includes('..'), 'Invalid upstream license path')
  const text = read(join(dir, upstream.file))
  requireThat(text.length > 20 && digest(text) === upstream.sha256, `${dir}/${upstream.file}: license text changed`)
  requireThat(/^https:\/\/(github\.com|huggingface\.co)\//.test(upstream.repository) && upstream.source.startsWith('https://'),
    `${dir}: missing upstream provenance`)
  requireThat(upstream.basis && upstream.applies_to.length > 0, `${dir}: unsupported third-party license assignment`)
  for (const path of upstream.applies_to) requireThat(existsSync(join(dir, path)), `${dir}/${path}: material not found`)
  for (const credit of upstream.notice_attribution ?? []) {
    requireThat(notice.includes(credit), `${dir}: required original attribution missing: ${credit}`)
  }
}

const verifyPackage = (name) => {
  const dir = join(ROOT, name)
  const entry = AUDIT.packages[name]
  const manifest = read(join(dir, 'osprey.toml'))
  const license = read(join(dir, 'LICENSE'))
  const notice = read(join(dir, 'NOTICE.md'))
  requireThat(manifest.match(/^license = "([^"]+)"$/m)?.[1] === entry.license, `${name}: unreviewed license expression`)
  requireThat(license.includes(HOLDER) && digest(license) === entry.original_license_sha256, `${name}: MIT license changed`)
  requireThat(license.match(/^Copyright .*$/gm)?.every((line) => line.includes(HOLDER)), `${name}: LICENSE names a copyright holder other than ${HOLDER}`)
  requireThat(notice.includes(entry.license) && notice.includes(HOLDER), `${name}: attribution or license summary missing`)
  for (const upstream of entry.upstreams) verifyUpstream(dir, upstream, notice)
  const expected = [...new Set(entry.upstreams.map((upstream) => join(dir, upstream.file)))].sort()
  const actual = existsSync(join(dir, 'LICENSES')) ? filesIn(join(dir, 'LICENSES')).sort() : []
  requireThat(JSON.stringify(actual) === JSON.stringify(expected), `${name}: unreviewed or missing license files`)
  verifySource(dir, manifest, entry)
}

for (const name of packageNames) verifyPackage(name)
console.log(`Package licenses: ${packageNames.length} reviewed packages; MIT holder, scoped material notices and metadata verified.`)
