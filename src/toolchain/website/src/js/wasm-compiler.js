// Client controller for /wasm/compiler/ [WASM-BROWSER-COMPILER].
// Compiles Osprey ML (.ospml) and Dart (.dart) to WebAssembly in a Web Worker,
// executes WASI modules off-thread, runs `osprey_web` apps inside a bounded
// guest worker, and mounts FerroUI on WebAssembly in #ferroui-host.
import { FLAVORS, dartGrammar, ospreyMlGrammar } from "/js/wasm-compiler-presets.mjs";
import { createCompilerRuntime } from "/js/wasm-compiler-runtime.mjs";

const $ = (id) => document.getElementById(id);
const PRISM_CORE = "/assets/vendor/prism/prism-core.min.js";

const TABS = [
  { tab: "tab-output", panel: "panel-output" },
  { tab: "tab-ferroui", panel: "panel-ferroui" },
  { tab: "tab-wasm", panel: "panel-wasm" },
];

const runtime = createCompilerRuntime();
const state = {
  flavor: "ml",
  buffers: { ml: FLAVORS.ml.presets[0].code, dart: FLAVORS.dart.presets[0].code },
  projects: { ml: null, dart: null },
  busy: false,
};

const esc = (text) =>
  String(text).replace(/[&<>]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;" }[c]));

function loadScript(src) {
  return new Promise((resolve, reject) => {
    if (document.querySelector(`script[src="${src}"]`)) return resolve();
    const script = document.createElement("script");
    script.src = src;
    script.onload = resolve;
    script.onerror = () => reject(new Error(`Could not load ${src}`));
    document.head.appendChild(script);
  });
}

async function initPrism() {
  try {
    await loadScript(PRISM_CORE);
    window.Prism.languages["osprey-ml"] = ospreyMlGrammar;
    window.Prism.languages.dart = dartGrammar;
  } catch {
    // Plain text fallback keeps editing usable if syntax highlighting fails.
  }
}

function syncHighlight() {
  const editor = $("source-code");
  const lang = FLAVORS[state.flavor].prismLang;
  const P = window.Prism;
  const html = P && P.languages[lang] ? P.highlight(editor.value, P.languages[lang], lang) : esc(editor.value);
  $("source-hl").innerHTML = `${html}\n`;
}

function setBanner(kind, text) {
  const banner = $("banner");
  banner.className = kind ? `banner banner-slim ${kind}` : "banner banner-slim";
  banner.textContent = text;
}

function setMetrics(kind, text) {
  const el = $("compile-metrics");
  el.className = kind ? `console-status ${kind}` : "console-status";
  el.textContent = text;
}

function setOutput(text, isError = false) {
  const el = $("output-text");
  el.className = isError ? "compiler-output is-err" : "compiler-output";
  el.textContent = text;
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

function renderPresets() {
  const buttons = FLAVORS[state.flavor].presets.map((preset) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "preset";
    button.textContent = preset.label;
    if (preset.description) button.title = preset.description;
    button.addEventListener("click", async () => {
      if (preset.bundleUrl) {
        try {
          const res = await fetch(preset.bundleUrl);
          if (!res.ok) {
            const note = `Optional bundle ${preset.bundleUrl} is not shipped on this site (HTTP ${res.status}). Use Open bundle… to load a [manifest, files] project JSON.`;
            selectTab("tab-output");
            setOutput(note, false);
            setMetrics("", "bundle absent");
            setBanner("warn", `${preset.label} bundle is not installed here — use Open bundle… to load a project JSON.`);
            return;
          }
          applyProjectBundle(await res.json(), preset.entryPath, preset.description || preset.label);
        } catch (error) {
          const msg = error instanceof Error ? error.message : String(error);
          selectTab("tab-output");
          setOutput(`Could not load ${preset.label} bundle: ${msg}`, true);
          setMetrics("err", "bundle error");
          setBanner("warn", `Could not load ${preset.label} bundle.`);
        }
        return;
      }
      state.projects[state.flavor] = preset.project ?? null;
      state.buffers[state.flavor] = preset.code;
      $("source-code").value = preset.code;
      $("source-filename").textContent = preset.project?.entryPath ?? FLAVORS[state.flavor].filename;
      syncHighlight();
    });
    return button;
  });
  $("presets").replaceChildren(...buttons);
}

function selectFlavor(nextFlavor) {
  if (!Object.hasOwn(FLAVORS, nextFlavor)) return;
  state.buffers[state.flavor] = $("source-code").value;
  state.flavor = nextFlavor;
  for (const key of Object.keys(FLAVORS)) {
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
  if (state.busy) return;
  const activeProject = state.projects[state.flavor];
  const filename = activeProject?.entryPath ?? FLAVORS[state.flavor].filename;
  const source = $("source-code").value;
  state.buffers[state.flavor] = source;
  const project = buildProjectPayload(activeProject, source);
  setBusy(true);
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
  renderPresets();
  $("source-code").value = state.buffers[state.flavor];
  $("source-filename").textContent = FLAVORS[state.flavor].filename;

  $("flavor-ml").addEventListener("click", () => selectFlavor("ml"));
  $("flavor-dart").addEventListener("click", () => selectFlavor("dart"));
  $("btn-run").addEventListener("click", () => execute("run"));
  $("btn-compile").addEventListener("click", () => execute("compile"));
  $("btn-open-bundle").addEventListener("click", () => $("bundle-input").click());
  $("bundle-input").addEventListener("change", async (event) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    try {
      applyProjectBundle(JSON.parse(await file.text()), null, file.name);
    } catch (error) {
      const msg = error instanceof Error ? error.message : String(error);
      selectTab("tab-output");
      setOutput(`Could not open ${file.name}: ${msg}`, true);
      setMetrics("err", "invalid bundle");
      setBanner("warn", `Invalid project bundle: ${file.name}`);
    }
  });
  $("btn-reset").addEventListener("click", () => {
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
  editor.addEventListener("input", () => {
    state.buffers[state.flavor] = editor.value;
    syncHighlight();
  });
  editor.addEventListener("scroll", () => {
    const hlEl = $("source-hl").parentElement;
    hlEl.scrollTop = editor.scrollTop;
    hlEl.scrollLeft = editor.scrollLeft;
  });
  editor.addEventListener("keydown", (event) => {
    if ((event.metaKey || event.ctrlKey) && event.key === "Enter") {
      event.preventDefault();
      execute("run");
    }
  });

  await initPrism();
  syncHighlight();

  try {
    const info = await runtime.callCompiler({ type: "preload" });
    setMetrics("ok", "ready");
    setBanner("ok", `Compiler ready in your browser (Wasm runtime ${(info.runtimeBytes / 1024).toFixed(0)} KB). Select Osprey ML or Dart and press Run.`);
  } catch (error) {
    const message = error instanceof Error ? error.message : String(error);
    setMetrics("err", "load failed");
    setBanner("warn", `Could not load the browser compiler: ${message}`);
  }
}

boot();
