// Client controller for the playground (/playground/) [WASM-BROWSER-COMPILER].
// Compiles Osprey ML (.ospml), Dart (.dart), Default (.osp) and Python (.py) to WebAssembly in a Web Worker,
// executes WASI modules off-thread, runs `osprey_web` apps inside a bounded
// guest worker, and mounts FerroUI on WebAssembly in #ferroui-host.
import { NARROW, monacoEditor, plainEditor } from "/js/playground-editor.js";
import { isDatabase } from "/js/playground-database.js";
import { initSplitter } from "/js/splitter.js";
import { FLAVORS } from "/js/wasm-compiler-presets.mjs";
import { createCompilerRuntime } from "/js/wasm-compiler-runtime.mjs";
import { initTabs } from "/js/tabs.mjs";

const $ = (id) => document.getElementById(id);

const selectTab = initTabs(document.querySelector(".view-tabs"));
const runtime = createCompilerRuntime();
initSplitter($("splitter"), $("playground-main"));
// A phone shows one thing at a time: the code is a tab beside the output.
const narrow = matchMedia(NARROW);
const showCode = () => { if (narrow.matches) selectTab("tab-code"); };
narrow.addEventListener("change", () => selectTab("tab-output"));
const FLAVOR_KEYS = Object.keys(FLAVORS);
const DIAGNOSTIC = /^([^\s:]+):(\d+):(\d+): (.*)$/;
/** What a syntax opens on, and what Reset brings back. */
const starter = (flavor) => FLAVORS[flavor].presets[0];
/** The example that the page's address names, as in /playground/#example/sqlite. */
const linked = FLAVORS.ml.presets.find((preset) => preset.hash === location.hash);
const state = {
  flavor: "ml",
  buffers: Object.fromEntries(FLAVOR_KEYS.map((key) => [key, starter(key).code ?? ""])),
  projects: Object.fromEntries(FLAVOR_KEYS.map((key) => [key, null])),
  shown: Object.fromEntries(FLAVOR_KEYS.map((key) => [key, null])), // the example each syntax has open
  replaced: null, // the project whose file the reader last wrote over, and the text it held
  busy: false,
  opening: null, // the run the page starts by itself, until its app appears or the reader does something first
  loading: null, // the example now downloading: its AbortController, and a promise of whether it is shown
  compiler: { kind: "busy", metric: "loading…", banner: "Getting the compiler ready…" },
};
const edits = {
  onEdit() {
    cancelLoading();
    const before = state.buffers[state.flavor];
    state.buffers[state.flavor] = editor.value();
    leaveProject(before, editor.value());
  },
  onRun: () => execute("run"),
};
let editor = plainEditor($("source-code"), edits);

// A shared link opens the playground on its flavor and source: /playground/#<flavor>/<encoded source>.
// The old playground's links carried Default-flavor source alone; a hash that does not decode opens nothing.
function readHash() {
  if (linked) return null;
  let text;
  try {
    text = decodeURIComponent(location.hash.slice(1));
  } catch {
    return null;
  }
  const slash = text.indexOf("/");
  const flavor = text.slice(0, slash);
  if (slash > 0 && Object.hasOwn(FLAVORS, flavor)) return { flavor, code: text.slice(slash + 1) };
  return text ? { flavor: "osp", code: text } : null;
}

/**
 * One edit that keeps neither the first nor the last line of a project's file, as pasting over all of it does, is the
 * reader's own program: it runs by itself. Undoing the edit brings the project back.
 */
function leaveProject(before, after) {
  const { flavor, replaced } = state;
  const ends = (text) => [text.trim().split("\n").at(0), text.trim().split("\n").at(-1)];
  const [[first, last], [nextFirst, nextLast]] = [ends(before), ends(after)];
  const open = state.projects[flavor] ?? state.shown[flavor];
  if (open && first !== nextFirst && last !== nextLast) {
    state.replaced = { project: state.projects[flavor], shown: state.shown[flavor], text: before };
    state.projects[flavor] = null;
    state.shown[flavor] = null;
  } else if (!open && replaced?.text === after) {
    state.projects[flavor] = replaced.project;
    state.shown[flavor] = replaced.shown;
  }
  $("source-filename").textContent = filename();
  markShown();
}

