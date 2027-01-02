const fs = require("node:fs");
const path = require("node:path");
const { readFile } = require("node:fs/promises");
const { execFileSync } = require("node:child_process");
const { test, expect, VIEWPORTS, collectProblems, scaledTimeout, executeExample, exampleResult, openInstallation } = require("./helpers");
const hero = require("../src/_data/heroExample.json");
async function verifyHeroExample(page, flavor, source, file) {
  expect(await executeExample(source, file)).toBe(`${hero.output}\n`);
  expect(hero.output).toBe("Welcome, ada@example.com\nTry again later: offline");
  expect(await readFile(path.join(path.dirname(file), "users.txt"), "utf8")).toBe("ada@example.com");
  const ask = flavor === "python" ? "add_user" : "addUser";
  await page.getByRole("button", { name: "Remove database handler" }).click();
  const unhandled = await page.locator(".sources pre:visible").textContent();
  await expect(page.locator(".code-result samp")).toHaveText(`Nothing handles \`Database.${ask}\` at program entry.`);
  await page.getByRole("button", { name: "Restore database handler" }).click();
  await expect(page.locator(".sources pre:visible")).toHaveText(source);
  expect(source).toBe(hero[flavor].join(""));
  expect(unhandled).not.toBe(source);
  expect(await exampleResult(unhandled, path.join(path.dirname(file), "unhandled", path.basename(file))))
    .toContain(`Nothing handles \`Database.${ask}\` at program entry. Put the code that performs it inside a handler for \`Database\` with an arm for \`${ask}\`.`);
}
async function heroBounds(page) {
  return page.evaluate(() => ({ scrollY, boxes:
    [".hero", ".hero-title", ".hero-code .flight-code", ".code-result", ".pillars-grid", "#showcase"].map(selector => {
      const { x, y, width, height } = document.querySelector(selector).getBoundingClientRect();
      return { x, y, width, height };
    }) }));
}
async function scrollSource(source) {
  const page = source.page();
  await source.hover({ position: { x: 20, y: 20 } });
  const before = await page.evaluate(() => scrollY);
  await page.mouse.wheel(0, 200);
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(before);
  expect(await source.evaluate(el => el.scrollTop)).toBe(0);
  await page.evaluate(y => window.scrollTo(0, y), before);
}

