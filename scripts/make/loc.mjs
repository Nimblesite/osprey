#!/usr/bin/env node
// Counts lines of code per project with cloc and writes docs/contributing/lines-of-code.md.
// Run: make loc [REF=<commit>]. It reads the commit, never the working tree, so one commit always gives one report.
import { spawnSync } from 'node:child_process'
import { mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { dirname, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'

const CLOC = 'cloc@2.12.0-cloc'
const ROOT = resolve(dirname(fileURLToPath(import.meta.url)), '..', '..')
const WORK = resolve(ROOT, 'target/loc')
const TREE = resolve(WORK, 'tree')
const REPORT = 'docs/contributing/lines-of-code.md'

const GENERATED = /\/tree-sitter-[^/]+\/src\/(parser\.c|tree_sitter\/)/
const NOT_CODE = 'Markdown,JSON,SVG,Text,YAML,TOML,CSV,XML,Web Vtt,INI,diff,Mermaid,VSCode Workspace'
/** cloc does not know Osprey. `.td` is typeDiagram here, not TableGen: its comments start with `#`, as make's do. */
const OSPREY = String.raw`Osprey
    filter remove_matches ^\s*//
    filter remove_between_general (* *)
    filter remove_inline //.*$
    extension osp
    extension ospml
    extension ospo
    3rd_gen_scale 1.0
`

/** The first matching area owns a file; the pattern's match is its project. */
const AREAS = [
  ['Packages', /^src\/osprey\/packages\/[^/]+(?=\/)/],
  ['Rust crates', /^src\/toolchain\/crates\/[^/]+(?=\/)/],
  ['C runtime and LLVM shim', /^src\/toolchain\/compiler\/[^/]+(?=\/)/],
  ['Osprey language tests', /^src\/osprey\/tests\/[^/]+(?=\/)/],
  ['Examples', /^src\/osprey\/examples\/[^/]+(?=\/)/],
  ['Benchmarks and proofs', /^src\/toolchain\/benchmarks\/[^/]+(?=\/)/],
  ['Other toolchain', /^src\/toolchain\/[^/]+(?=\/)/],
  ['Scripts', /^scripts\/[^/]+(?=\/)/],
  ['Docs, root and config', /^[^/]+(?=\/)/],
]
const ALL_TEST = /^src\/osprey\/(tests\/|examples\/failscompilation\/|packages\/[^/]+\/hunt\/)|^scripts\/tests\//
const TEST_PATH = /(^|\/)(tests?|[a-z_]+_tests|oracle|acceptance)\/|[._-]tests?[._-]|(^|\/)tests?[._-]|testutil|testkit|testing\.rs$/
/** `osprey test` is a shipped command, so these are not tests. */
const TEST_COMMAND = /osprey-cli\/src\/test_[a-z]+\.rs$/

function run(command, args, options = {}) {
  const done = spawnSync(command, args, { cwd: ROOT, encoding: 'utf8', maxBuffer: 1 << 28, ...options })
  if (done.error) throw done.error
  if (done.status !== 0) throw new Error(`${command} ${args.join(' ')} failed:\n${done.stdout}${done.stderr}`)
  return done.stdout
}

function exportCommit(commit) {
  rmSync(WORK, { recursive: true, force: true })
  mkdirSync(TREE, { recursive: true })
  run('git', ['archive', '--format=tar', '-o', `${WORK}/tree.tar`, commit])
  run('tar', ['-xf', `${WORK}/tree.tar`, '-C', TREE])
  const files = run('git', ['ls-tree', '-r', '-z', '--name-only', commit]).split('\0').filter(Boolean)
  writeFileSync(`${WORK}/files.txt`, files.filter((file) => !GENERATED.test(file)).join('\n'))
  writeFileSync(`${WORK}/osprey.lang`, OSPREY)
}

function countLines() {
  run('npx', ['--yes', CLOC, `--list-file=${WORK}/files.txt`, `--read-lang-def=${WORK}/osprey.lang`,
    '--force-lang=make,td', `--exclude-lang=${NOT_CODE}`, '--skip-uniqueness', '--timeout=0',
    '--by-file', '--json', '--quiet', `--out=${WORK}/cloc.json`], { cwd: TREE })
  const { header, SUM, ...files } = JSON.parse(readFileSync(`${WORK}/cloc.json`, 'utf8'))
  return { total: SUM.code, files: Object.entries(files).map(([path, count]) => classify(path.replace(/^\.\//, ''), count)) }
}

function classify(path, { code, language }) {
  const [area, pattern] = AREAS.find(([, candidate]) => candidate.test(path)) ?? [AREAS.at(-1)[0]]
  const project = pattern ? path.match(pattern)[0] : '(top-level files)'
  const test = ALL_TEST.test(path) || (TEST_PATH.test(path.slice(project.length + 1)) && !TEST_COMMAND.test(path))
  return { area, project, test, code, language: path.endsWith('.td') ? 'typeDiagram' : language }
}

function totals(files, key) {
  const rows = new Map()
  for (const file of files) {
    const row = rows.get(file[key]) ?? { name: file[key], source: 0, test: 0 }
    row[file.test ? 'test' : 'source'] += file.code
    rows.set(file[key], row)
  }
  return [...rows.values()].sort((a, b) => b.source + b.test - a.source - a.test || (a.name < b.name ? -1 : 1))
}

function table(heading, files, key) {
  const rows = totals(files, key)
  const sum = (field) => rows.reduce((total, row) => total + row[field], 0)
  const line = (name, source, test) => `| ${[name, ...[source, test, source + test].map((n) => n.toLocaleString('en-US'))].join(' | ')} |`
  return [`| ${heading} | Non-test | Test | Total |`, '| --- | ---: | ---: | ---: |',
    ...rows.map((row) => line(row.name, row.source, row.test)), line('**Total**', sum('source'), sum('test'))].join('\n')
}

function report(commit, files) {
  const sections = AREAS.map(([area]) => `## ${area}\n\n${table('Project', files.filter((file) => file.area === area), 'project')}`)
  return `# Lines of code

Generated by \`make loc\` from commit \`${commit}\` with \`${CLOC}\`. Do not edit. To reproduce it, run \`make loc REF=${commit}\`.

## Summary

${table('Area', files, 'area')}

${sections.join('\n\n')}

## Languages

${table('Language', files, 'language')}

## What is counted

- Lines of code in tracked files. Blank lines, comments, prose, data files and the generated tree-sitter parsers are excluded.
- Ported and vendored packages are included. \`flutter\` and \`flutter_test\` hold most of the Dart.
- A file is test code by its path, so Rust tests written inside a source file count as non-test.
- cloc has no Osprey support. The script defines it, with \`//\` and \`(* *)\` comments.
`
}

const commit = run('git', ['rev-parse', '--verify', `${process.argv[2] || 'HEAD'}^{commit}`]).trim()
exportCommit(commit)
const { total, files } = countLines()
const counted = files.reduce((sum, file) => sum + file.code, 0)
if (counted !== total) throw new Error(`the projects add up to ${counted} lines, but cloc counted ${total}`)
writeFileSync(resolve(ROOT, REPORT), report(commit, files))
console.log(`${REPORT}: ${total.toLocaleString('en-US')} lines of code at ${commit}`)