function writeHash() {
  history.replaceState(null, "", `#${state.flavor}/${encodeURIComponent(editor.value())}`);
}

const filename = () => state.projects[state.flavor]?.entryPath ?? FLAVORS[state.flavor].filename;

/** Puts the current syntax's source and file name on the page. */
function showBuffer() {
  editor.show(state.buffers[state.flavor], FLAVORS[state.flavor].language);
  $("source-filename").textContent = filename();
}

function setStatus(id, baseClass, kind, text) {
  const el = $(id);
  el.className = kind ? `${baseClass} ${kind}` : baseClass;
  el.textContent = text;
}

const setBanner = (kind, text) => setStatus("banner", "playground-message", kind, text);
/** What the page is doing, beside its buttons, and under a spinner over the output while it is busy. */
function setMetrics(kind, text) {
  setStatus("compile-metrics", "playground-status", kind, text);
  $("spinner").hidden = kind !== "busy";
  $("spinner-text").textContent = text;
}

// `note` replaces the banner only when the compiler can run what it talks about.
function showCompiler(note) {
  const { kind, metric, banner } = state.compiler;
  setMetrics(kind, metric);
  setBanner(kind === "err" ? "warn" : kind, kind === "ok" && note ? note : banner);
}

function setOutput(text, isError = false) {
  const el = $("output-text");
  el.className = isError ? "compiler-output is-err" : "compiler-output";
  if (isError) el.replaceChildren(...text.split("\n").filter((line) => line.trim()).map(errorLine));
  else el.textContent = text;
}

/** One line of an error; a diagnostic in the file being edited is a button that goes to its place. */
function errorLine(text) {
  const [, file, line, column, message] = DIAGNOSTIC.exec(text) ?? [];
  const row = document.createElement(file === filename() ? "button" : "span");
  row.className = "error-line";
  if (!file) return Object.assign(row, { textContent: text });
  const place = Object.assign(document.createElement("span"), { className: "error-location", textContent: `${file}:${line}:${column}:` });
  row.append(place, ` ${message}`);
  if (row.type) {
    row.type = "button";
    row.addEventListener("click", () => {
      showCode();
      editor.jumpTo(Number(line), Number(column));
    });
  }
  return row;
}

function showFailure(outputText, metricLabel, bannerText) {
  selectTab("tab-output");
  setOutput(outputText, true);
  setMetrics("err", metricLabel);
  setBanner("warn", bannerText);
}

function setBusy(busy) {
  state.busy = busy;
  $("btn-run").disabled = busy;
  $("btn-compile").disabled = busy;
}

function formatModuleInfo(result) {
  const list = (items, fmt) => (items.length ? items.map(fmt).join("\n") : "  (none)");
  return [
    `Validated WebAssembly module: ${result.byteLength.toLocaleString()} bytes`,
    `Compile time: ${result.compileMs.toFixed(1)} ms`,
    "",
    `Imports (${result.imports.length}):`,
    list(result.imports, (i) => `  ${i.module}.${i.name} (${i.kind})`),
    "",
    `Exports (${result.exports.length}):`,
    list(result.exports, (e) => `  ${e.name} (${e.kind})`),
  ].join("\n");
}

function buildProjectPayload(project, source) {
  if (!project) return null;
  const files = project.files.map(([path, content]) => [path, path === project.entryPath ? source : content]);
  return { manifest: project.manifest, files };
}

/** An app's `[manifest, files]`, edited at `entryPath`, or else at its last file in this syntax outside its packages. */
function parseBundle(raw, entryPath) {
  const [manifest, files] = Array.isArray(raw) ? raw : [];
  if (typeof manifest !== "string" || !Array.isArray(files) || files.length === 0) {
    throw new Error("Project bundle must be [manifest, [[path, source], ...]].");
  }
  const extension = /\.\w+$/.exec(entryPath)[0];
  const entry = files.find(([path]) => path === entryPath)
    ?? files.findLast(([path]) => path.endsWith(extension) && !path.startsWith("packages/"));
  if (!entry) throw new Error(`Project bundle has no ${extension} source file.`);
  return { project: { manifest, files, entryPath: entry[0] }, code: entry[1] };
}

