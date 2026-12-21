// Syntax grammars and starter presets for /wasm/compiler/ [WASM-BROWSER-COMPILER].
import { ospreyGrammar } from "/js/osprey-grammar.mjs";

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
        label: "Web host",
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
        label: "FerroUI Counter",
        description: "Interactive @osprey/ferroui counter compiled in-browser and rendered by FerroUI WebAssembly",
        bundleUrl: "/wasm/build/ferroui-counter.json",
        entryPath: "main.ospml",
      },
      {
        label: "FerroUI (C ABI)",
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
};