test.describe("homepage flight and source examples", () => {
  for (const viewport of VIEWPORTS) {
    test(`homepage keeps a fixed code box when switching flavors @ ${viewport.name}`, async ({ page }) => {
      await page.setViewportSize({ width: viewport.width, height: viewport.height });
      await page.emulateMedia({ reducedMotion: "reduce" });
      await page.goto("/");
      await page.evaluate(() => document.fonts.ready);
      // The whole code box, so reaching for it later never scrolls the page.
      await page.locator("#example-default").scrollIntoViewIfNeeded();
      const initial = await heroBounds(page);
      for (const flavor of ["ml", "python", "default"]) {
        await page.locator(`.flavor-controls [data-flavor="${flavor}"]`).click();
        const source = page.locator(`#example-${flavor}`);
        await expect(source).toBeVisible();
        expect(await heroBounds(page)).toEqual(initial);
        expect(await source.evaluate(el => el.scrollWidth - el.clientWidth)).toBeLessThanOrEqual(2);
        expect(await source.evaluate(el => el.scrollHeight - el.clientHeight)).toBe(0);
        await scrollSource(source);
        expect(await heroBounds(page)).toEqual(initial);
      }
    });
  }
  test("homepage opens in Default flavor with inactive examples out of the layout", async ({ page }) => {
    await page.goto("/");
    await expect(page.locator('.flavor-controls [aria-pressed="true"]')).toHaveText("Default");
    await expect(page.locator("#source-extension")).toHaveText(".osp");
    await expect(page.locator("#example-default")).toBeVisible();
    for (const flavor of ["ml", "python"]) {
      const source = page.locator(`#example-${flavor}`);
      await expect(source).toBeHidden();
      await expect(source).toHaveJSProperty("inert", true);
      expect(await source.evaluate(el => el.offsetHeight)).toBe(await page.locator("#example-default").evaluate(el => el.offsetHeight));
    }
    await page.reload();
    await expect(page.locator('.flavor-controls [aria-pressed="true"]')).toHaveText("Default");
  });

  test("all three flavor examples execute with the displayed output", async ({ page }, testInfo) => {
    await page.goto("/");
    for (const [flavor, extension] of [["default", "osp"], ["ml", "ospml"], ["python", "py"]]) {
      await page.locator(`.flavor-controls button[data-flavor="${flavor}"]`).click();
      const source = page.locator(`#example-${flavor}`);
      await expect(source).toBeVisible();
      const file = testInfo.outputPath(`${flavor}/save.${extension}`);
      const text = await source.textContent();
      await verifyHeroExample(page, flavor, text, file);
      await expect(page.locator("#source-extension")).toHaveText(`.${extension}`);
      await expect(page.locator('.flavor-controls [aria-pressed="true"]')).toHaveAttribute("data-flavor", flavor);
      expect(await page.locator(".hero .code-result samp").textContent()).toBe(hero.output);
    }
  });

  test("the effects guide runs its package-manager test doubles in all three flavors", async ({ page }, testInfo) => {
    await page.goto("/docs/effects/");
    const blocks = page.locator("pre > code.language-osprey, pre > code.language-python, pre > code.language-osprey-ml");
    const tap = (names) => `${names.map((name, i) => `ok ${i + 1} - ${name}\n`).join("")}1..${names.length}\n# tests=${names.length} passed=${names.length} failed=0 skipped=0\n`;
    const [pair, trio] = [tap(["a full disk rolls the manifest back", "a healthy disk writes manifest then lock"]), tap(["a healthy disk installs", "a full disk rolls the manifest back", "a read-only disk changes nothing"])];
    const outputs = [pair, trio, pair, "version = 3\n", "30\n", "locked osprey.toml\nwriting osprey.lock\nunlocked osprey.toml\ninstalled\nstopped: another install holds osprey.toml\n"];
    await expect(blocks).toHaveCount(outputs.length);
    const guideText = (await page.locator("article").innerText()).toLowerCase();
    expect(guideText).not.toContain("control many");
    expect(guideText).not.toContain("replayable");
    for (let i = 0; i < outputs.length; i++) {
      const [lang, source] = [await blocks.nth(i).getAttribute("class"), await blocks.nth(i).textContent()];
      const extension = lang.includes("osprey-ml") ? "ospml" : lang.includes("python") ? "py" : "osp";
      if (outputs[i].rejects) expect(await exampleResult(source, testInfo.outputPath(`effects-${i}.osp`))).toContain(outputs[i].rejects);
      else expect(await executeExample(source, testInfo.outputPath(`effects-${i}.${extension}`))).toBe(outputs[i]);
      if (i === 0) expect(await exampleResult(source.replace("memory(true)(upgrade)", "upgrade()"), testInfo.outputPath("effects-unhandled.osp"))).toContain("Nothing handles `Files.read`, `Files.write` at program entry. Put the code that performs them inside a handler for `Files` with arms for `read` and `write`.");
    }
  });

  test("the Python interop guide's shared snippet runs the same under CPython and Osprey", async ({ page }, testInfo) => {
    await page.goto("/docs/python/");
    const file = testInfo.outputPath("shared.py");
    const output = await executeExample(await page.locator("pre > code.language-python").first().textContent(), file);
    expect(output).toBe("alice: 0 is none\nbob: 12 is low\ncarol: 80 is high\n");
    expect(execFileSync("python3", [file], { encoding: "utf8" })).toBe(output);
    const example = await readFile(path.resolve("../../osprey/examples/python/interop.osp"), "utf8");
    expect(`${await page.locator("pre > code.language-osprey").textContent()}\n`).toBe(example);
  });

  test("the effect handlers post shows what every example prints or the error that rejects it", async ({ page }, testInfo) => {
    await page.goto("/blog/2026-10-05-effect-handlers-you-can-call/");
    const blocks = await page.locator("main pre > code").evaluateAll((codes) =>
      codes.map((code) => ({ lang: code.className, text: code.textContent })));
    const examples = blocks.flatMap((block, i) => (block.lang.includes("language-osprey") ? [{ ...block, shown: blocks[i + 1] }] : []));
    expect(examples).toHaveLength(10);
    for (const [i, { lang, text, shown }] of examples.entries()) {
      expect(shown.lang).toContain("language-text");
      const file = testInfo.outputPath(`handlers-post-${i}.${lang.includes("osprey-ml") ? "ospml" : "osp"}`);
      expect(await exampleResult(text, file)).toBe(`${shown.text.trim()}\n`);
    }
  });

  test("the match guide demonstrates binding scope in both flavors", async ({ page }, testInfo) => {
    await page.goto("/docs/keywords/match/");
    const blocks = page.locator('pre > code.language-osprey, pre > code.language-osprey-ml');
    await expect(blocks).toHaveCount(2);
    for (const [index, extension] of [[0, "osp"], [1, "ospml"]]) {
      const source = await blocks.nth(index).textContent();
      expect(await executeExample(source, testInfo.outputPath(`match.${extension}`))).toBe("2:100 / 100:100\n");
    }
  });

  test("motion starts automatically without a button and resumes when visible", async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "no-preference" });
    await page.goto("/");
    const video = page.locator("#flight-video");
    await expect(page.locator("#motion-toggle")).toHaveCount(0);
    await expect(video).toHaveAttribute("autoplay", "");
    const playbackTimeout = scaledTimeout(10_000);
    await expect.poll(() => video.evaluate((el) => el.readyState), { timeout: playbackTimeout }).toBeGreaterThanOrEqual(2);
    await expect(video).toHaveJSProperty("loop", true);
    const startTime = await video.evaluate(el => el.currentTime);
    await expect.poll(() => video.evaluate((el, start) => {
      const elapsed = el.currentTime - start;
      return elapsed < 0 ? elapsed + el.duration : elapsed;
    }, startTime), { timeout: playbackTimeout }).toBeGreaterThan(0.25);
    expect(await video.evaluate((el) => el.videoWidth)).toBeGreaterThan(0);
    await page.locator("#examples").scrollIntoViewIfNeeded();
    await expect.poll(() => video.evaluate((el) => el.paused)).toBe(true);
    await page.locator(".hero-title").scrollIntoViewIfNeeded();
    await expect.poll(() => video.evaluate((el) => el.paused)).toBe(false);
  });

  test("reduced motion loads the poster without fetching the film", async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" });
    const requests = [];
    const { pendingRequests } = collectProblems(page, "home");
    page.on("request", (request) => { if (/osprey-flight\.(webm|mp4)$/.test(request.url())) requests.push(request.url()); });
    await page.goto("/", { waitUntil: "domcontentloaded" });
    const video = page.locator("#flight-video");
    await page.waitForLoadState("load");
    await expect(page.locator("#motion-toggle")).toHaveCount(0);
    await expect(video).toHaveJSProperty("paused", true);
    await expect(video).toHaveAttribute("poster", /osprey-flight\.png$/);
    await expect.poll(() => pendingRequests.size, "site requests must settle").toBe(0);
    await page.evaluate(() => new Promise((resolve) => requestAnimationFrame(() => requestAnimationFrame(resolve))));
    expect(requests).toEqual([]);
  });

  test("the page works without JavaScript", async ({ browser }) => {
    const context = await browser.newContext({ javaScriptEnabled: false });
    const page = await context.newPage();
    await page.goto("/");
    await expect(page.locator(".hero-title")).toBeVisible();
    await expect(page.locator("#example-default")).toContainText("handle Database");
    await expect(page.locator("#motion-toggle")).toBeHidden();
    await openInstallation(page);
    await expect(page.locator("article pre").first()).toContainText("code --install-extension nimblesite.osprey");
    await context.close();
  });
});

