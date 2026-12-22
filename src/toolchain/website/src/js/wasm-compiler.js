// Client controller for the playground (/playground/) [WASM-BROWSER-COMPILER].
// Compiles Osprey ML (.ospml), Dart (.dart), Default (.osp) and Python (.py) to WebAssembly in a Web Worker,
// executes WASI modules off-thread, runs `osprey_web` apps inside a bounded
// guest worker, and mounts FerroUI on WebAssembly in #ferroui-host.
import { ospreyGrammar } from "/js/osprey-grammar.mjs";
import { FLAVORS, dartGrammar, ospreyMlGrammar } from "/js/wasm-compiler-presets.mjs";
import { createCompilerRuntime } from "/js/wasm-compiler-runtime.mjs";

const $ = (id) => document.getElementById(id);

const TABS = [
  { tab: "tab-output", panel: "panel-output" },
  { tab: "tab-ferroui", panel: "panel-ferroui" },
  { tab: "tab-wasm", panel: "panel-wasm" },
];

const runtime = createCompilerRuntime();
const FLAVOR_KEYS = Object.keys(FLAVORS);
const state = {
  flavor: "ml",
  buffers: Object.fromEntries(FLAVOR_KEYS.map((key) => [key, FLAVORS[key].presets[0].code])),
  projects: Object.fromEntries(FLAVOR_KEYS.map((key) => [key, null])),
  busy: false,
  loading: null, // the example now downloading: its AbortController, and a promise of whether it is shown
  compiler: { kind: "", metric: "loading…", banner: "Getting the compiler ready…" },
};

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

function writeHash() {
  const link = `#${state.flavor}/${encodeURIComponent($("source-code").value)}`;
  history.replaceState(null, "", link);
}

// Prism comes from the page's own <script> tag, which the site versions; the editor highlights once it is there.
function initPrism() {
  const prism = window.Prism;
  if (!prism) return;
  prism.languages.osprey = ospreyGrammar;
  prism.languages["osprey-ml"] = ospreyMlGrammar;
  prism.languages.dart = dartGrammar;
}

function syncHighlight() {
  const { value } = $("source-code");
  const lang = FLAVORS[state.flavor].prismLang;
  const grammar = window.Prism?.languages?.[lang];
  const target = $("source-hl");
  if (grammar) target.innerHTML = `${window.Prism.highlight(value, grammar, lang)}\n`;
  else target.textContent = `${value}\n`;
  // The textarea's own text shows until its coloured copy is behind it.
  target.closest(".editor-wrap").classList.add("hl-ready");
}

function setStatus(id, baseClass, kind, text) {
  const el = $(id);
  el.className = kind ? `${baseClass} ${kind}` : baseClass;
  el.textContent = text;
}

const setBanner = (kind, text) => setStatus("banner", "banner banner-slim", kind, text);
const setMetrics = (kind, text) => setStatus("compile-metrics", "console-status", kind, text);

// `note` replaces the banner only when the compiler can run what it talks about.
function showCompiler(note) {
  const { kind, metric, banner } = state.compiler;
  setMetrics(kind, metric);
  setBanner(kind === "err" ? "warn" : kind, kind === "ok" && note ? note : banner);
}

function setOutput(text, isError = false) {
  const el = $("output-text");
  el.className = isError ? "compiler-output is-err" : "compiler-output";
  el.textContent = text;
}