function applyProjectBundle(raw, entryPath, label) {
  const { project, code } = parseBundle(raw, entryPath);
  showSource(code, project);
  showCompiler(label && `Loaded ${label} (${project.files.length} files, editing ${project.entryPath}). Press Run to compile.`);
}

async function fetchPreset(preset, url, signal) {
  const res = await fetch(url, { signal });
  if (!res.ok) throw new Error(`not available on this site (HTTP ${res.status}).`);
  return preset.bundleUrl ? res.json() : res.text();
}

function showPreset(preset, content) {
  if (preset.bundleUrl) return applyProjectBundle(content, preset.entryPath, preset === starter(state.flavor) ? null : preset.label);
  showSource(content);
  showCompiler(`Loaded ${preset.label}. Press Run.`);
}

function showSource(code, project = null) {
  state.projects[state.flavor] = project;
  state.buffers[state.flavor] = code;
  showBuffer();
}

// Whatever the reader does next stops a download or the opening run still under way, so it cannot overwrite their choice.
function cancelLoading() {
  if (!state.loading && !state.opening) return;
  state.loading?.controller.abort();
  if (state.opening) {
    state.opening.stopped = true;
    setBusy(false);
  }
  state.loading = state.opening = null;
  showCompiler("Press Run.");
}

/** Whether the example arrived and is shown. A cancelled one is neither shown nor reported. */
async function presetArrives(preset, url, signal) {
  try {
    const content = await fetchPreset(preset, url, signal);
    if (signal.aborted) return false;
    state.loading = null;
    showPreset(preset, content);
    showAs(preset);
    return true;
  } catch (error) {
    if (signal.aborted) return false;
    state.loading = null;
    const msg = error instanceof Error ? error.message : String(error);
    showFailure(`Could not load ${preset.label}: ${msg}`, "example not loaded", `Could not load ${preset.label}.`);
    return false;
  }
}

function loadPreset(preset) {
  cancelLoading();
  const url = preset.bundleUrl ?? preset.sourceUrl;
  if (!url) {
    showSource(preset.code, preset.project ?? null);
    return showAs(preset);
  }
  setMetrics("busy", "loading…");
  setBanner("", `Loading ${preset.label}…`);
  const controller = new AbortController();
  state.loading = { controller, arrived: presetArrives(preset, url, controller.signal) };
}

// Run belongs to the example the reader picked, so it waits for that download.
async function exampleArrived() {
  if (!state.loading) return true;
  setBusy(true);
  try {
    return await state.loading.arrived;
  } finally {
    setBusy(false);
  }
}

/** Marks the button of the example that is open, and shows what there is to know about it. */
function markShown() {
  const label = state.shown[state.flavor]?.label;
  for (const button of $("presets").children) button.setAttribute("aria-pressed", String(button.textContent === label));
  for (const text of $("about").children) {
    text.hidden = text.dataset.example !== label || (text.dataset.syntax === "clj") !== (state.flavor === "clj");
  }
  $("btn-about").disabled = !label;
  openAbout(false);
}

/** On a phone the text about the example lies over the code, until the reader closes it. */
function openAbout(open) {
  $("about").classList.toggle("is-open", open);
  $("btn-about").setAttribute("aria-expanded", String(open));
  $("btn-about").textContent = open ? "Close" : "About";
}

function showAs(preset) {
  state.shown[state.flavor] = preset;
  markShown();
}

function renderPresets() {
  const buttons = FLAVORS[state.flavor].presets.map((preset) => {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = preset.label;
    if (preset.description) button.title = preset.description;
    button.addEventListener("click", () => {
      showCode();
      loadPreset(preset);
    });
    return button;
  });
  $("presets").replaceChildren(...buttons);
  markShown();
}