for (const width of [1440, 390]) {
  test(`navigation separates documentation from destinations at ${width}px`, async ({ page }) => {
    await page.setViewportSize({ width, height: 900 });
    await page.goto("/docs/");
    if (width < 900) await page.locator("#mobile-menu-toggle").click();
    const nav = page.locator("#site-navigation");
    await expect(nav.locator("summary", { hasText: "Tools" })).toHaveCount(0);
    for (const [label, url] of [["Examples", "/docs/examples/"], ["Playground", "/playground/"], ["Blog", "/blog/"], ["GitHub", "https://github.com/Nimblesite/osprey"]]) {
      const link = nav.locator(":scope > li > a", { hasText: label });
      await expect(link).toBeVisible();
      await expect(link).toHaveAttribute("href", url);
    }
    await expect(nav.locator(":scope > li > a", { hasText: "Benchmarks" })).toHaveCount(0);
    await expect(nav.locator(":scope > li > a", { hasText: "Credits" })).toHaveCount(0);
    await expect(nav.locator("details, summary")).toHaveCount(0);
    await nav.getByRole("link", { name: "Docs", exact: true }).click();
    await expect(page).toHaveURL(/\/docs\/$/);
  });
}
test("the homepage says what Osprey is for, lists every platform, and has no numbered or duplicated panels", async ({ page }) => {
  await page.goto("/");
  const hero = page.locator(".hero-description");
  for (const phrase of ["programming language for apps, servers and GPU code", "Typed algebraic effects", "dependency injection the compiler checks", "code asks for a database", "handler decides", "mock in your tests", "Perception", "package registry", "GPT-2"]) await expect(hero).toContainText(phrase);
  for (const gone of ["instead of panics", "native LLVM compilation", "One language for"]) await expect(hero).not.toContainText(gone);
  await expect(hero.locator('a[href="/docs/python/#local-llms"]')).toHaveText("GPT-2");
  await expect(page.locator(".target-links a")).toHaveText(["macOS", "Windows", "Linux", "WebAssembly", "iOS", "Android"]);
  for (const href of await page.locator(".target-links a").evaluateAll((links) => links.map((a) => a.getAttribute("href")))) {
    const [route, hash] = href.split("#");
    const response = await page.request.get(route);
    expect(response.status(), href).toBe(200);
    if (hash) expect(await response.text(), href).toContain(`id="${hash}"`);
  }
  expect(await page.locator(".home-eyebrow, .target-index").allTextContents()).not.toContainEqual(expect.stringMatching(/\d\d \//));
  await expect(page.locator(".language-section")).toHaveCount(0);
  await expect(page.locator(".home > section")).toHaveCount(3);
  await expect(hero.locator("p")).toHaveCount(3);
  await expect(page.locator(".home .target-links")).toHaveCount(1);
  await expect(hero).toContainText("phone apps");
  await expect(hero).toContainText("full DAW");
});
test("the hero demonstrates checked effects with a real database and a mock", async ({ page }) => {
  await page.goto("/");
  const effects = page.locator(".hero");
  await expect(effects.locator("#effects")).toHaveText("Typed algebraic effects");
  await expect(effects.locator(".hero-code-caption")).toHaveCount(0);
  await expect(effects.locator(".code-result samp")).toHaveText("Welcome, ada@example.com\nTry again later: offline");
  await expect(effects.locator("#effects")).toHaveAttribute("href", "/docs/effects/");
  const pillars = page.locator("#language .pillars-grid");
  await expect(pillars.locator(".home-eyebrow")).toHaveText(["Safe", "Elegant", "Fast"]);
  await expect(pillars.locator("h3")).toHaveText(["A compiler that checks AI-written code", "Python or TypeScript syntax, native binaries", "Compiled to machine code, with no warm-up"]);
  await expect(effects).not.toContainText("default allocator");
  await expect(effects).not.toContainText("Multi-shot");
  await expect(page.locator("#pillars, .language-grid")).toHaveCount(0);
  for (const href of ["/docs/error-handling/", "/docs/flavors/", "/benchmarks/"]) await expect(pillars.locator(`a[href="${href}"]`), href).toHaveCount(1);
});

// [CI-CODE-RULES] Keep the original journey IDs as the destinations move into the footer and guides.
test("the homepage features Osprey Native, Osprey Packages and Perception after the install strip, each pointing to its own website [REPO-SPLIT]", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#showcase #examples .app-films")).toBeVisible();
  await expect(page.locator("#install, .home-install, #products, #community")).toHaveCount(0);
  await expect(page.locator("main")).not.toContainText("Three products");
  await expect(page.locator("main")).not.toContainText("--install-extension");
  const products = page.locator(".footer-section", { hasText: "Built with Osprey" });
  await expect(products).toHaveCount(1);
  await expect(products.locator('a[href^="https://"]')).toHaveText(["Osprey Native", "Osprey Packages", "Perception"]);
  for (const url of ["https://ospreynative.dev/", "https://packages.ospreylang.dev/", "https://perceptionsynth.studio/"]) {
    await expect(products.locator(`a[href="${url}"]`)).toBeVisible();
    await expect(page.locator(`.home a[href="${url}"]`).first()).toBeVisible();
  }
});
test("the homepage shows Perception, Vigil and Osprey Agent on film, playing only while on screen", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#showcase .app-films")).toBeVisible();
  const section = page.locator("#examples");
  await expect(section.locator("figcaption a")).toHaveText(["Perception", "Vigil", "Osprey Agent"]);
  expect((await section.innerText()).split(/\s+/).filter(Boolean).length, "apps panel words").toBeLessThan(30);
  const films = section.locator("video");
  await expect(films).toHaveCount(3);
  for (const film of await films.all()) {
    await expect(film).toHaveAttribute("aria-label", /\w+ \w+/);
    expect((await page.request.get(await film.getAttribute("poster"))).status()).toBe(200);
    await film.scrollIntoViewIfNeeded();
    await expect.poll(() => film.evaluate((video) => video.currentTime), { timeout: scaledTimeout(20_000) }).toBeGreaterThan(0.3);
    expect(await film.evaluate((video) => video.muted && video.loop && video.videoWidth > 0)).toBe(true);
  }
  await page.locator(".hero-title").scrollIntoViewIfNeeded();
  for (const film of await films.all()) await expect.poll(() => film.evaluate((video) => video.paused)).toBe(true);
});
test("the homepage's app films stay still for readers who ask for less motion", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.goto("/");
  for (const film of await page.locator("#examples video").all()) {
    await film.scrollIntoViewIfNeeded();
    await expect(film).toHaveJSProperty("paused", true);
    await expect(film).not.toHaveAttribute("src", /./);
  }
});
function checkExampleFolders() {
  const { tree, programs } = require("../src/_data/examples.json");
  expect(tree).toBe("https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples");
  const clone = path.resolve(__dirname, "../../../../target/downstream/osprey-examples/src/osprey/examples");
  if (fs.existsSync(clone)) for (const { path: folder } of programs) expect(fs.existsSync(path.join(clone, folder)), folder).toBe(true);
  expect(programs).toHaveLength(12);
  expect(new Set(programs.map(program => program.path)).size).toBe(programs.length);
}
test("the homepage shows six osprey-examples programs and links each to its folder [EXAMPLES-CANARY]", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("link", { name: "See every example" }).click();
  await expect(page).toHaveURL(/\/docs\/examples\/$/);
  checkExampleFolders();
  await checkProgramLinks(page.locator("article"));
});

