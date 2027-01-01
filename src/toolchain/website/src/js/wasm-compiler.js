// Client controller for the playground (/playground/) [WASM-BROWSER-COMPILER].
// Compiles Osprey ML (.ospml), Dart (.dart), Default (.osp) and Python (.py) to WebAssembly in a Web Worker,
// executes WASI modules off-thread, runs `osprey_web` apps inside a bounded
// guest worker, and mounts FerroUI on WebAssembly in #ferroui-host.
import { NARROW, monacoEditor, plainEditor } from "/js/playground-editor.js";
import { initSplitter } from "/js/splitter.js";
import { FLAVORS } from "/js/wasm-compiler-presets.mjs";
import { createCompilerRuntime } from "/js/wasm-compiler-runtime.mjs";
import { initTabs } from "/js/tabs.mjs";

const $ = (id) => document.getElementById(id);

const selectTab = initTabs(document.querySelector(".view-tabs"));
const runtime = createCompilerRuntime();
const split = initSplitter($("splitter"), $("playground-main"), NARROW);
const APP_PANE_HEIGHT = 358; // the smallest app (300px) under its tabs
const FLAVOR_KEYS = Object.keys(FLAVORS);
const DIAGNOSTIC = /^([^\s:]+):(\d+):(\d+): (.*)$/;
/** What a syntax opens on, and what Reset brings back. */
const starter = (flavor) => FLAVORS[flavor].presets[0];
const state = {
  flavor: "ml",
  buffers: Object.fromEntries(FLAVOR_KEYS.map((key) => [key, starter(key).code ?? ""])),
  projects: Object.fromEntries(FLAVOR_KEYS.map((key) => [key, null])),
  replaced: null, // the project whose file the reader last wrote over, and the text it held
  busy: false,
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
  if (state.projects[flavor] && first !== nextFirst && last !== nextLast) {
    state.replaced = { project: state.projects[flavor], text: before };
    state.projects[flavor] = null;
  } else if (!state.projects[flavor] && replaced?.text === after) state.projects[flavor] = replaced.project;
  $("source-filename").textContent = filename();
}

function writeHash() {
  const link = `#${state.flavor}/${encodeURIComponent(editor.value())}`;
  history.replaceState(null, "", link);
}

const filename = () => state.projects[state.flavor]?.entryPath ?? FLAVORS[state.flavor].filename;

/** Puts the current syntax's source and file name on the page. */
function showBuffer() {
  split.restore();
  editor.show(state.buffers[state.flavor], FLAVORS[state.flavor].language);
  $("source-filename").textContent = filename();
}

function setStatus(id, baseClass, kind, text) {
  const el = $(id);
  el.className = kind ? `${baseClass} ${kind}` : baseClass;
  el.textContent = text;
}

const setBanner = (kind, text) => setStatus("banner", "playground-message", kind, text);
const setMetrics = (kind, text) => setStatus("compile-metrics", "playground-status", kind, text);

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
    row.addEventListener("click", () => editor.jumpTo(Number(line), Number(column)));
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

function parseBundle(raw, preferredEntry) {
  const [manifest, files] = Array.isArray(raw) ? raw : [raw?.manifest, raw?.files];
  if (typeof manifest !== "string" || !Array.isArray(files) || files.length === 0) {
    throw new Error("Project bundle JSON must be [manifest, [[path, source], ...]].");
  }
  const requested = preferredEntry ?? (Array.isArray(raw) ? null : raw.entryPath);
  const entry =
    (requested && files.find(([p]) => p === requested))
    ?? (requested && files.find(([p]) => p.endsWith(`/${requested.split("/").pop()}`)))
    ?? files.findLast(([p]) => p.endsWith(".dart") && !p.startsWith("packages/"))
    ?? files.findLast(([p]) => p.endsWith(".dart"))
    ?? files.findLast(([p]) => p.endsWith(".ospml"));
  if (!entry) throw new Error("Project bundle has no .dart or .ospml source files.");
  const flavor = entry[0].endsWith(".dart") ? "dart" : "ml";
  return { project: { manifest, files, entryPath: entry[0] }, code: entry[1], flavor };
}