function selectFlavor(nextFlavor) {
  if (!Object.hasOwn(FLAVORS, nextFlavor)) return;
  cancelLoading();
  state.buffers[state.flavor] = editor.value();
  state.flavor = nextFlavor;
  showFlavor();
  showCode();
}

function showFlavor(opensOn = starter(state.flavor)) {
  for (const key of FLAVOR_KEYS) $(`flavor-${key}`).setAttribute("aria-pressed", String(key === state.flavor));
  renderPresets();
  showBuffer();
  if (!state.buffers[state.flavor]) loadPreset(opensOn);
}

/** Opens the App tab, unless the page started this run by itself and the reader is at the code. */
function showApp(status) {
  if (!state.opening || $("tab-code").getAttribute("aria-selected") !== "true") selectTab("tab-ferroui");
  state.opening = null;
  $("ferroui-status").textContent = status;
}

/** Runs a program on FerroUI, and says whether it drew an app. One that only calls the library has an output instead. */
async function mountsApp(result, filename, uiTarget) {
  showApp("Mounting FerroUI WebAssembly host…");
  if (!(await runtime.mountFerroUi(result, uiTarget))) return false;
  $("ferroui-status").textContent = `FerroUI running (${result.byteLength.toLocaleString()} bytes Wasm).`;
  setMetrics("ok", `compiled in ${result.compileMs.toFixed(0)} ms · FerroUI live`);
  setBanner("ok", `Compiled ${filename} and mounted FerroUI on WebAssembly.`);
  return true;
}

async function showsDatabase(output) {
  showApp("Loading SQLite…");
  await runtime.showDatabase(output, $("ferroui-host")).catch((error) => {
    $("ferroui-status").textContent = "SQLite did not load. The Output tab says why.";
    throw error;
  });
  $("ferroui-status").textContent = "SQLite runs in this page, on the rows the program printed.";
}

async function handleRunResult(result, filename) {
  let stdout = "";
  const onStdout = (chunk) => setOutput(stdout += chunk);
  const uiTarget = {
    hostElement: $("ferroui-host"),
    stage: $("ferroui-stage"),
    onStdout,
    onSceneFrame: ({ frameCount, opCount, texts }) => {
      const preview = texts.slice(0, 4).join(" · ");
      $("ferroui-status").textContent = `Live UI frame #${frameCount} (${opCount} ops): ${preview}`;
    },
  };

  if (result.mode === "compile") {
    selectTab("tab-wasm");
    setOutput(`Compilation succeeded (${result.byteLength.toLocaleString()} bytes Wasm).`);
    setMetrics("ok", `compiled in ${result.compileMs.toFixed(0)} ms · ${result.byteLength.toLocaleString()} B`);
    setBanner("ok", `Compiled ${filename} to ${result.byteLength.toLocaleString()} bytes of validated WebAssembly.`);
    return;
  }
  if (result.mode === "web-app") {
    showApp("Starting bounded Osprey Web app worker…");
    const info = await runtime.runWebApp(result, uiTarget);
    if (!stdout) setOutput(info.frames ? `Rendered ${info.frames} frame(s).` : "(web app started)");
    if (!info.isSceneApp) {
      $("ferroui-status").textContent = `Received ${info.frames} osprey_web message(s) (${result.byteLength.toLocaleString()} bytes Wasm).`;
    }
    setMetrics("ok", `compiled ${result.compileMs.toFixed(0)} ms · ${info.isSceneApp ? "UI live" : "web app live"}`);
    setBanner("ok", `Compiled and started ${filename} in a bounded browser worker.`);
    return;
  }
  if (result.mode === "host" && await mountsApp(result, filename, uiTarget)) return;
  runtime.stopGuest("Switched to console run.");
  $("ferroui-status").textContent = "This program drew nothing. What it printed is in the Output tab.";
  setOutput(result.output || stdout || "(program produced no output)");
  if (isDatabase(result.output ?? "")) await showsDatabase(result.output);
  else selectTab("tab-output");
  const ran = result.runMs === undefined ? "" : `ran ${result.runMs.toFixed(1)} ms · `;
  setMetrics("ok", `compiled ${result.compileMs.toFixed(0)} ms · ${ran}${result.byteLength.toLocaleString()} B`);
  setBanner("ok", `Compiled and ran ${filename} in your browser.`);
}

