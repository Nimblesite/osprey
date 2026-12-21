// The playground is the browser compiler [WASM-BROWSER-COMPILER]: the site's Playground link opens it,
// the old /wasm/compiler/ address leads to it, and running Osprey ML and Dart sends nothing to any
// server, the retired fly.io compiler included. browser-compiler.spec.js covers what it compiles.
const { test, expect, scaledTimeout } = require("./helpers");

/** Every request the page makes that leaves the site, and every compile or run request anywhere. */
function watchServers(page) {
  const seen = [];
  page.on("request", (request) => {
    const url = new URL(request.url());
    const offSite = !["127.0.0.1", "localhost"].includes(url.hostname) && !url.hostname.endsWith("ospreylang.dev");
    const compilerApi = /\/api\/(compile|run)\b/.test(url.pathname) || url.hostname.endsWith("fly.dev");
    if (compilerApi || (offSite && request.resourceType() === "fetch")) seen.push(`${request.method()} ${request.url()}`);
  });
  return seen;
}

async function ready(page) {
  await expect(page.locator("#banner")).toContainText("Compiler ready in your browser", { timeout: scaledTimeout(45_000) });
}

async function runs(page, flavor, filename, source, expected) {
  await page.locator(`#flavor-${flavor}`).click();
  await expect(page.locator(`#flavor-${flavor}`)).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#source-filename")).toHaveText(filename);
  await page.locator("#source-code").fill(source);
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText(expected, { timeout: scaledTimeout(30_000) });
}

test("the site's Playground link opens the browser compiler, which runs ML and Dart with no server", async ({ page }) => {
  const servers = watchServers(page);
  await page.goto("/");
  await page.getByRole("link", { name: "Playground", exact: true }).first().click();
  await expect(page).toHaveURL(/\/playground\/$/);
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Osprey Playground");
  await ready(page);
  await page.context().setOffline(true);
  await runs(page, "ml", "main.ospml", 'double n = n * 2\nprint "ml=${try (double 21) ?: 0}"\n', "ml=42");
  await runs(page, "dart", "main.dart", "void main() {\n  final n = 6 * 7;\n  print('dart=$n');\n}\n", "dart=42");
  await runs(page, "ml", "main.ospml", 'print "back to ML"\n', "back to ML");
  expect(servers).toEqual([]);
});

test("the old browser compiler address leads to the playground", async ({ page }) => {
  await page.goto("/wasm/compiler/");
  await expect(page).toHaveURL(/\/playground\/$/, { timeout: scaledTimeout(10_000) });
  await ready(page);
});

test("the install test runs as a preset in ML, Default and Python, as the old playground's sample did", async ({ page }) => {
  await page.goto("/playground/");
  await ready(page);
  for (const [flavor, filename] of [["ml", "main.ospml"], ["osp", "main.osp"], ["py", "main.py"]]) {
    await page.locator(`#flavor-${flavor}`).click();
    await page.locator("#presets").getByRole("button", { name: "Install (tested)" }).click();
    await expect(page.locator("#source-code")).toHaveValue(/install/);
    await expect(page.locator("#source-filename")).toHaveText(filename);
    await page.locator("#btn-run").click();
    await expect(page.locator("#output-text")).toContainText("ok 3 - a read-only disk changes nothing", {
      timeout: scaledTimeout(30_000),
    });
  }
});

test("a shared link opens on its flavor and source, and Run writes the link", async ({ page }) => {
  const source = "void main() {\n  print('shared=${6 * 7}');\n}\n";
  await page.goto(`/playground/#dart/${encodeURIComponent(source)}`);
  await ready(page);
  await expect(page.locator("#flavor-dart")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#source-code")).toHaveValue(source);
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("shared=42", { timeout: scaledTimeout(30_000) });
  await page.locator("#flavor-ml").click();
  await page.locator("#source-code").fill('print "linked"\n');
  await page.locator("#btn-run").click();
  await expect(page.locator("#output-text")).toContainText("linked", { timeout: scaledTimeout(30_000) });
  expect(decodeURIComponent(new URL(page.url()).hash)).toBe('#ml/print "linked"\n');
});

test("an old playground link opens its Default source, and a malformed link opens the starter", async ({ page }) => {
  const source = 'print("old link")\n';
  await page.goto(`/playground/#${encodeURIComponent(source)}`);
  await ready(page);
  await expect(page.locator("#flavor-osp")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#source-code")).toHaveValue(source);
  await page.goto("/playground/#ml/%E0%A4%A");
  await page.reload();
  await ready(page);
  await expect(page.locator("#flavor-ml")).toHaveAttribute("aria-pressed", "true");
  await expect(page.locator("#source-code")).toHaveValue(/WebAssembly/);
});
