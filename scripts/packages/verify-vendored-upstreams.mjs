#!/usr/bin/env node
// Implements [PACKAGE-LICENSES]: every NOTICE.md that says upstream code is
// "reproduced unchanged" stays true. Each pinned upstream is fetched shallow
// with no blobs (trees only), and every vendored file's `git hash-object
// --no-filters` must equal its upstream blob. A `tree` must also match the
// upstream inventory path for path; `files` checks each local file only, for
// directories that vendor a subset.
import { execFileSync } from 'node:child_process'
import { existsSync, mkdirSync, readFileSync, readdirSync } from 'node:fs'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'

const ROOT = fileURLToPath(new URL('../../', import.meta.url))
const PACKAGES = join(ROOT, 'src/osprey/packages')
const CACHE = join(ROOT, 'target/vendored-upstreams')
// A README carries an Osprey preface, then this rule, then the upstream README unchanged.
const PREFACE_END = '\n---\n\n'

const FLUTTER = { repo: 'https://github.com/flutter/flutter', ref: 'd3dd271dd42ddc96885bbb1a085665a12dd3a290' }
const pkgs = (tag) => ({ repo: 'https://github.com/flutter/packages', ref: `refs/tags/${tag}` })
const GO_ROUTER = pkgs('go_router-v16.3.0')
const URL_LAUNCHER = pkgs('url_launcher-v6.3.3')
const URL_PLATFORM = pkgs('url_launcher_platform_interface-v2.3.2')
const PLUGIN_PLATFORM = pkgs('plugin_platform_interface-v2.1.8')
const WINDOW_SIZE = { repo: 'https://github.com/google/flutter-desktop-embedding', ref: 'eb3964990cf19629c89ff8cb4a37640c7b3d5601' }

const dart = (path) => path.endsWith('.dart')
const any = () => true
const upstreamPackage = (local, upstream, root, extra = []) => [
  { upstream, mode: 'tree', local: `${local}/lib`, path: `${root}/lib`, keep: any },
  { upstream, mode: 'files', local, path: root, only: ['pubspec.yaml', 'AUTHORS', ...extra] },
  { upstream, mode: 'readme', local: `${local}/README.md`, path: `${root}/README.md` },
]

const CHECKS = [
  { upstream: FLUTTER, mode: 'tree', local: 'flutter/lib', path: 'packages/flutter/lib', keep: dart },
  { upstream: FLUTTER, mode: 'tree', local: 'flutter_test/lib', path: 'packages/flutter_test/lib', keep: dart },
  { upstream: FLUTTER, mode: 'files', local: 'flutter_test/tests/material', path: 'packages/flutter/test/material' },
  { upstream: FLUTTER, mode: 'files', local: 'flutter_test/tests/widgets', path: 'packages/flutter/test/widgets' },
  { upstream: FLUTTER, mode: 'files', local: 'flutter_test/tests', path: 'packages/flutter', only: ['LICENSE'] },
  { upstream: FLUTTER, mode: 'files', local: 'flutter', path: '', only: ['AUTHORS'] },
  { upstream: FLUTTER, mode: 'files', local: 'flutter_test', path: '', only: ['AUTHORS'] },
  ...upstreamPackage('go_router', GO_ROUTER, 'packages/go_router'),
  ...upstreamPackage('url_launcher', URL_LAUNCHER, 'packages/url_launcher/url_launcher'),
  ...upstreamPackage('window_size', WINDOW_SIZE, 'plugins/window_size').map((check) =>
    ({ ...check, only: check.only?.filter((name) => name !== 'AUTHORS') })),
  { upstream: URL_PLATFORM, mode: 'files', local: 'url_launcher_platform_interface', path: 'packages/url_launcher/url_launcher_platform_interface',
    osprey: ['NOTICE.md'] },
  { upstream: PLUGIN_PLATFORM, mode: 'files', local: 'plugin_platform_interface', path: 'packages/plugin_platform_interface',
    osprey: ['NOTICE.md'] },
]

