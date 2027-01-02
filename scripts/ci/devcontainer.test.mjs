// [CI-LINUX-TOOLS] The dev container is the machine CI runs on: a workflow installs Linux tools only
// through the script the image runs, and both name the same versions.
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { workflowText } from './ci-workflow-text.mjs'

const image = readFileSync('.devcontainer/Dockerfile', 'utf8')
const container = JSON.parse(readFileSync('.devcontainer/devcontainer.json', 'utf8').replace(/^\s*\/\/.*$/gm, ''))
const script = readFileSync('scripts/ci/install-tools.sh', 'utf8')
const ci = workflowText('.github/workflows/ci.yml')
const linuxCi = ['.github/workflows/ci.yml', '.github/workflows/cache-main.yml', '.github/workflows/ci-audit.yml',
  '.github/actions/setup-osprey-compiler/action.yml'].map((file) => [file, workflowText(file)])
const sets = script.match(/^SETS=\(([^)]*)\)$/m)?.[1].split(' ') ?? []
const imageArg = (name) => image.match(new RegExp(`^ARG ${name}=(\\S+)$`, 'm'))?.[1]

test('the image installs every tool set, and every set a workflow names exists', () => {
  assert.match(image, /^RUN scripts\/ci\/install-tools\.sh all /m)
  const named = linuxCi.flatMap(([file, text]) => [...text.matchAll(/install-tools\.sh ([a-z -]+?)(?: \$\{\{ .*)?$/gm)]
    .flatMap(([, names]) => names.trim().split(' ')).map((name) => [file, name]))
  assert.ok(named.length >= 15, 'the sweep read the install steps')
  for (const [file, name] of named) assert.ok(sets.includes(name), `${file}: unknown tool set ${name}`)
  for (const name of sets) assert.match(script, new RegExp(`^    (?:[\\w-]+ \\| )*${name}(?: \\| [\\w-]+)*\\)`, 'm'), name)
})

test('no Linux job installs a tool past the shared scripts', () => {
  for (const [file, text] of linuxCi) assert.doesNotMatch(text, /apt-get|curl |playwright install|gh release download/, file)
})

test('the image and CI name the same Node, Rust and Rust targets', () => {
  assert.equal(imageArg('NODE_VERSION'), ci.match(/^ {2}NODE_VERSION: "(\d+)"$/m)?.[1])
  const pinned = readFileSync('src/toolchain/rust-toolchain.toml', 'utf8').match(/^channel = "([^"]+)"$/m)?.[1]
  assert.equal(imageArg('RUST_VERSION'), pinned)
  for (const [file, text] of linuxCi) {
    for (const [, version] of text.matchAll(/^ +toolchain: (\S+)$/gm)) assert.equal(version, pinned, file)
  }
  const installed = image.match(/--target (\S+)/)?.[1].split(',') ?? []
  const added = [...ci.matchAll(/(?:targets: |rustup target add )(wasm32[\w-]+)/g)].map((match) => match[1])
  assert.ok(added.length >= 2)
  for (const target of added) assert.ok(installed.includes(target), target)
})

test('nothing is installed after the container starts', () => {
  for (const hook of ['onCreateCommand', 'updateContentCommand', 'postCreateCommand', 'postStartCommand', 'postAttachCommand', 'features']) {
    assert.equal(container[hook], undefined, hook)
  }
  const seeded = container.mounts.map((mount) => mount.match(/target=\/workspace\/([^,]+),type=volume$/)?.[1])
  for (const folder of ['target', 'src/toolchain/website/node_modules', 'src/toolchain/vscode-extension/node_modules',
    'src/toolchain/vscode-extension/.vscode-test', 'src/toolchain/benchmarks/proof/tools/.lake']) assert.ok(seeded.includes(folder), folder)
  assert.equal(container.containerEnv?.CLAUDE_CONFIG_DIR, '/home/vscode/.claude')
  assert.ok(container.mounts.some((m) => m.includes('target=/home/vscode/.claude,type=volume')))
})

test('the shared stage is published cleanly and excludes the VS Code test build', () => {
  const [sharedStage, localStage] = image.split(/^FROM shared$/m)
  assert.ok(sharedStage && localStage, 'Dockerfile splits into shared and local stages')
  assert.match(sharedStage, /^FROM ubuntu:\S+ AS base$/m)
  assert.match(sharedStage, /^FROM base AS headless$/m)
  assert.match(sharedStage, /^FROM base AS shared$/m)
  assert.doesNotMatch(sharedStage, /@vscode\/test-electron/, 'VS Code test build stays out of the published shared stage')
  assert.match(localStage, /@vscode\/test-electron/)

  const publishWorkflow = readFileSync('.github/workflows/devcontainer-image.yml', 'utf8')
  assert.match(publishWorkflow, /IMAGE:\s+ghcr\.io\/nimblesite\/osprey-devcontainer/)
  assert.match(publishWorkflow, /--target shared/)
  const triggers = publishWorkflow.match(/^ {6}- (\S+)$/gm)?.map((line) => line.trim().slice(2)) ?? []
  for (const needed of ['.devcontainer/Dockerfile', '.github/workflows/devcontainer-image.yml', 'scripts/ci/install-tools.sh',
    'scripts/ci/apt-update.sh', 'scripts/ci/apt-prefetch.sh', 'src/toolchain/website/package-lock.json',
    'src/toolchain/benchmarks/proof/tools/lean-toolchain']) {
    assert.ok(triggers.includes(needed), `devcontainer-image.yml paths missing ${needed}`)
  }
})

test('the cloud environment installs through the script CI runs, and only in the cloud [CI-LINUX-CLOUD]', () => {
  const setup = readFileSync('.devcontainer/setup.sh', 'utf8')
  assert.match(setup, /bash scripts\/ci\/install-tools\.sh \\\n +shell compiler wasm /)
  assert.doesNotMatch(setup, /GH_TOKEN|_VERSION=/, 'no secret and no second list of versions')
  const guide = readFileSync('CLOUD-SETUP.md', 'utf8')
  assert.match(guide, /-path '\*\/\.devcontainer\/setup\.sh'/)
  assert.match(guide, /\*\*Network access:\*\* choose \*\*Full\*\*/)
  const [{ matcher, hooks: [hook] }] = JSON.parse(readFileSync('.claude/settings.json', 'utf8')).hooks.SessionStart
  assert.equal(matcher, 'startup|resume')
  assert.equal(hook.command, '[ "$CLAUDE_CODE_REMOTE" != true ] || bash "$CLAUDE_PROJECT_DIR/.devcontainer/setup.sh" >&2')
  const agyEnv = JSON.parse(readFileSync('.agents/environment.json', 'utf8'))
  assert.equal(agyEnv.install, 'bash .devcontainer/setup.sh')
  assert.match(setup, /\/etc\/profile\.d\/osprey-env\.sh/, 'persists PATH and env for Google Antigravity Cloud shells')
})