async function checkProgramLinks(examples) {
  await expect(examples.locator("#programs-to-clone-and-run")).toBeVisible();
  await expect(examples.locator("#run-one")).toBeVisible();
  await expect(examples).toContainText("osprey src/osprey/examples/handlers/handlers.osp --run");
  const links = examples.locator("table tbody a");
  await expect(links).toHaveCount(12);
  const names = ["Clean Architecture to-do", "Git CMS", "Talon Bank server", "Effect handlers", "Graphics scenes", "TUI API browser"];
  expect((await links.allTextContents()).slice(0, 6)).toEqual(names);
  const repo = "https://github.com/Nimblesite/osprey-examples";
  await expect(examples.getByRole("link", { name: "osprey-examples", exact: true }).first()).toHaveAttribute("href", repo);
  const folders = ["cleanarch_todo", "cms", "talon/backend", "handlers", "graphics", "tui"];
  for (const [index, folder] of folders.entries()) {
    await expect(links.nth(index)).toBeVisible();
    await expect(links.nth(index)).toHaveAttribute("href", repo + "/tree/main/src/osprey/examples/" + folder);
  }
}

test("the examples page lists every osprey-examples program under the menu's Examples entry [EXAMPLES-CANARY]", async ({ page }) => {
  const { tree, programs } = require("../src/_data/examples.json");
  await page.goto("/");
  await page.locator("#examples").getByRole("link", { name: "See every example" }).click();
  await expect(page).toHaveURL(/\/docs\/examples\/$/);
  await expect(page.locator("#site-navigation a.active")).toHaveText("Examples");
  const rows = page.locator("article table tbody tr");
  await expect(rows).toHaveCount(12);
  for (const [index, program] of programs.entries()) {
    await expect(rows.nth(index).getByRole("link", { name: program.name, exact: true })).toHaveAttribute("href", `${tree}/${program.path}`);
    await expect(rows.nth(index)).toContainText(program.shows);
  }
});

