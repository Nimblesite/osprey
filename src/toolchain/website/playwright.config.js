// Playwright config for the Osprey website end-to-end tests.
// The webServer runs `npm run build` (which regenerates the reference docs from
// the compiler that CI builds first) and serves _site over a tiny static
// server, then the tests run against it.
const { defineConfig, devices } = require("@playwright/test");
const { execFileSync } = require("node:child_process");

function freePort() {
  const source = 'const s = require("node:net").createServer(); s.listen(0, "127.0.0.1", () => { console.log(s.address().port); s.close(); });';
  return Number(execFileSync(process.execPath, ["-e", source], { encoding: "utf8" }).trim());
}

const PORT = Number(process.env.PW_PORT) || freePort();
process.env.PW_PORT = String(PORT);

module.exports = defineConfig({
  testDir: "./tests",
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  retries: 0,
  // A hosted Linux runner has four cores and draws in software, where one running FerroUI app takes about one and a half.
  workers: process.env.CI ? 2 : undefined,
  // Twice Playwright's own on CI, as every wait inside a test is (`scaledTimeout`).
  timeout: process.env.CI ? 60_000 : 30_000,
  reporter: process.env.CI ? [["github"], ["list"]] : "list",
  use: {
    baseURL: `http://localhost:${PORT}`,
    trace: "on-first-retry",
  },
  // [WEBSITE-ASSET-VERSIONS] iPhone Safari is a separate engine: tests tagged
  // @safari also run there, so a Safari-only layout failure turns the suite red.
  globalSetup: require.resolve("./tests/install-webkit.cjs"),
  projects: [
    { name: "chromium", use: { ...devices["Desktop Chrome"] } },
    { name: "iphone-safari", grep: /@safari/, use: { ...devices["iPhone 13"] } },
  ],
  webServer: {
    command: "node tests/serve.cjs",
    url: `http://localhost:${PORT}`,
    timeout: 30_000,
    reuseExistingServer: !process.env.CI,
  },
});