function applyProjectBundle(raw, preferredEntry, label) {
  const { project, code, flavor } = parseBundle(raw, preferredEntry);
  if (flavor !== state.flavor) selectFlavor(flavor);
  state.projects[flavor] = project;
  state.buffers[flavor] = code;
  showBuffer();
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

// Whatever the reader does next stops a download still under way, so it cannot overwrite their choice.
function cancelLoading() {
  if (!state.loading) return;
  state.loading.controller.abort();
  state.loading = null;
  showCompiler("Press Run.");
}

/** Whether the example arrived and is shown. A cancelled one is neither shown nor reported. */
async function presetArrives(preset, url, signal) {
  try {
    const content = await fetchPreset(preset, url, signal);
    if (signal.aborted) return false;
    state.loading = null;
    showPreset(preset, content);
    return true;
  } catch (error) {
    if (signal.aborted) return false;
    state.loading = null;
    const msg = error instanceof Error ? error.message : String(error);
    showFailure(`Could not load ${preset.label}: ${msg}`, "example not loaded",
      `Could not load ${preset.label}.${preset.bundleUrl ? " Use Open project… to load it from a file." : ""}`);
    return false;
  }
}

function loadPreset(preset) {
  cancelLoading();
  const url = preset.bundleUrl ?? preset.sourceUrl;
  if (!url) return showSource(preset.code, preset.project ?? null);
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

function renderPresets() {
  const buttons = FLAVORS[state.flavor].presets.map((preset) => {
    const button = document.createElement("button");
    button.type = "button";
    button.textContent = preset.label;
    if (preset.description) button.title = preset.description;
    button.addEventListener("click", () => loadPreset(preset));
    return button;
  });
  $("presets").replaceChildren(...buttons);
}

function selectFlavor(nextFlavor) {
  if (!Object.hasOwn(FLAVORS, nextFlavor)) return;
  cancelLoading();
  state.buffers[state.flavor] = editor.value();
  state.flavor = nextFlavor;
  showFlavor();
}

function showFlavor() {
  for (const key of FLAVOR_KEYS) $(`flavor-${key}`).setAttribute("aria-pressed", String(key === state.flavor));
  renderPresets();
  showBuffer();
  if (!state.buffers[state.flavor]) loadPreset(starter(state.flavor));
}

/** Opens the App tab, with room for the app on a phone. */
function showApp(status) {
  selectTab("tab-ferroui");
  split.fit(APP_PANE_HEIGHT);
  $("ferroui-status").textContent = status;
}

async function handleRunResult(result, filename) {
  let stdout = "";
  const onStdout = (chunk) => {
    stdout += chunk;
    setOutput(stdout);
  };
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
  if (result.mode === "host") {
    showApp("Mounting FerroUI WebAssembly host…");
    await runtime.mountFerroUi(result, uiTarget);
    $("ferroui-status").textContent = `FerroUI running (${result.byteLength.toLocaleString()} bytes Wasm).`;
    setMetrics("ok", `compiled in ${result.compileMs.toFixed(0)} ms · FerroUI live`);
    setBanner("ok", `Compiled ${filename} and mounted FerroUI on WebAssembly.`);
    return;
  }
  runtime.stopGuest("Switched to console run.");
  selectTab("tab-output");
  setOutput(result.output || "(program produced no output)");
  setMetrics("ok", `compiled ${result.compileMs.toFixed(0)} ms · ran ${result.runMs.toFixed(1)} ms · ${result.byteLength.toLocaleString()} B`);
  setBanner("ok", `Compiled and ran ${filename} in your browser.`);
}

async function execute(action) {
  if (state.busy || !(await exampleArrived())) return;
  const activeProject = state.projects[state.flavor];
  const file = filename();
  const source = editor.value();
  state.buffers[state.flavor] = source;
  if (!activeProject) writeHash();
  const project = buildProjectPayload(activeProject, source);
  let failed = "Compilation failed for";
  setBusy(true);
  setMetrics("busy", action === "run" ? "compiling & running…" : "compiling…");
  setBanner("", `Compiling ${file} in WebAssembly…`);

  try {
    const result = await runtime.callCompiler({ type: action, filename: file, source, project });
    $("wasm-meta").textContent = formatModuleInfo(result);
    failed = "Could not run";
    await handleRunResult(result, file);
  } catch (error) {
    selectTab("tab-output");
    setOutput(error instanceof Error ? error.message : String(error), true);
    setMetrics("err", "error");
    setBanner("warn", `${failed} ${file}.`);
  } finally {
    setBusy(false);
  }
}

/** Swaps the textarea for Monaco, keeping what it holds; without Monaco the textarea stays. */
async function mountMonaco() {
  try {
    editor = await monacoEditor($("editor"), {
      ...edits, value: () => editor.value(), language: () => FLAVORS[state.flavor].language,
    });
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
  showFlavor();

  for (const [id, fn] of [
    ...FLAVOR_KEYS.map((key) => [`flavor-${key}`, () => selectFlavor(key)]),
    ["btn-run", () => execute("run")],
    ["btn-compile", () => execute("compile")],
    ["btn-clear", () => setOutput("")],
    ["btn-open-bundle", () => $("bundle-input").click()],
  ]) {
    $(id).addEventListener("click", fn);
  }
  $("bundle-input").addEventListener("change", async (event) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    cancelLoading();
    try {
      applyProjectBundle(JSON.parse(await file.text()), null, file.name);
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      showFailure(`Could not open ${file.name}: ${msg}`, "invalid bundle", `Invalid project bundle: ${file.name}`);
    }
  });
  $("btn-reset").addEventListener("click", () => {
    cancelLoading();
    runtime.stopGuest("Reset to starter example.");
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
    if (!state.busy && $("output-text").textContent.startsWith("Getting")) setOutput("Press Run, or Ctrl+Enter (⌘+Enter on a Mac).");
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    state.compiler = { kind: "err", metric: "load failed", banner: `Could not load the browser compiler: ${message}` };
    showCompiler();
    setOutput("The compiler did not load, so this page cannot run programs. Reload to try again.", true);
  }
}

boot();