// The real apps come first, each on film or in a screenshot, before the table of programs.
test("the examples page opens with Perception on film, then Vigil, Flosprey and shadcn, and shows every app", async ({ page }) => {
  await page.goto("/docs/examples/");
  const headings = await page.locator("article h2").allTextContents();
  for (const [index, name] of ["Perception", "Vigil", "Flosprey", "shadcn"].entries()) expect(headings[index]).toContain(name);
  expect(headings.findIndex((heading) => heading.includes("clone and run"))).toBeGreaterThan(7);
  const films = await page.locator("article video").evaluateAll((all) => all.map((video) => [video.querySelector("source").getAttribute("src"), video.getAttribute("poster"), video.getAttribute("aria-label")]));
  expect(films.map(([film]) => path.basename(film, ".mp4"))).toEqual(["perception-bend-a-synth", "osprey-light-orchestra", "vigil-how-to-use", "osprey-wonderous", "osprey-shadcn", "osprey-one-app-three-platforms", "osprey-agent-native", "osprey-gpu-scenes", "osprey-tui"]);
  for (const [film, poster, label] of films) {
    expect(label, film).toBeTruthy();
    for (const file of [film, poster]) expect((await page.request.get(file)).status(), file).toBe(200);
  }
});
test("the examples page shows its screenshots undistorted and links every app", async ({ page }) => {
  await page.goto("/docs/examples/");
  const shots = page.locator('article figure img:not([src*="/wonderous/"])');
  await expect(shots).toHaveCount(2);
  expect(await page.locator('article figure img[src*="/wonderous/"]').evaluateAll((images) => images.map((image) => image.getAttribute("src")))).toEqual(["colosseum", "photos"].map((name) => `/assets/images/wonderous/${name}.webp`));
  // RepoDeck has no licence, so its picture stays in its author's repository.
  await expect(shots.first()).toHaveAttribute("src", "https://raw.githubusercontent.com/abdushakoor12/repodeck/main/docs/screenshot.png");
  for (const shot of await page.locator('article figure img[src^="/"]').all()) {
    await shot.scrollIntoViewIfNeeded();
    expect(await shot.evaluate((image) => image.decode().then(() => image.naturalWidth / image.naturalHeight - image.width / image.height))).toBeCloseTo(0, 1);
  }
  for (const href of ["https://perceptionsynth.studio/", "https://github.com/Nimblesite/vigil", "https://flosprey.dev/", "https://github.com/abdushakoor12/repodeck", "https://ospreynative.dev/shadcn/components/"]) await expect(page.locator(`article a[href="${href}"]`).first(), href).toBeVisible();
});
async function checkPhoneLayout(page, native, width) {
  const video = native.locator("#showcase-video");
  const phones = native.locator(".mobile-gallery img");
  const captures = native.locator(".mobile-gallery .mobile-capture");
  await page.setViewportSize({ width, height: 900 });
  await video.scrollIntoViewIfNeeded();
  const v = await video.boundingBox();
  await checkControls(phones, v, width);
  for (const capture of await captures.all()) {
    const c = await capture.boundingBox();
    expect(c.x >= v.x + v.width || c.y >= v.y + v.height, `phone card clear of the film at ${width}px`).toBe(true);
  }
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth), `no sideways scroll at ${width}px`).toBe(true);
}
async function checkControls(phones, v, width) {
  let overlapping = 0;
  for (const phone of await phones.all()) {
    await expect(phone).toBeVisible();
    const p = await phone.boundingBox();
    if (p.x < v.x + v.width && p.x + p.width > v.x && p.y < v.y + v.height && p.y + p.height > v.y) overlapping += 1;
    expect(p.x > v.x + v.width / 2 + 60 || p.y > v.y + v.height, `play button clear at ${width}px`).toBe(true);
    expect(p.y + p.height < v.y + v.height - 56 || p.y > v.y + v.height || p.x > v.x + v.width, `controls clear at ${width}px`).toBe(true);
  }
  expect(overlapping, `no phone overlaps the film at ${width}px`).toBe(0);
}
test("the homepage presents Osprey Native in one panel with the showcase film and the phone captures", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#targets, #native, #mobile-apps, .deployment-section, .mobile-capabilities")).toHaveCount(0);
  const native = page.locator("section#showcase");
  await expect(page.locator(".home > section").nth(1)).toHaveId("showcase");
  await expect(native.locator("h2")).toContainText("Osprey Native");
  for (const phrase of ["SwiftUI", "WinUI", "Android widgets", "GPU canvas"]) await expect(native.locator(".native-copy")).toContainText(phrase);
  for (const [copy, most] of [[".native-copy p", 15], [".showcase-credits", 12]]) expect((await native.locator(copy).first().innerText()).split(/\s+/).length, `${copy} stays short`).toBeLessThanOrEqual(most);
  await expect(native.locator(".showcase-credits")).toContainText("Kevin MacLeod, CC BY 4.0");
  for (const platform of ["macOS", "Windows", "Linux", "WebAssembly", "iOS", "Android"]) await expect(page.locator(".target-links")).toContainText(platform);
  await expect(native.locator(".mobile-gallery img")).toHaveCount(2);
  for (const width of [1920, 1440, 1280, 1100, 1001, 1000, 768, 390, 320]) await checkPhoneLayout(page, native, width);
  await native.getByRole("link", { name: "Explore Osprey Native" }).click();
  await expect(page).toHaveURL(/\/docs\/apps\/#desktop-and-mobile-apps-osprey-native$/);
  const messaging = fs.readFileSync(path.resolve(__dirname, "../../../../docs/messaging/osprey.md"), "utf8");
  expect(messaging).toContain("## Osprey Native");
  for (const rival of ["Flutter", "React Native", "Compose Multiplatform"]) expect(messaging).toContain(rival);
});
test("the README's effects example runs, and is rejected without its real database", async ({}, testInfo) => {
  const readme = await readFile(path.resolve("../../../README.md"), "utf8");
  const source = readme.match(/```osprey\n([\s\S]*?)\n```/)[1];
  expect(readme).toContain("## Typed algebraic effects: code asks, handlers decide");
  expect(readme).toContain("Osprey has typed effects.");
  expect(readme).not.toMatch(/(?<!typed )algebraic effects|effect system/i);
  expect(await executeExample(source, testInfo.outputPath("readme.osp"))).toBe("welcome\nok 1 - an offline database is reported\n1..1\n# tests=1 passed=1 failed=0 skipped=0\n");
  const unhandled = source.replace(/^ *handle Database \{ addUser email .*\n/m, "");
  expect(unhandled).not.toBe(source);
  expect(await exampleResult(unhandled, testInfo.outputPath("unhandled.osp"))).toContain("Nothing handles `Database.addUser` at program entry");
});
async function expectWonderousShot(page, name) {
  const shot = page.locator(`img[src="/assets/images/wonderous/${name}.webp"]`);
  await shot.scrollIntoViewIfNeeded();
  await expect.poll(() => shot.evaluate((image) => image.complete && image.naturalWidth)).toBe(603);
}
test("the homepage shows the Wonderous film, with its credits and trademark notice", async ({ page }) => {
  await page.goto("/");
  await page.getByRole("link", { name: "See every example" }).click();
  const heading = page.locator("#flosprey-flutter-apps-without-flutters-engine");
  await expect(heading).toContainText("Flutter™ apps");
  await heading.getByRole("link").click();
  await expect(page).toHaveURL(/\/docs\/examples\/#flosprey-flutter-apps-without-flutters-engine$/);
  await expect(page.locator("#flosprey-flutter-apps-without-flutters-engine")).toBeInViewport();
  for (const phrase of ["port of Wonderous by gskinner", "still in progress", "gskinner did not make or endorse this port", "Flutter and the related logo are trademarks of Google LLC. We are not endorsed by or affiliated with Google LLC."]) await expect(page.locator("article")).toContainText(phrase);
  const video = page.locator('figure[data-video="wonderous"] video');
  await video.scrollIntoViewIfNeeded();
  await expect(video).toBeVisible();
  await video.evaluate((element) => { element.muted = true; return element.play(); });
  await expect.poll(() => video.evaluate((element) => element.currentTime)).toBeGreaterThan(0.5);
  for (const name of ["colosseum", "photos"]) await expectWonderousShot(page, name);
});
test("the homepage's effects panel is short and the build panel covers LLMs, maths and bringing Python along", async ({ page }) => {
  await page.goto("/");
  await expect(page.locator("#build, #gpt2, .feature-mark")).toHaveCount(0);
  await expect(page.locator(".hero .sources")).toHaveCount(1);
  await expect(page.locator("#effects")).toBeVisible();
  await page.locator(".hero").getByRole("link", { name: "GPT-2" }).click();
  await expect(page).toHaveURL(/\/docs\/python\/#local-llms$/);
  await expect(page.locator("#local-llms")).toBeInViewport({ timeout: scaledTimeout(15_000) });
  await expect(page.locator("#local-llms")).toContainText("Local LLMs");
  const interop = page.locator('article a[href="#call-python-from-osprey-embed-a-python-library"]').first();
  await expect(interop).toHaveText("Call Python from Osprey");
  await interop.click();
  await expect(page).toHaveURL(/\/docs\/python\/#call-python-from-osprey-embed-a-python-library$/);
  await expect(page.locator("article h1")).toContainText("Python interop");
  await followProofs(page);
});

async function followProofs(page) {
  const maths = page.locator("footer").getByRole("link", { name: "Proofs and Mathematics" });
  await expect(maths).toHaveAttribute("href", "/docs/proofs/");
  await maths.click();
  await expect(page).toHaveURL(/\/docs\/proofs\/$/);
  await expect(page.locator("#where-it-stands")).toBeVisible();
  await expect(page.locator("#where-it-stands a")).toHaveAttribute("href", "#where-it-stands");
}

test("the homepage has just the language and a single app showcase", async ({ page }) => {
  await page.goto("/");
  const panels = page.locator(".home > section");
  await expect(panels).toHaveCount(3);
  await expect(panels.first()).toHaveClass(/home-hero/);
  await expect(panels.nth(1)).toHaveId("showcase");
  await expect(page.locator(".hero-actions a")).toHaveText([/Install Osprey/, /Try Osprey Online/]);
  await expect(page.locator(".status-link")).toContainText("Before 1.0");
  await page.goto("/#language");
  await expect(panels.last()).toHaveId("language");
  await expect(page.locator("#language-title")).toBeInViewport();
  for (const path of ["/benchmarks/", "/docs/package-manager/"]) await expect(panels.last().locator(`a[href="${path}"]`)).toBeVisible();
  await expect(page.locator(".home h1, .home h2")).toHaveCount(3);
  const words = (locator) => locator.evaluate((el) => el.innerText.split(/\s+/).filter(Boolean).length);
  expect(await words(page.locator(".hero-description"))).toBeLessThan(55);
  expect(await words(page.locator(".pillars-grid"))).toBeLessThan(95);
  expect(await words(panels.last()), "one short answer each, not a second pitch").toBeLessThan(240);
  expect(await words(page.locator("#showcase"))).toBeLessThan(95);
});

// Safari draws no tab icon from a 1024-pixel PNG, and every browser asks for
// /favicon.ico whatever the page links: the site serves small square icons.
test("the tab and home-screen icons are small, square and served", async ({ page, request }) => {
  await page.goto("/");
  const sizes = { "/favicon.ico": [16, 32, 48] };
  const icon = await page.locator('link[rel="icon"]').getAttribute("href");
  const touch = await page.locator('link[rel="apple-touch-icon"]').getAttribute("href");
  expect(icon).toMatch(/^\/assets\/images\/favicon-32\.png\?v=[0-9a-f]{12}$/);
  expect(touch).toMatch(/^\/assets\/images\/apple-touch-icon\.png\?v=[0-9a-f]{12}$/);
  for (const [url, width] of [[icon, 32], [touch, 180]]) {
    const png = await (await request.get(url)).body();
    expect(png.readUInt32BE(16), url).toBe(width);
    expect(png.readUInt32BE(20), url).toBe(width);
  }
  const ico = await request.get("/favicon.ico");
  expect(ico.status()).toBe(200);
  const body = await ico.body();
  expect(body.readUInt16LE(2)).toBe(1);
  expect([...Array(body.readUInt16LE(4)).keys()].map((i) => body.readUInt8(6 + 16 * i))).toEqual(sizes["/favicon.ico"]);
});
