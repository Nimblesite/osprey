// [FLAVOR-BOUNDARY] The Flavors page explains the concept and runs one program in four flavors; each
// flavor has a page of its own, whose examples compile natively and print what the page shows.
const fs = require("node:fs");
const path = require("node:path");
const { execFileSync } = require("node:child_process");
const { test, expect, expectRedirect, executeExample, exampleResult } = require("./helpers");

async function expectConceptAndLinks(page) {
  const headings = await page.locator(".prose h2").allTextContents();
  expect(headings[0]).toBe("What a flavor is");
  for (const heading of ["One program, four flavors", "Choose a flavor", "Mix flavors in a project", "Converting between flavors"]) expect(headings).toContain(heading);
  for (const name of ["default", "ml", "python", "typescript", "dart", "clojure"]) await expect(page.locator(`.prose table a[href="/docs/${name}/"]`), name).toHaveCount(1);
  const intro = page.locator(".prose p").first();
  for (const phrase of ["syntax flavor", "Default", "ML", "Python", "TypeScript", "Dart", "Clojure"]) await expect(intro).toContainText(phrase);
}

async function expectSameProgramEverywhere(page, testInfo) {
  // Each flavor's Square arm; dropping it must fail with the same shared diagnostic.
  const shapes = [
    ["language-osprey", "shapes.osp", "type Shape = Circle", "    Square { side } => side * side\n"],
    ["language-osprey-ml", "shapes.ospml", "type Shape =", "        Square side => side * side\n"],
    ["language-python", "shapes.py", "@union", "        case Square(side=side):\n            return side * side\n"],
    ["language-ts", "shapes.ts", 'kind: "circle"', '    case "square":\n      return shape.side * shape.side;\n'],
  ];
  for (const [language, name, marker, arm] of shapes) {
    const source = await page.locator(`pre > code.${language}`, { hasText: marker }).first().textContent();
    expect(await executeExample(source, testInfo.outputPath(`shapes/${name}`)), name).toBe("area: 9.0\n");
    expect(source, `${name} has its Square arm`).toContain(arm);
    const rejected = await exampleResult(source.replace(arm, ""), testInfo.outputPath(`missing/${name}`));
    expect(rejected, `${name} without Square`).toContain("This match on `Shape` has no arm for Square. Add the missing arms, or a `_` arm.");
  }
}

async function expectPythonRejections(page, testInfo) {
  // Valid CPython that Osprey refuses: a list with no single element type.
  const source = await page.locator("pre > code.language-python", { hasText: 'row = [42, "Ada", 3.5]' }).textContent();
  const file = testInfo.outputPath("row.py");
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, source);
  expect(execFileSync("python3", [file], { encoding: "utf8" })).toBe("Ada scored 3.5\n");
  const rejected = await exampleResult(source, testInfo.outputPath("osprey/row.py"));
  expect(rejected).toContain("3:6: The types `int` and `string` do not match. Change one side so both have the same type.");
  expect(rejected).toContain("3:6: The types `int` and `float` do not match. Change one side so both have the same type.");
  const fixed = await page.locator("pre > code.language-python", { hasText: "class Row:" }).textContent();
  expect(await executeExample(fixed, testInfo.outputPath("fixed/row.py"))).toBe("Ada scored 3.5\n");
  const account = await page.locator("pre > code.language-python", { hasText: "class Account:" }).textContent();
  expect(await executeExample(account, testInfo.outputPath("account/account.py"))).toBe("log: Alice withdraws 30\nlog: Alice withdraws 300\nAlice now has 70\ndeclined: Alice has only 100\n");
  await expect(page.locator('img[src="/assets/images/guides/python-flavor-static-types.png"]')).toHaveCount(1);
}

async function expectPythonPorts(page) {
  // Imports reach Osprey's ports of Python packages; AI ports link to osprey-ai and core ports live here.
  const text = await page.locator(".prose").innerText();
  for (const name of ["jinja2", "fastapi"]) {
    expect(text, name).toContain(`@osprey/${name}`);
    expect(fs.existsSync(path.resolve(__dirname, `../../../osprey/packages/${name}/src`)), name).toBe(true);
  }
  for (const name of ["numpy", "torch", "transformers", "scipy", "sklearn", "tokenizers", "tiktoken", "safetensors", "faiss", "einops", "pydantic_ai"]) {
    expect(text, name).toContain(`@osprey/${name}`);
    expect(await page.locator(`.prose a[href="https://github.com/Nimblesite/osprey-ai/tree/main/src/osprey/packages/${name}"]`).count(), name).toBeGreaterThanOrEqual(1);
  }
  const imports = await page.locator("pre > code.language-python", { hasText: "from numpy import Array, Errors, Host" }).textContent();
  expect(imports).toContain("from faiss import Flat, Normalize");
  // The LLM section keeps GPT-2 and names the in-progress Qwen model and server.
  await expect(page.locator("#local-llms")).toHaveCount(1);
  for (const phrase of ["GPT-2", "Qwen3.8-27B", "Ollama-compatible server", "local coding model plan"]) expect(text).toContain(phrase);
}