const git = (args, cwd) => execFileSync('git', args, { cwd, encoding: 'utf8', maxBuffer: 1 << 28 })
const fail = (message) => { throw new Error(`Vendored upstream source differs: ${message}`) }

// Commit and trees of one pinned ref, no blobs; cached under target/ across runs.
const fetchTrees = ({ repo, ref }) => {
  const dir = join(CACHE, ref.replace(/[^A-Za-z0-9._-]/g, '_'))
  if (!existsSync(join(dir, '.git'))) {
    mkdirSync(dir, { recursive: true })
    git(['init', '--quiet'], dir)
    git(['fetch', '--quiet', '--depth=1', '--filter=blob:none', repo, ref], dir)
    git(['update-ref', 'refs/pinned', 'FETCH_HEAD'], dir)
  }
  return dir
}

// Map of path (relative to `path`) → blob for every file under `path` at the pin.
const upstreamBlobs = (upstream, path, names) => {
  const prefix = path ? `${path}/` : ''
  const specs = names ? names.map((name) => prefix + name) : [path]
  const out = git(['ls-tree', '-r', 'refs/pinned', '--', ...specs], fetchTrees(upstream))
  return new Map(out.split('\n').filter(Boolean).map((line) => {
    const [meta, file] = line.split('\t')
    return [file.slice(prefix.length), meta.split(' ')[2]]
  }))
}

const localFiles = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((entry) =>
  entry.isDirectory() ? localFiles(join(dir, entry.name)) : [join(dir, entry.name)])
const blobOf = (file) => git(['hash-object', '--no-filters', file], ROOT).trim()
const blobOfText = (text) => execFileSync('git', ['hash-object', '--no-filters', '--stdin'], { input: text, encoding: 'utf8' }).trim()

const compare = (label, local, expected) => {
  if (expected === undefined) fail(`${label} has no upstream counterpart`)
  if (blobOf(local) !== expected) fail(`${label} is not byte-identical to upstream`)
}

// Local files under `check.local`, minus the Osprey-authored ones it names.
const vendored = (check, dir) => {
  const osprey = new Set(check.osprey ?? [])
  return localFiles(dir).map((file) => relative(dir, file)).filter((file) => !osprey.has(file)).sort()
}

const checkTree = (check, blobs) => {
  const dir = join(PACKAGES, check.local)
  const actual = vendored(check, dir)
  const wanted = [...blobs.keys()].filter(check.keep).sort()
  if (JSON.stringify(actual) !== JSON.stringify(wanted)) fail(`${check.local} inventory does not match ${check.path}`)
  for (const file of actual) compare(`${check.local}/${file}`, join(dir, file), blobs.get(file))
  return actual.length
}

const checkFiles = (check, blobs) => {
  const dir = join(PACKAGES, check.local)
  const names = check.only ?? vendored(check, dir)
  for (const name of names) compare(`${check.local}/${name}`, join(dir, name), blobs.get(name))
  return names.length
}

const checkReadme = (check, blobs) => {
  const text = readFileSync(join(PACKAGES, check.local))
  const cut = text.indexOf(PREFACE_END)
  if (cut < 0) fail(`${check.local} lacks the Osprey preface rule`)
  if (blobOfText(text.subarray(cut + PREFACE_END.length)) !== blobs.get('README.md')) fail(`${check.local} body is not the upstream README`)
  return 1
}

const MODES = { tree: checkTree, files: checkFiles, readme: checkReadme }

let total = 0
for (const check of CHECKS) {
  const readme = check.mode === 'readme'
  const path = readme ? check.path.replace(/\/?README\.md$/, '') : check.path
  total += MODES[check.mode](check, upstreamBlobs(check.upstream, path, readme ? ['README.md'] : check.only))
}
console.log(`Vendored upstreams: ${total} files blob-identical to their pinned upstream source.`)
