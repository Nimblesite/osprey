// Syntax grammars and starter presets for the playground (/playground/) [WASM-BROWSER-COMPILER].
import { ospreyGrammar } from "./osprey-grammar.mjs";

// ML flavor (.ospml) — offside layout, curry-by-default, whitespace application,
// `\x => e` lambdas and `:=` mutation (specs 0024 and 0023).
export const ospreyMlGrammar = {
  ...ospreyGrammar,
  comment: [
    ...ospreyGrammar.comment,
    { pattern: /\(\*(?:[^(*]|\((?!\*)|\*(?!\))|\(\*[\s\S]*?\*\))*\*\)/, greedy: true },
  ],
  function: [
    ospreyGrammar.function,
    { pattern: /(^[ \t]*)[a-zA-Z_][a-zA-Z0-9_]*(?=[ \t]+[\w"(\[])/m, lookbehind: true },
  ],
  keyword:
    /\b(?:let|mut|match|type|effect|perform|handler|handle|static|control|abort|once|many|replayable|resume|return|use|try|finally|never|in|extern|spawn|await|yield|if|else|import|module|true|false|where|Unit|Result|Success|Error|Option|Some|None|Ok|Err|Handler)\b/,
};

export const dartGrammar = {
  ...ospreyGrammar,
  string: {
    pattern: /r?(?:'''[\s\S]*?'''|"""[\s\S]*?"""|'(?:\\.|[^'\\\r\n])*'|"(?:\\.|[^"\\\r\n])*")/,
    greedy: true,
  },
  keyword:
    /\b(?:abstract|as|assert|async|await|break|case|catch|class|const|continue|default|do|else|enum|extends|extension|external|factory|false|final|finally|for|if|implements|import|in|is|late|mixin|new|null|on|operator|part|required|rethrow|return|sealed|set|show|static|super|switch|this|throw|true|try|typedef|var|void|when|while|with|yield)\b/,
  type: /\b(?:int|double|num|bool|String|List|Map|Set|Object|Future|dynamic)\b/,
  operator: /=>|\?\?=|\?\?|\?\.|==|!=|<=|>=|&&|\|\||[+\-*/%<>!=]/,
};

// The package manager's install, the test the old playground opened on, in each flavor that has it.
const installPreset = (extension) => ({
  label: "Test with fakes",
  description: "The package manager's install with three test doubles, from src/osprey/tests/effects/install/",
  sourceUrl: `/playground/samples/install.test.${extension}`,
});
const INSTALL = { ml: installPreset("ospml"), osp: installPreset("osp"), py: installPreset("py") };

export const FLAVORS = {
  ml: {
    filename: "main.ospml",
    prismLang: "osprey-ml",
    presets: [
      {
        label: "Hello",
        code: [
          'greet name = "Hello, ${name}! 40 + 2 = ${40 + 2}"',
          'print (greet "WebAssembly")',
          "",
        ].join("\n"),
      },
      INSTALL.ml,
      {
        label: "Effects & match",
        code: [
          "type Severity = Info | Alert",
          "",
          "effect Audit",
          "    note : string => Unit",
          "",
          "tag s = match s",
          '    Info => "INFO"',
          '    Alert => "ALERT"',
          "",
          "run () =",
          '    mut lines = ""',
          "    handle Audit",
          '        note entry => lines := lines + entry + "\\n"',
          '    perform Audit.note "[${tag Info}] compiled in your browser"',
          '    perform Audit.note "[${tag Alert}] zero server round-trips"',
          "    lines",
          "",
          "print (run ())",
          "",
        ].join("\n"),
      },
      {
        label: "Call the page",
        code: [
          "extern osprey_web_render (message : string) -> int ![]",
          "",
          'osprey_web_dispatch message = osprey_web_render ("event:" + message)',
          "",
          'print (osprey_web_render "ready")',
          "",
        ].join("\n"),
      },
      {
        label: "Counter app",
        description: "Interactive @osprey/ferroui counter compiled in-browser and rendered by FerroUI WebAssembly",
        bundleUrl: "/wasm/build/ferroui-counter.json",
        entryPath: "main.ospml",
      },
      {
        label: "Call a library",
        description: "Calls FerroUI's browser C ABI WebAssembly library directly from Osprey ML",
        code: [
          "extern ferro_abi_version -> int32 ![]",
          "extern ferro_api_fingerprint -> int ![]",
          "",
          'print "abi=${toInt (ferro_abi_version ())} fingerprint=${ferro_api_fingerprint ()}"',
          "",
        ].join("\n"),
      },
    ],
  },
  dart: {
    filename: "main.dart",
    prismLang: "dart",
    presets: [
      {
        label: "Hello",
        code: [
          "void main() {",
          "  print('Hello from Dart on WebAssembly! 40 + 2 = ${40 + 2}');",
          "}",
          "",
        ].join("\n"),
      },
      {
        label: "Classes & null safety",
        code: [
          "class Counter {",
          "  final String label;",
          "  final int value;",
          "  Counter(this.label, this.value);",
          "",
          "  Counter increment(int by) => Counter(label, value + by);",
          "  String summary() => '$label: $value';",
          "}",
          "",
          "void main() {",
          "  final Counter? initial = Counter('Clicks', 40);",
          "  final Counter current = initial ?? Counter('Fallback', 0);",
          "  print(current.increment(2).summary());",
          "}",
          "",
        ].join("\n"),
      },
      {
        label: "Flosprey Counter",
        description: "Flosprey Counter app using the Flutter API compiled in-browser",
        bundleUrl: "/wasm/build/flutter-counter.json",
        entryPath: "examples/flosprey_counter/src/counter_app.dart",
      },
    ],
  },
  osp: {
    filename: "main.osp",
    prismLang: "osprey",
    presets: [
      {
        label: "Hello",
        code: ['let place = "WebAssembly"', 'print("Hello, ${place}! 40 + 2 = ${40 + 2}")', ""].join("\n"),
      },
      INSTALL.osp,
    ],
  },
  py: {
    filename: "main.py",
    prismLang: "python",
    presets: [
      {
        label: "Hello",
        code: ["def greet(place: str) -> str:", '    return "Hello, " + place + "!"', "", 'print(greet("WebAssembly"))', ""].join("\n"),
      },
      INSTALL.py,
    ],
  },
};
