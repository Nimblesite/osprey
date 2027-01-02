// The playground's editor: Monaco, served from this site, over the page's own textarea, which stays
// the editor when Monaco cannot load. Both answer the same calls: value(), show(code, language) and jumpTo(line, column).
const HIGHLIGHT_MS = 2000;
export const NARROW = "(max-width: 768px)";

// One Monarch grammar for both flavors: braces and `fn` (.osp), and the offside rule (.ospml).
const OSPREY = {
  keywords: [
    "fn", "let", "mut", "type", "import", "module", "namespace", "where", "match", "if", "else", "loop", "spawn", "await",
    "yield", "extern", "effect", "perform", "handle", "handler", "static", "control", "abort", "once", "many", "replayable",
    "resume", "return", "use", "try", "finally", "never", "in", "do", "true", "false",
  ],
  typeKeywords: ["int", "string", "bool", "float", "char"],
  operators: ["=>", "->", "|>", ":=", "==", "!=", "<=", ">=", "&&", "||", "?:", "=", "+", "-", "*", "/", "%", "<", ">", "!", ":", "|", "\\"],
  symbols: /[=><!~?:&|+\-*/^%\\]+/,
  tokenizer: {
    root: [
      [/\(\*/, "comment", "@blockComment"],
      [/\/\/.*$/, "comment"],
      { include: "@code" },
      [/"/, "string", "@string"],
    ],
    code: [
      [/[A-Z][\w$]*/, "type"],
      [/[a-z_$][\w$]*/, { cases: { "@keywords": "keyword", "@typeKeywords": "type", "@default": "identifier" } }],
      [/\d+(?:\.\d+)?/, "number"],
      [/@symbols/, { cases: { "@operators": "operator", "@default": "" } }],
    ],
    blockComment: [
      [/\(\*/, "comment", "@push"],
      [/\*\)/, "comment", "@pop"],
      [/[^(*]+|[(*]/, "comment"],
    ],
    string: [
      [/\$\{/, "delimiter.bracket", "@interpolation"],
      [/[^"\\$]+|\$/, "string"],
      [/\\./, "string.escape"],
      [/"/, "string", "@pop"],
    ],
    interpolation: [[/\}/, "delimiter.bracket", "@pop"], { include: "@code" }, [/"/, "string", "@string"]],
  },
};

/** The index in `text` of a line and column, both counted from 1. */
const indexOf = (text, line, column) =>
  text.split("\n").slice(0, line - 1).reduce((at, before) => at + before.length + 1, column - 1);

/** The page's own textarea as the editor, until Monaco is there. */
export function plainEditor(textarea, { onEdit, onRun }) {
  textarea.addEventListener("input", onEdit);
  textarea.addEventListener("keydown", (event) => {
    if (!(event.metaKey || event.ctrlKey) || event.key !== "Enter") return;
    event.preventDefault();
    onRun();
  });
  return {
    value: () => textarea.value,
    show: (code) => { textarea.value = code; },
    jumpTo(line, column) {
      textarea.focus();
      textarea.selectionStart = textarea.selectionEnd = indexOf(textarea.value, line, column);
    },
  };
}

/** Monaco's API through its AMD loader, which the page's <script id="monaco-loader"> brought. */
function loadMonaco() {
  const loader = document.getElementById("monaco-loader");
  if (!window.require?.config) return Promise.reject(new Error("the editor's loader did not load"));
  window.require.config({ paths: { vs: new URL(".", loader.src).href.replace(/\/$/, "") } });
  return new Promise((resolve, reject) => {
    window.require(["vs/editor/editor.main"], () => resolve(window.monaco), reject);
  });
}

function jumpToError(monaco, editor, line, column) {
  editor.setPosition({ lineNumber: line, column });
  editor.revealLineInCenter(line);
  editor.focus();
  const options = { isWholeLine: true, className: "highlighted-error-line" };
  const marks = editor.createDecorationsCollection([{ range: new monaco.Range(line, 1, line, 1), options }]);
  setTimeout(() => marks.clear(), HIGHLIGHT_MS);
}

function addOsprey(monaco) {
  monaco.languages.register({ id: "osprey" });
  monaco.languages.setMonarchTokensProvider("osprey", OSPREY);
  monaco.languages.setLanguageConfiguration("osprey", {
    comments: { lineComment: "//" },
    brackets: [["{", "}"], ["[", "]"], ["(", ")"]],
    autoClosingPairs: ["{}", "[]", "()", '""'].map(([open, close]) => ({ open, close })),
  });
}

/** Keeps the editor as large as `host`, with wrapped lines on a phone. */
function fitTo(host, editor) {
  const narrow = matchMedia(NARROW);
  const fit = () => editor.updateOptions({ wordWrap: narrow.matches ? "on" : "off" });
  fit();
  narrow.addEventListener("change", fit);
  // In the next frame: resizing inside the observer's own callback is an error in WebKit.
  // A hidden phone tab measures zero. Keep the last visible width for the next example.
  new ResizeObserver(() => requestAnimationFrame(() => {
    if (host.clientWidth && host.clientHeight) editor.layout();
  })).observe(host);
}

/** The calls of the page on Monaco; `onEdit` hears only the reader's changes, not the page's own. */
function monacoCalls(monaco, editor, onEdit) {
  let ours = false;
  editor.onDidChangeModelContent(() => { if (!ours) onEdit(); });
  return {
    value: () => editor.getValue(),
    show(code, language) {
      ours = true;
      if (editor.getContainerDomNode().clientWidth) editor.layout();
      editor.setValue(code);
      ours = false;
      monaco.editor.setModelLanguage(editor.getModel(), language);
    },
    jumpTo: (line, column) => jumpToError(monaco, editor, line, column),
  };
}

/** Monaco in `host`, in place of the textarea inside it, opened on `value`. Rejects when it cannot load. */
export async function monacoEditor(host, { value, language, onEdit, onRun }) {
  const monaco = await loadMonaco();
  addOsprey(monaco);
  const options = { value: value(), language: language(), theme: "vs-dark", minimap: { enabled: false }, fontFamily: "Menlo, Monaco, Consolas, monospace", ariaLabel: "Source code" };
  host.replaceChildren();
  const editor = monaco.editor.create(host, options);
  fitTo(host, editor);
  for (const key of [monaco.KeyMod.CtrlCmd, monaco.KeyMod.WinCtrl]) editor.addCommand(key | monaco.KeyCode.Enter, onRun);
  return monacoCalls(monaco, editor, onEdit);
}