function showFailure(outputText, metricLabel, bannerText, isError = true) {
  selectTab("tab-output");
  setOutput(outputText, isError);
  setMetrics(isError ? "err" : "", metricLabel);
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

function selectTab(tabId, moveFocus = false) {
  for (const entry of TABS) {
    const tab = $(entry.tab);
    const active = entry.tab === tabId;
    tab.setAttribute("aria-selected", String(active));
    tab.tabIndex = active ? 0 : -1;
    $(entry.panel).hidden = !active;
    if (active && moveFocus) tab.focus();
  }
}

function initTabs() {
  TABS.forEach((entry, index) => {
    const tab = $(entry.tab);
    tab.addEventListener("click", () => selectTab(entry.tab));
    tab.addEventListener("keydown", (event) => {
      const next =
        event.key === "ArrowRight" ? (index + 1) % TABS.length
        : event.key === "ArrowLeft" ? (index - 1 + TABS.length) % TABS.length
        : event.key === "Home" ? 0
        : event.key === "End" ? TABS.length - 1
        : null;
      if (next !== null) {
        event.preventDefault();
        selectTab(TABS[next].tab, true);
      }
    });
  });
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
  $("source-code").value = code;
  $("source-filename").textContent = project.entryPath;
  syncHighlight();
  setMetrics("ok", `${project.files.length} files loaded`);
  setBanner("ok", `Loaded ${label || "project bundle"} (${project.files.length} files, editing ${project.entryPath}). Press Run to compile.`);
}

async function fetchPreset(preset, url, signal) {
  const res = await fetch(url, { signal });
  if (!res.ok) throw new Error(`not available on this site (HTTP ${res.status}).`);
  return preset.bundleUrl ? res.json() : res.text();
}

function showPreset(preset, content) {
  if (preset.bundleUrl) return applyProjectBundle(content, preset.entryPath, preset.description || preset.label);
  showSource(content);
  showCompiler(`Loaded ${preset.label}. Press Run.`);
}

function showSource(code, project = null) {
  state.projects[state.flavor] = project;
  state.buffers[state.flavor] = code;
  $("source-code").value = code;
  $("source-filename").textContent = project?.entryPath ?? FLAVORS[state.flavor].filename;
  syncHighlight();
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
  setMetrics("", "loading…");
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
    button.className = "preset";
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
  state.buffers[state.flavor] = $("source-code").value;
  state.flavor = nextFlavor;
  for (const key of FLAVOR_KEYS) {
    $(`flavor-${key}`).setAttribute("aria-pressed", String(key === nextFlavor));
  }
  $("source-filename").textContent = state.projects[nextFlavor]?.entryPath ?? FLAVORS[nextFlavor].filename;
  $("source-code").value = state.buffers[nextFlavor];
  renderPresets();
  syncHighlight();
}

async function handleRunResult(result, filename) {
  let stdout = "";
  const onStdout = (chunk) => {
    stdout += chunk;
    setOutput(stdout);
  };
  const uiTarget = {
    hostId: "ferroui-host",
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
    selectTab("tab-ferroui");
    $("ferroui-status").textContent = "Starting bounded Osprey Web app worker…";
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
    selectTab("tab-ferroui");
    $("ferroui-status").textContent = "Mounting FerroUI WebAssembly host…";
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
  const filename = activeProject?.entryPath ?? FLAVORS[state.flavor].filename;
  const source = $("source-code").value;
  state.buffers[state.flavor] = source;
  if (!activeProject) writeHash();
  const project = buildProjectPayload(activeProject, source);
  setBusy(true);
  // On a phone the output sits below the editor.
  document.querySelector(".compiler-tabs").scrollIntoView({ block: "nearest" });
  $("output-text").scrollIntoView({ block: "nearest" });
  setMetrics("", action === "run" ? "compiling & running…" : "compiling…");
  setBanner("", `Compiling ${filename} in WebAssembly…`);

  try {
    const result = await runtime.callCompiler({ type: action, filename, source, project });
    $("wasm-meta").textContent = formatModuleInfo(result);
    await handleRunResult(result, filename);
  } catch (error) {
    selectTab("tab-output");
    setOutput(error instanceof Error ? error.message : String(error), true);
    setMetrics("err", "error");
    setBanner("warn", `Compilation failed for ${filename}.`);
  } finally {
    setBusy(false);
  }
}

async function boot() {
  initTabs();
  const shared = readHash();
  if (shared) {
    state.flavor = shared.flavor;
    state.buffers[shared.flavor] = shared.code;
  }
  for (const key of FLAVOR_KEYS) $(`flavor-${key}`).setAttribute("aria-pressed", String(key === state.flavor));
  renderPresets();
  $("source-code").value = state.buffers[state.flavor];
  $("source-filename").textContent = FLAVORS[state.flavor].filename;

  for (const [id, fn] of [
    ...FLAVOR_KEYS.map((key) => [`flavor-${key}`, () => selectFlavor(key)]),
    ["btn-run", () => execute("run")],
    ["btn-compile", () => execute("compile")],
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
    const initial = FLAVORS[state.flavor].presets[0].code;
    state.projects[state.flavor] = null;
    state.buffers[state.flavor] = initial;
    $("source-filename").textContent = FLAVORS[state.flavor].filename;
    $("source-code").value = initial;
    syncHighlight();
    setOutput("Reset to the starter example.");
    setMetrics("", "ready");
  });

  const editor = $("source-code");
  const mirror = $("source-hl").parentElement;
  editor.addEventListener("input", () => {
    cancelLoading();
    state.buffers[state.flavor] = editor.value;
    syncHighlight();
  });
  editor.addEventListener("scroll", () => Object.assign(mirror, { scrollTop: editor.scrollTop, scrollLeft: editor.scrollLeft }));
  editor.addEventListener("keydown", (event) => {
    if ((event.metaKey || event.ctrlKey) && event.key === "Enter") {
      event.preventDefault();
      execute("run");
    }
  });

  initPrism();
  syncHighlight();

  try {
    await runtime.callCompiler({ type: "preload" });
    state.compiler = { kind: "ok", metric: "ready", banner: "Compiler ready in your browser. Press Run." };
    if (!state.loading) showCompiler();
    if (!state.busy && $("output-text").textContent.startsWith("Getting")) setOutput("Press Run, or Ctrl+Enter (⌘+Enter on a Mac).");
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    state.compiler = { kind: "err", metric: "load failed", banner: `Could not load the browser compiler: ${message}` };
    showCompiler();
    setOutput("The compiler did not load, so this page cannot run programs. Reload to try again.", true);
  }
}

boot();
