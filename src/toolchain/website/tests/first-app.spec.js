// The first-app tutorial, followed as a reader follows it: every block of the page goes where the page
// says, and the app it makes is compiled and run on the page's own statement after each step.
const fs = require("node:fs");
const { test, expect, executeExample, exampleResult } = require("./helpers");

const ANSWER = "City Gym               49.00\nNetflix                15.99\nMeditation App         12.99\nCloud Storage           2.99\n\nEvery month            80.97\nEvery year            971.64\n\nNot a payment: Date,Description,Amount";
const blocks = (page, language) => page.locator(`pre > code.language-${language}`).allTextContents().then((all) => all.map((text) => text.trimEnd()));
const file = (...parts) => `${parts.join("\n\n")}\n`;

/** The page's blocks, and a way to run an app beside the page's statement. */
async function tutorial(page, testInfo) {
  await page.goto("/docs/my-first-app/");
  const [statement, printed] = await blocks(page, "text");
  const run = async (source, execute = executeExample, csv = statement) => {
    fs.mkdirSync(testInfo.outputPath("app"), { recursive: true });
    fs.writeFileSync(testInfo.outputPath("app/statement.csv"), `${csv}\n`);
    return (await execute(source, testInfo.outputPath("app/subscriptions.ospml"))).trimEnd();
  };
  return { statement, printed, code: await blocks(page, "osprey-ml"), run };
}

test("the first app reads the statement, and the compiler asks for the case a reader deletes", async ({ page }, testInfo) => {
  const { statement, code: [main], run } = await tutorial(page, testInfo);
  expect(statement.split("\n")).toHaveLength(23);
  expect(await run(`${main}\n`)).toBe(statement);
  const forgotten = main.split("\n").filter((line) => !line.includes("Error")).join("\n");
  expect(await run(`${forgotten}\n`, exampleResult)).toContain("This match on `Result` has no arm for Error.");
});

test("each later step of the first app prints what the page shows, and the steps make the finished app", async ({ page }, testInfo) => {
  const { printed, code, run } = await tutorial(page, testInfo);
  const [, type, cents, payment, reportAndMain, spending, same, months, rule, names, money, unread, report, finished] = code;
  const main = reportAndMain.slice(reportAndMain.indexOf("main ()"));
  const payments = await run(file(type, cents, payment, reportAndMain));
  expect(payments.split("\n")).toHaveLength(23);
  expect(payments).toContain('Success({ month: "2026-10", payee: "Netflix", cents: 1599 })');
  const found = [type, cents, payment, spending, same, months, rule];
  expect(await run(file(...found, names, main))).toBe("City Gym\nNetflix\nMeditation App\nCloud Storage");
  const app = file(...found, money, unread, report, main);
  expect(app.trimEnd()).toBe(finished);
  expect(printed).toBe(ANSWER);
  expect(await run(app)).toBe(ANSWER);
  expect(await run(app.replace(">= 3", ">= 2"))).toContain("Corner Cafe             6.50");
});

test("the finished app reads the other layouts the page names, and lists what it cannot read", async ({ page }, testInfo) => {
  const { statement, code, run } = await tutorial(page, testInfo);
  const app = `${code.at(-1)}\n`;
  const rows = statement.split("\n").map((line) => line.split(","));
  const swapped = rows.map(([date, payee, amount]) => [date, amount, payee].join(",")).join("\n");
  expect(await run(app.replace("[date, payee, amount]", "[date, amount, payee]"), executeExample, swapped)).toContain("Every year            971.64");
  const dayFirst = rows.map(([date, ...rest]) => [date.split("-").reverse().join("/"), ...rest].join(",")).join("\n");
  expect(await run(app.replace("substring (date, 0, 7)", "substring (date, 3, 10)"), executeExample, dayFirst)).toContain("Every year            971.64");
  const odd = await run(app, executeExample, `${statement}\n2026-12-30,Books, pens,-9.00\n2026-12-31,Parking,-4`);
  expect(odd).toContain("Every year            971.64");
  expect(odd).toContain("Not a payment: 2026-12-30,Books, pens,-9.00\nNot a payment: 2026-12-31,Parking,-4");
  fs.rmSync(testInfo.outputPath("app"), { recursive: true });
});

test("the first app tutorial shows its video first and a screenshot for every run", async ({ page }) => {
  await page.goto("/docs/my-first-app/");
  await expect(page.locator(".prose video source")).toHaveAttribute("src", /osprey-first-app\.mp4/);
  const shots = page.locator('.prose figure img[src*="/guides/first-app-"]');
  await expect(shots).toHaveCount(7);
  for (const shot of await shots.all()) {
    await shot.scrollIntoViewIfNeeded();
    await expect.poll(() => shot.evaluate((img) => img.naturalWidth)).toBe(1440);
  }
  await expect(page.locator(".prose")).not.toContainText("JSON");
});
