const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const { defineConfig } = require("@vscode/test-cli");
const userDataDir = path.join(os.tmpdir(), `osp-vsix-${process.pid}`);

const fixtureDir = fs.mkdtempSync(path.join(os.tmpdir(), "osp-package-workspace- with spaces-"));
const fixtureProjects = ["first", "second"].map((name) => {
  const project = path.join(fixtureDir, name);
  fs.mkdirSync(project);
  fs.writeFileSync(path.join(project, "osprey.toml"), `[project]\nname = "${name}"\nsource_roots = ["src"]\n`);
  return { path: project };
});
// A type-discipline package with no [project] table: a package, never a Module Explorer project.
const disciplineOnly = path.join(fixtureProjects[1].path, "discipline");
fs.mkdirSync(disciplineOnly);
fs.writeFileSync(path.join(disciplineOnly, "osprey.toml"), '[package]\nname = "@fixture/discipline"\n\n[discipline]\nname = "fixture"\nchecker = "src"\n');
// A gitignored leftover project with a missing source root: never listed by the Module Explorer (#500).
fs.writeFileSync(path.join(fixtureProjects[1].path, ".gitignore"), "gpui/\n");
const ignoredLeftover = path.join(fixtureProjects[1].path, "gpui", "flock");
fs.mkdirSync(ignoredLeftover, { recursive: true });
fs.writeFileSync(path.join(ignoredLeftover, "osprey.toml"), '[project]\nname = "flock"\nsource_roots = ["../../../packages/graphics/src"]\n');
const fixtureWorkspace = path.join(fixtureDir, "packages.code-workspace");
fs.writeFileSync(fixtureWorkspace, JSON.stringify({ folders: fixtureProjects }));
process.once("exit", () => fs.rmSync(fixtureDir, { recursive: true, force: true }));

// The tests that run in the fixture workspace, in this order.
const FIXTURE_TESTS = ["module-explorer", "package-workspace-project", "package-workspace-folders"].map((name) => `${name}.test.js`);
// All others, from Z to A: extension.test.ts stops the language client, so what needs the server has to come before it. A list
// and no pattern, because the order in which a pattern finds files changes with the version of `glob`.
const TESTS = fs.readdirSync(path.join(__dirname, "test/suite"))
  .filter((file) => file.endsWith(".test.ts"))
  .map((file) => file.replace(/\.ts$/, ".js"))
  .filter((file) => !FIXTURE_TESTS.includes(file))
  .sort()
  .reverse();
const compiled = (files) => files.map((file) => `out/test/suite/${file}`);

// CIRCUIT BREAKER (#561): the full titles of the tests that read the split repositories.
const DOWNSTREAM_TESTS = new RegExp("^(" + [
  "native live instance ",
  "native shared panel lifecycle package registry changes produce a fresh application identity",
  "extension bundle completeness ",
  "local package registry server the bundled server serves",
  "local package registry server the start and stop commands run the bundled server",
  "package workspace (real host lifecycle|browser|row host E2E)",
  "package registry setting the package manager refuses every registry",
  "package registry setting a single-project window opens its only project",
  "Module Explorer \\[EDITOR-MODULE-EXPLORER\\] the real package client answers per project",
].join("|") + ")");

// SHAPE MATTERS. `defineConfig` is the identity function, and the loader only
// reads a `coverage` block from the TOP LEVEL: a config object without a
// `tests` key is wrapped as `{ tests: [config] }`, which buries `coverage`
// inside the test entry where nothing ever looks at it. This file used to be
// flat, so every coverage option below — include, exclude, includeAll — was
// silently discarded and c8 ran on its defaults. The gate was reading a number
// that counted the test harnesses (dap-harness, osprey-test-env,
// test-explorer-harness) as product code.
//
// The patterns are absolute-path globs on purpose: @vscode/test-cli forces
// `relativePath = false` on the exclusion matcher to work around an Istanbul
// casing bug, so a bare "out/test/**" is compared against a full path and can
// never match. Every pattern must lead with `**/`.
const config = defineConfig({
  tests: [
    {
      files: compiled(TESTS),
      srcDir: "client/src",
      env: { OSPREY_TEST_USER_DATA: userDataDir },
      version: "stable",
      mocha: {
        ui: "tdd",
        timeout: 10000,
        color: true,
        // Run a focused subset by exporting OSPREY_TEST_GREP (a mocha grep
        // pattern), e.g. OSPREY_TEST_GREP="Debugger E2E Workflows". Unset runs
        // the full suite.
        // CIRCUIT BREAKER (#561): every other run leaves out the tests that need the package
        // manager's binaries or Osprey Native's packages, which CI no longer lays. Delete this
        // when #561 closes.
        ...(process.env.OSPREY_TEST_GREP
          ? { grep: process.env.OSPREY_TEST_GREP }
          : { grep: DOWNSTREAM_TESTS.source, invert: true }),
      },
      launchArgs: ["--disable-extensions", "--disable-workspace-trust", "--remote-debugging-port=0",
        `--user-data-dir=${userDataDir}`],
    },
  ],
  coverage: {
    reporter: ["text-summary", "json-summary", "html"],
    // Product code only. A harness is exercised by definition, so counting it
    // inflates the number the threshold gate reads.
    include: ["**/out/client/src/**/*.js"],
    exclude: ["**/out/test/**", "**/node_modules/**", "**/.vscode-test/**"],
    includeAll: true,
  },
});

config.tests.push({
  ...config.tests[0],
  files: compiled(FIXTURE_TESTS),
  launchArgs: [...config.tests[0].launchArgs, fixtureWorkspace],
});
module.exports = config;
