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
