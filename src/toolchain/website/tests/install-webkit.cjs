// The iphone-safari project needs Playwright's WebKit, and a developer may have installed only
// Chromium, so install WebKit (and any Linux library it lacks) before the run.
const { execFileSync } = require("node:child_process");
const { resolve } = require("node:path");

module.exports = () => {
  const script = resolve(__dirname, "../../../../scripts/ci/install-playwright.sh");
  execFileSync("bash", [script, "webkit"], { stdio: "inherit" });
};
