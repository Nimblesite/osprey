// The example presets and Monaco languages of the playground (/playground/) [WASM-BROWSER-COMPILER].
import { CLOJURE } from "./playground-clojure.js";
import { CALL_A_LIBRARY, CALL_THE_PAGE, EFFECTS, HELLO, LIBRARY_PROJECT, PAGE_PROJECT } from "./playground-examples.js";

/** An example whose one file the site serves from the repository. */
const sample = (label, name, description, more = {}) => ({ label, description, sourceUrl: `/playground/samples/${name}`, ...more });
const database = (extension) => sample("SQLite database", `studio.${extension}`,
  "Sales from an Osprey program, in a SQLite database you can query", { hash: "#example/sqlite" });
const tour = (extension) => sample("Language tour", `hello.${extension}`, "Effects, types, pipelines and collections in one program");

/** The apps drawn by FerroUI, whose main files end in `extension`, with the database between them. */
const apps = (key, extension) => [
  {
    label: "Orrery",
    description: "The solar system in motion: an Osprey Native app compiled in your browser and drawn by FerroUI",
    bundleUrl: BUNDLES[key].orrery,
    entryPath: `main.${extension}`,
  },
  database(extension),
  {
    label: "Counter app",
    description: "An interactive counter compiled in your browser and drawn by FerroUI",
    bundleUrl: BUNDLES[key].counter,
    entryPath: `main.${extension}`,
  },
];

const installTest = (extension) => sample("Test with fakes", `install.test.${extension}`,
  "The package manager's install with three test doubles, from src/osprey/tests/effects/install/");

/** The examples that call C or JavaScript, which Dart does through a module of its own. */
const calls = (key) => [
  { label: "Call the page", code: CALL_THE_PAGE[key], project: key === "dart" ? PAGE_PROJECT(CALL_THE_PAGE[key]) : null },
  {
    label: "Call a library",
    description: "Calls FerroUI's C library, built for the browser, straight from your program",
    code: CALL_A_LIBRARY[key],
    project: key === "dart" ? LIBRARY_PROJECT(CALL_A_LIBRARY[key]) : null,
  },
];

/** The examples every syntax has, written in the one called `key`, whose files end in `extension`. */
const examples = (key, extension) => [
  ...apps(key, extension),
  { label: "Hello", code: HELLO[key] },
  tour(extension),
  installTest(extension),
  { label: "Effects & match", code: EFFECTS[key] },
  ...calls(key),
];

// Written out, for the site build gives each address the version of the file it names.
const BUNDLES = {
  ml: { orrery: "/wasm/build/orrery-ml.json", counter: "/wasm/build/counter-ml.json" },
  dart: { orrery: "/wasm/build/orrery-dart.json", counter: "/wasm/build/counter-dart.json" },
  osp: { orrery: "/wasm/build/orrery-osp.json", counter: "/wasm/build/counter-osp.json" },
  py: { orrery: "/wasm/build/orrery-py.json", counter: "/wasm/build/counter-py.json" },
};

export const FLAVORS = {
  ml: { filename: "main.ospml", language: "osprey", presets: examples("ml", "ospml") },
  dart: { filename: "main.dart", language: "dart", presets: examples("dart", "dart") },
  osp: { filename: "main.osp", language: "osprey", presets: examples("osp", "osp") },
  py: { filename: "main.py", language: "python", presets: examples("py", "py") },
  // Clojure flavor has no projects, effects or C calls, so it has no FerroUI apps, and examples of its own.
  clj: { filename: "main.clj", language: "clojure", presets: [database("clj"), ...CLOJURE, tour("clj")] },
};