async function expectFlavorPages(page) {
  for (const [name, title] of [["default", "Default flavor"], ["ml", "ML flavor"], ["python", "Python on Osprey"], ["typescript", "TypeScript flavor"], ["dart", "Dart flavor"], ["clojure", "Clojure flavor"]]) {
    await page.goto(`/docs/${name}/`);
    await expect(page.locator("article h1"), name).toContainText(title);
    await expect(page.locator('.docs-nav-desktop a[aria-current="page"]'), name).toHaveAttribute("href", `/docs/${name}/`);
  }
}

async function expectExpressPort(page) {
  await page.goto("/docs/typescript/");
  expect(await page.locator(".prose").innerText(), "express").toContain("@osprey/express");
  expect(fs.existsSync(path.resolve(__dirname, "../../../osprey/packages/express/src")), "express").toBe(true);
  await expect(page.locator('.prose a[href="/docs/tutorials/express-typescript/"]')).toHaveCount(1);
}

test("Flavors page explains flavors, runs one program in all four, and shows Python's rejections and ports", async ({ page }, testInfo) => {
  await page.goto("/docs/flavors/");
  await expectConceptAndLinks(page);
  await expectSameProgramEverywhere(page, testInfo);
  await page.goto("/docs/python/");
  await expectPythonRejections(page, testInfo);
  await expectPythonPorts(page);
  await expectExpressPort(page);
  await expectFlavorPages(page);
  for (const [old, to] of [["/docs/python/flavor/", "/docs/python/"], ["/docs/python/interop/", "/docs/python/"], ["/docs/typescript/flavor/", "/docs/typescript/"]]) await expectRedirect(page.request, old, to);
});

// Every complete example on these pages is followed by the output it prints.
for (const [name, language, extension, count, spec] of [
  ["default", "osprey", "osp", 1, "0003-syntax"],
  ["ml", "osprey-ml", "ospml", 2, "0024-mlflavorsyntax"],
  ["typescript", "ts", "ts", 1, "0054-typescriptflavorsyntax"],
  ["clojure", "clojure", "clj", 1, "0061-clojureflavorsyntax"],
]) {
  test(`${name} flavor page's examples print the output shown, and it links its specification`, async ({ page }, testInfo) => {
    await page.goto(`/docs/${name}/`);
    const blocks = await page.locator(".prose pre > code").evaluateAll((codes) => codes.map((code) => [code.className, code.textContent]));
    const examples = blocks.flatMap(([lang, source], i) => (lang.includes(`language-${language}`) ? [[source, blocks[i + 1][1]]] : []));
    expect(examples).toHaveLength(count);
    for (const [i, [source, shown]] of examples.entries()) {
      expect((await executeExample(source, testInfo.outputPath(`${name}-${i}.${extension}`))).trim()).toBe(shown.trim());
    }
    await expect(page.locator(`.prose a[href="/spec/${spec}/"]`)).not.toHaveCount(0);
    await expect(page.locator('.docs-nav-desktop a[aria-current="page"]')).toHaveAttribute("href", `/docs/${name}/`);
  });
}

test("Clojure page quotes the compiler's refusal and its own unsupported forms are refused", async ({ page }, testInfo) => {
  await page.goto("/docs/clojure/");
  const quoted = await page.locator(".prose pre > code.language-text").last().textContent();
  expect(await exampleResult("(def counter (atom 0))\n", testInfo.outputPath("atom.clj"))).toContain(quoted.trim());
  for (const [form, source] of [["iterate", "(iterate inc 1)"], ["defmacro", "(defmacro m [] 1)"], ["format", '(format "%d" 1)'], ["lazy-seq", "(lazy-seq nil)"], ["pr", "(pr 1)"]]) {
    await expect(page.locator(".prose li code", { hasText: new RegExp(`^${form}$`) }), form).toHaveCount(1);
    expect(await exampleResult(source, testInfo.outputPath(`${form}.clj`)), form).toContain(`does not support \`${form}\``);
  }
});

test("Dart flavor page maps Dart to Osprey, shows dartRun, links the spec and is listed in llms.txt", async ({ page, request }) => {
  await page.goto("/docs/dart/");
  const headings = await page.locator(".prose h2").allTextContents();
  for (const heading of ["How Dart becomes Osprey", "Call Dart from another flavor", "What Dart flavor does not do yet", "Use Dart in a project", "Specification"]) expect(headings).toContain(heading);
  const rows = page.locator(".prose table").first().locator("tbody tr");
  expect(await rows.count()).toBeGreaterThanOrEqual(13);
  for (const cell of ["A record", "A numbered slot in a store", "One union type", "A module", "DartThrow"]) await expect(page.locator(".prose table").first()).toContainText(cell);
  await expect(page.locator("pre > code.language-dart")).toContainText("// osprey: flavor=dart");
  await expect(page.locator("pre > code.language-osprey-ml")).toContainText("dartRun");
  await expect(page.locator("pre > code.language-toml")).toContainText("dart_sources");
  await expect(page.locator('.prose a[href="/spec/0057-dartflavorsyntax/"]')).not.toHaveCount(0);
  const llms = await (await request.get("/llms.txt")).text();
  expect(llms).toContain("Dart flavor: Dart 3 and Flutter code compiled by Osprey");
  expect(llms).toContain("/docs/dart/");
});
