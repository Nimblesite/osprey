import * as path from "path";
import Mocha from "mocha";

export function run(): Promise<void> {
  // CIRCUIT BREAKER (#561): no package client or Osprey Native application rides in the VSIX
  // until the split repositories build with the new error model. Delete the grep when #561 closes.
  const downstream =
    /^installed VSIX packages (ships the exact package client|every bundled Osprey Native application)/;
  const mocha = new Mocha({
    ui: "tdd",
    timeout: 30000,
    color: true,
    grep: downstream,
    invert: true,
  });
  for (const name of ["signatures", "unused", "implementations", "packages"]) {
    mocha.addFile(path.join(__dirname, `${name}.test.js`));
  }
  return new Promise((resolve, reject) => {
    mocha
      .run((failures) =>
        failures === 0
          ? resolve()
          : reject(new Error(`${failures} installed VSIX tests failed`)),
      )
      .on("fail", (test, error) =>
        process.stderr.write(`\n${test.fullTitle()}\n${error.stack}\n`),
      );
  });
}