/** Runs what the page opened on, unless the reader has already done something. */
async function runOpening() {
  const { opening } = state;
  if (!opening || !(state.loading || state.shown[state.flavor])) return;
  const focused = document.activeElement;
  await execute("run", opening);
  // The app takes the keyboard as it starts; nobody pressed anything, so it goes back.
  if (document.activeElement?.tagName === "IFRAME") {
    document.activeElement.blur();
    focused?.focus({ preventScroll: true });
  }
  if (state.opening === opening) state.opening = null;
}

/** What the compiler gets: the source in the editor, with the other files of its project. */
function jobFor(action) {
  const activeProject = state.projects[state.flavor];
  const source = editor.value();
  state.buffers[state.flavor] = source;
  if (!activeProject) writeHash();
  return { type: action, filename: filename(), source, project: buildProjectPayload(activeProject, source) };
}

async function compileAndShow(job, opening) {
  let failed = "Compilation failed for";
  try {
    const result = await runtime.callCompiler(job);
    if (opening?.stopped) return;
    $("wasm-meta").textContent = formatModuleInfo(result);
    failed = "Could not run";
    await handleRunResult(result, job.filename);
  } catch (error) {
    if (opening?.stopped) return;
    showFailure(error instanceof Error ? error.message : String(error), "error", `${failed} ${job.filename}.`);
  }
}

async function execute(action, opening = null) {
  if (state.busy) return;
  state.opening = opening;
  if (!(await exampleArrived())) return;
  const job = jobFor(action);
  setBusy(true);
  if (narrow.matches && !opening) selectTab("tab-output");
  setMetrics("busy", action === "run" ? "compiling & running…" : "compiling…");
  setBanner("", `Compiling ${job.filename} in WebAssembly…`);
  await compileAndShow(job, opening);
  if (!opening?.stopped) setBusy(false);
}

/** Swaps the textarea for Monaco, which shows the page's own copy of the source; without Monaco the textarea stays. */
async function mountMonaco() {
  try {
    editor = await monacoEditor($("editor"), {
      ...edits, value: () => state.buffers[state.flavor], language: () => FLAVORS[state.flavor].language,
    });
    // An example may have arrived between the two editors.
    if (editor.value() !== state.buffers[state.flavor]) showBuffer();
  } catch (error) {
    console.warn("The playground runs with its plain editor:", error);
  }
}

async function boot() {
  const shared = readHash();
  if (shared) {
    state.flavor = shared.flavor;
    state.buffers[shared.flavor] = shared.code;
  }
  showFlavor(linked);
  // A shared link's program waits for Run: the reader has not seen it yet.
  if (!shared) state.opening = { stopped: false };
  else showCode();

  for (const [id, fn] of [
    ...FLAVOR_KEYS.map((key) => [`flavor-${key}`, () => selectFlavor(key)]),
    ["btn-run", () => execute("run")],
    ["btn-compile", () => execute("compile")],
    ["btn-about", () => openAbout($("btn-about").getAttribute("aria-expanded") !== "true")],
    ["btn-clear", () => setOutput("")],
  ]) {
    $(id).addEventListener("click", fn);
  }
  $("btn-reset").addEventListener("click", () => {
    cancelLoading();
    runtime.stopGuest("Reset to starter example.");
    showCode();
    setOutput("Reset to the starter example.");
    showCompiler("Press Run.");
    loadPreset(starter(state.flavor));
  });

  const mounted = mountMonaco();

  try {
    await runtime.callCompiler({ type: "preload" });
    await mounted;
    state.compiler = { kind: "ok", metric: "ready", banner: "Compiler ready in your browser. Press Run." };
    if (!state.loading && !$("output-text").classList.contains("is-err")) showCompiler();
    await runOpening();
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    state.compiler = { kind: "err", metric: "load failed", banner: `Could not load the browser compiler: ${message}` };
    showCompiler();
    setOutput("The compiler did not load, so this page cannot run programs. Reload to try again.", true);
  }
}

boot();
