// TextMate grammar tests for both Osprey flavors: one named regression per
// defect found on real files, so a reintroduced bug names itself. Nothing
// executed the grammars until these tests existed, and a wrong scope still
// renders — just in the wrong colour — so only an assertion notices. The
// corpus-wide invariant sweep lives in grammar-corpus.test.ts.

import * as assert from "assert";
import * as fs from "fs";
import * as path from "path";
import { extensionRoot } from "./osprey-test-env";
import {
  assertEveryScoped,
  assertScoped,
  grammarFor,
  scopesOf,
  tokenize,
} from "./grammar-harness";

suite("TextMate grammars", () => {
  test("both grammars declare the scopes package.json contributes", async () => {
    const manifest = JSON.parse(
      fs.readFileSync(path.join(extensionRoot, "package.json"), "utf8"),
    ) as { contributes: { grammars: { scopeName: string; path: string }[] } };
    for (const contributed of manifest.contributes.grammars) {
      const grammar = JSON.parse(
        fs.readFileSync(path.join(extensionRoot, contributed.path), "utf8"),
      ) as { scopeName: string };
      assert.strictEqual(
        grammar.scopeName,
        contributed.scopeName,
        `${contributed.path} declares the contributed scope`,
      );
      await grammarFor(contributed.scopeName);
    }
  });

  // A match arm is the single most common construct in an ML program, and
  // every one of them was mis-tokenized: `function-heads` ended on `(=)(?!=)`,
  // which excludes `==` but not `=>`, so `true => ...` parsed as a function
  // named `true` being defined at column 0. A column-0 match beats the boolean
  // and arrow rules on POSITION regardless of list order, so the arm's `=>`
  // was split into `=` and `>` and the whole arm lost its colours.
  test("ML match arms keep their boolean, arrow and pattern scopes", async () => {
    const grammar = await grammarFor("source.osprey-ml");
    const tokens = tokenize(
      grammar,
      [
        "find doc id index count = match index >= count",
        '    true => LocalNote(note = "", priority = "normal")',
        "    false => find doc id (index + 1) count",
      ].join("\n"),
    );
    assertScoped(tokens, "true", "constant.language.boolean");
    assertScoped(tokens, "false", "constant.language.boolean");
    assertScoped(tokens, "=>", "keyword.operator.arrow");
    assert.ok(
      !tokens.some(
        (t) =>
          t.text === "true" &&
          t.scopes.join("|").includes("entity.name.function"),
      ),
      "a match arm is not a function definition",
    );
    // The real binding on line 1 still reads as one.
    assertScoped(tokens, "find", "entity.name.function");
    assertScoped(tokens, "match", "keyword.control");
  });

  test("or-pattern pipes are operators in both flavors", async () => {
    for (const scope of ["source.osprey", "source.osprey-ml"]) {
      const grammar = await grammarFor(scope);
      const tokens = tokenize(grammar, "    Space | Tab | Digit(0 | 1) => 1");
      assertEveryScoped(tokens, "|", "keyword.operator");
      assertScoped(
        tokenize(grammar, "type Glyph = Space | Tab"),
        "|",
        "punctuation.separator",
      );
    }
    const grammar = await grammarFor("source.osprey");
    assertScoped(
      tokenize(grammar, "let f = |x| => x"),
      "|",
      "punctuation.definition.parameters",
    );
  });

  test("ML `?:` is one error-propagation operator", async () => {
    const grammar = await grammarFor("source.osprey-ml");
    const tokens = tokenize(grammar, "doc = jsonParse source ?: 0");
    assertScoped(tokens, "?:", "keyword.operator");
    assert.ok(
      !tokens.some((t) => t.text === "?"),
      "`?:` must not split into a bare `?` and a separator",
    );
  });

  // [PROOF-SOURCE-SURFACE] The dependent surface writes `@Name` for a name with
  // every argument given, `Name.{0, 1}` for its universes, and `∀`, `λ`, `→`.
  test("ML dependent surface colours `@`, universes and quantifiers", async () => {
    const grammar = await grammarFor("source.osprey-ml");
    const line =
      "    theorem t : ∀ (x : Nat), @Eq.{1} Nat x x → Prod.{0, 0} A B := λ (x : Nat) => @Eq.refl.{1} Nat x";
    const tokens = tokenize(grammar, line);
    assertEveryScoped(tokens, "@", "keyword.operator.explicit");
    assert.strictEqual(tokens.filter((t) => t.text === "@").length, 2);
    assertScoped(tokens, "∀", "keyword.operator.quantifier");
    assertScoped(tokens, "λ", "keyword.operator.quantifier");
    assertScoped(tokens, "→", "keyword.operator.arrow");
    assertScoped(tokens, "=>", "keyword.operator.arrow");
    assertScoped(tokens, ":=", "keyword.operator.mutation");
    assertEveryScoped(tokens, ".", "punctuation.accessor");
    for (const token of tokens.filter((t) => t.text.trim() !== "")) {
      assert.ok(
        token.scopes.some(
          (scope) => !scope.startsWith("meta.") && scope !== "source.osprey-ml",
        ),
        `\`${token.text}\` rendered with no colour`,
      );
    }
    // `@` stays an operator beside a lower-case name too.
    assertScoped(
      tokenize(grammar, "    def d : Prop := @x"),
      "@",
      "keyword.operator.explicit",
    );
  });

  // `export` matched at the same column as the binding rule and won, so the
  // exported name — the one thing a reader scans for — stayed unhighlighted.
  test("ML export binding names both the modifier and the function", async () => {
    const grammar = await grammarFor("source.osprey-ml");
    const tokens = tokenize(grammar, "export get source id =\n    found");
    assertScoped(tokens, "export", "storage.modifier.export");
    assertScoped(tokens, "get", "entity.name.function");
    assertScoped(tokens, "source id", "variable.parameter");
    // An exported function can be named `string`.
    const primitive = tokenize(grammar, "export string text = text");
    assertScoped(primitive, "string", "entity.name.function");
    assertScoped(primitive, "string", "meta.export.binding");
    assertScoped(primitive, "text", "variable.parameter");
    // Parameter and return type positions retain their primitive scope.
    assertEveryScoped(
      tokenize(grammar, "oobMessage : (string, int) -> string"),
      "string",
      "support.type.primitive",
    );
  });

  // `mut counter = 0` is a mutable binding, not a function named `mut`.
  test("ML mutable bindings keep the keyword and the bound name apart", async () => {
    const grammar = await grammarFor("source.osprey-ml");
    const tokens = tokenize(grammar, "    mut counter = 0");
    assertScoped(tokens, "mut", "keyword.declaration");
    assertScoped(tokens, "counter", "entity.name.function");
  });

  // The `type` block ended at the first newline, so a record's fields — which
  // live on the following indented lines — were never inside it. The generic
  // `keywords` rule also consumed `type`, `namespace`, `module` and `import`
  // at the same column as the declaration rules, making those rules dead.
  test("ML type declarations highlight their name and field lines", async () => {
    const grammar = await grammarFor("source.osprey-ml");
    const tokens = tokenize(
      grammar,
      [
        "type LocalNote =",
        "    note : string",
        "    priority : string",
        "",
        "module Annotations",
      ].join("\n"),
    );
    assertScoped(tokens, "type", "keyword.declaration.type");
    assertScoped(tokens, "LocalNote", "entity.name.type");
    assertScoped(tokens, "note", "variable.other.member");
    assertScoped(tokens, "string", "support.type.primitive");
    assertScoped(tokens, "module", "keyword.declaration.module");
    assertScoped(tokens, "Annotations", "entity.name.type.module");
  });

  test("ML namespace and import declarations name what follows them", async () => {
    const grammar = await grammarFor("source.osprey-ml");
    const tokens = tokenize(grammar, "namespace mobile\nimport bank::Json");
    assertScoped(tokens, "namespace", "keyword.declaration.namespace");
    assertScoped(tokens, "mobile", "entity.name.namespace");
    assertScoped(tokens, "import", "keyword.control.import");
    assertScoped(tokens, "bank::Json", "entity.name.type.module");
  });

  // Algebraic effects are a flagship feature and the Default grammar had no
  // rule for any of their keywords: `effect`, `handle`, `perform`, `resume`
  // and the `in` terminator all rendered as plain identifiers.
  test("Default flavor highlights the effect vocabulary", async () => {
    const grammar = await grammarFor("source.osprey");
    const tokens = tokenize(
      grammar,
      [
        "effect ArithmeticFailure {",
        "    decide: fn(string) -> int",
        "}",
        "fn preserveFailure(a, b) = handle ArithmeticFailure",
        "    decide message => resume(perform Other.ask())",
        "in addThroughPolicy(a, b)",
      ].join("\n"),
    );
    for (const [word, scope] of [
      ["effect", "keyword.declaration"],
      ["handle", "keyword.control"],
      ["resume", "keyword.control"],
      ["perform", "keyword.control"],
      ["in", "keyword.control"],
    ] as const) {
      assertScoped(tokens, word, scope);
    }
  });

  test("ML flavor highlights extern, resume and fiber syntax", async () => {
    const grammar = await grammarFor("source.osprey-ml");
    const tokens = tokenize(
      grammar,
      [
        "extern sqlite3_open (filename : string) (ppDb : Ptr) -> int",
        "answer = handle Prompt",
        "    ask => resume 7",
        "    in await (spawn (work ()))",
      ].join("\n"),
    );
    assertScoped(tokens, "extern", "keyword.declaration");
    assertScoped(tokens, "resume", "keyword.control");
    assertScoped(tokens, "await", "keyword.fiber");
    assertScoped(tokens, "spawn", "keyword.fiber");
  });

  // `once`, `many` and `replayable` qualify an operation; the SAME words are
  // legal operation names, which src/osprey/tests/effects/multiplicity pins deliberately.
  // The rule requires the qualified operation to follow, so both readings keep
  // their colours — a blanket keyword rule would have mis-coloured real code.
  test("multiplicity modifiers stay distinct from identically named operations", async () => {
    for (const scope of ["source.osprey", "source.osprey-ml"]) {
      const grammar = await grammarFor(scope);
      const modifier = tokenize(grammar, "    once charge: fn(int) -> int");
      assertScoped(modifier, "once", "storage.modifier.multiplicity");
      assertScoped(modifier, "charge", "entity.name.function.effect");

      const operationName = tokenize(grammar, "    once: fn() -> int");
      assert.ok(
        !scopesOf(operationName, "once").includes("storage.modifier"),
        `${scope}: an operation named \`once\` is not a modifier`,
      );
    }
  });

  test("`static` qualifies a staged effect at declaration and discharge", async () => {
    const grammar = await grammarFor("source.osprey");
    const declared = tokenize(grammar, "static effect Scale {");
    assertScoped(declared, "static", "storage.modifier.static");
    const discharged = tokenize(grammar, "let total = handle static Scale");
    assertScoped(discharged, "static", "storage.modifier.static");
  });

  // The effect's own name followed `effect` with no rule of its own, so
  // `Tensor` in `export static effect Tensor<B> {` fell through to the plain
  // identifier colour while every other declared type is a type. The same
  // name at the discharge (`handle static Tensor<GpuBuffer<float>>`) and in
  // a qualified `handle Backends::Tensor` reads as that type too.
  test("an effect's name is a type at its declaration and its discharge in both flavors", async () => {
    for (const [scope, declaration, discharge] of [
      [
        "source.osprey",
        "export static effect Tensor<B> {",
        "handle static Tensor<GpuBuffer<float>> {",
      ],
      [
        "source.osprey-ml",
        "export static effect Tensor B",
        "handle static Tensor<GpuBuffer<float>>",
      ],
    ] as const) {
      const grammar = await grammarFor(scope);
      const declared = tokenize(grammar, declaration);
      assertScoped(declared, "effect", "keyword.declaration.effect");
      assertScoped(declared, "static", "storage.modifier.static");
      assertScoped(declared, "Tensor", "entity.name.type.effect");
      const discharged = tokenize(grammar, discharge);
      assertScoped(discharged, "handle", "keyword.control");
      assertScoped(discharged, "Tensor", "entity.name.type.effect");
      assertScoped(discharged, "GpuBuffer", "entity.name.type");
      const qualified = tokenize(grammar, "handle Backends::Tensor");
      assertScoped(qualified, "Backends::Tensor", "entity.name.type.effect");
    }
  });

  // osprey-ai's src/osprey/examples/llms/gpt2/model/backends.osp verbatim. The `type` declaration rule
  // sat after `keywords`, whose `type` alternative matched at the same column
  // and won, so every alias name rendered uncoloured. The rule that coloured
  // capitalised names was never included anywhere, so `B`, `List` and
  // `Kernel` in a signature had no scope at all; primitives read as
  // variables; `->` split into a minus and a greater-than; and an operation
  // name read as a variable.
  test("Default type aliases, effect operations and their signatures are coloured", async () => {
    const grammar = await grammarFor("source.osprey");
    const tokens = tokenize(
      grammar,
      [
        "export type Kernel = fn(int) -> float",
        "export static effect Tensor<B> {",
        "    build: fn(int, Kernel) -> B",
        "    fromList: fn(List<float>) -> B",
        "}",
      ].join("\n"),
    );
    assertEveryScoped(tokens, "Kernel", "entity.name.type");
    assertEveryScoped(tokens, "B", "entity.name.type");
    assertEveryScoped(tokens, "List", "entity.name.type");
    assertEveryScoped(tokens, "int", "support.type.primitive");
    assertEveryScoped(tokens, "float", "support.type.primitive");
    assertEveryScoped(tokens, "->", "keyword.operator.arrow");
    assertEveryScoped(tokens, "<", "punctuation.definition.typeparameters");
    assertScoped(tokens, "build", "entity.name.function.effect");
    assertScoped(tokens, "fromList", "entity.name.function.effect");
  });

  test("Default generic declarations, record fields and handler arms name their parts", async () => {
    const grammar = await grammarFor("source.osprey");
    const tokens = tokenize(
      grammar,
      [
        "type Box<T> = { value: T }",
        "type Point = {",
        "    x: int,",
        "    y: int",
        "}",
        "fn groupAt<T>(xs: List<T>, at) -> T = xs",
        "handle static Tensor<List<float>> {",
        "    build n f => range(0, n) |> map(f)",
        '    device => "lists"',
        "}",
      ].join("\n"),
    );
    assertScoped(tokens, "Box", "entity.name.type");
    assertScoped(tokens, "Point", "entity.name.type");
    assertEveryScoped(tokens, "T", "entity.name.type");
    assertScoped(tokens, "value", "variable.other.member");
    assertScoped(tokens, "x", "variable.other.member");
    assertScoped(tokens, "groupAt", "entity.name.function");
    assertScoped(tokens, "xs", "variable.parameter");
    assertScoped(tokens, "at", "variable.parameter");
    assertScoped(tokens, "build", "entity.name.function.effect");
    assertScoped(tokens, "n f", "variable.parameter");
    assertScoped(tokens, "device", "entity.name.function.effect");
  });

  // `keywords` claimed `fn`, `namespace`, `module`, `signature` and `import`
  // at the same column as their declaration rules, which were therefore dead:
  // the declared name of every one rendered as a plain identifier.
  test("Default declarations name what follows their keyword", async () => {
    const grammar = await grammarFor("source.osprey");
    const tokens = tokenize(
      grammar,
      [
        "namespace gpt2;",
        "import gpt2::Tokenizer",
        "module Backends {",
        "    fn add(a, b) = a + b",
        "}",
        "signature Store {",
        "}",
      ].join("\n"),
    );
    assertScoped(tokens, "gpt2", "entity.name.namespace");
    assertScoped(tokens, "gpt2::Tokenizer", "entity.name.type.module");
    assertScoped(tokens, "Backends", "entity.name.type.module");
    assertScoped(tokens, "add", "entity.name.function");
    assertScoped(tokens, "a", "variable.parameter");
    assertScoped(tokens, "Store", "entity.name.type.interface");
  });

  // `strings` matched the same `"` as `interpolated-strings` and came first,
  // so `${…}` never highlighted; the integer rule preceded the float rule, so
  // `0.5` split in three; `=` preceded `==`; and `?`, `?:` and `%` had no rule.
  test("Default operators, floats and interpolations stay whole", async () => {
    const grammar = await grammarFor("source.osprey");
    const tokens = tokenize(
      grammar,
      'let ok = a == b && n % 2 != 0 ? 0.5 : total ?: 1\nprint("sum ${count + 1}")',
    );
    for (const [text, scope] of [
      ["==", "keyword.operator.comparison"],
      ["!=", "keyword.operator.comparison"],
      ["%", "keyword.operator.arithmetic"],
      ["?", "keyword.operator.ternary"],
      ["?:", "keyword.operator.error-propagation"],
      ["0.5", "constant.numeric.float"],
      ["count", "meta.embedded.expression"],
    ] as const) {
      assertScoped(tokens, text, scope);
    }
  });

  // The ML flavor coloured primitives only inside a `type` block and had no
  // rule for brackets or generic arguments, so a signature line rendered its
  // types as variables and `<` as a comparison.
  test("ML signatures colour primitives, generic arguments and brackets", async () => {
    const grammar = await grammarFor("source.osprey-ml");
    const tokens = tokenize(
      grammar,
      "oobMessage : (GpuBuffer<int>, int) -> string\nxs = [[1], []]",
    );
    assertEveryScoped(tokens, "int", "support.type.primitive");
    assertScoped(tokens, "string", "support.type.primitive");
    assertScoped(tokens, "GpuBuffer", "entity.name.type");
    assertScoped(tokens, "<", "punctuation.definition.typeparameters");
    assertScoped(tokens, "[", "punctuation");
  });

  // A contract of spec 0058 is written as a `//` line, and both grammars
  // coloured it as a comment: the specification of a function was the dimmest
  // text on the screen and read as a remark nobody had to keep true.
  for (const [scope, flavor] of [
    ["source.osprey", "osprey"],
    ["source.osprey-ml", "osprey-ml"],
  ] as const) {
    test(`${flavor} contract lines are code under a contract keyword, not comments`, async () => {
      const grammar = await grammarFor(scope);
      const tokens = tokenize(
        grammar,
        [
          "// @law lo <= clamp(x, lo, hi) <= hi when lo <= hi",
          "//@demands count != 0",
          "    // @ensures result == @old(total) + 1 @by(lia)",
          "// @bound p in 0..100",
          "// @requires forall i in 0..n => perform Ledger.withdraw(i) <= 42",
          "// an ordinary remark about @law and when",
          "/// @law documentation stays documentation",
          "// @lawless is not a contract",
          "x = 1 // @invariant x >= 0",
          '// @law concat("a // b", "c\\"d") == "a // bc"',
          "// osprey: types=bounded flavor=ml",
          "// osprey is a language: types=none",
        ].join("\n"),
      );
      const on = (line: number) => tokens.filter((t) => t.line === line);
      const contract = `meta.contract.${flavor}`;
      for (const line of [1, 2, 3, 4, 5]) {
        for (const token of on(line)) {
          assert.ok(
            token.scopes.includes(contract) &&
              !token.scopes.join("|").includes("comment"),
            `line ${line} ${JSON.stringify(token.text)} is contract code, got ${token.scopes.join("|")}`,
          );
        }
      }
      for (const [line, keyword] of [
        [1, "@law"],
        [2, "@demands"],
        [3, "@ensures"],
        [4, "@bound"],
        [5, "@requires"],
      ] as const) {
        assertScoped(on(line), keyword, `keyword.other.contract.${flavor}`);
        assertScoped(
          on(line),
          "//",
          `punctuation.definition.contract.${flavor}`,
        );
      }
      assertScoped(on(1), "clamp", "entity.name.function");
      assertScoped(on(1), "when", "keyword.control.contract");
      assertEveryScoped(on(1), "<=", "keyword.operator");
      assertScoped(on(2), "!=", "keyword.operator");
      assertScoped(on(2), "0", "constant.numeric");
      assertScoped(on(3), "result", "variable.language.result");
      assertScoped(on(3), "@old", "keyword.other.contract");
      assertScoped(on(3), "@by", "keyword.other.contract");
      assertScoped(on(4), "in", "keyword.control.contract");
      assertScoped(on(4), "..", "keyword.operator.range");
      assertScoped(on(4), "100", "constant.numeric");
      assertScoped(on(5), "forall", "keyword.control.contract");
      assertScoped(on(5), "perform", "keyword.control.contract");
      assertScoped(on(5), "Ledger", "entity.name.type");
      assertScoped(on(5), "42", "constant.numeric");
      for (const line of [6, 7, 8]) {
        for (const token of on(line)) {
          assert.ok(
            token.scopes.join("|").includes("comment") &&
              !token.scopes.includes(contract),
            `line ${line} ${JSON.stringify(token.text)} stays a comment, got ${token.scopes.join("|")}`,
          );
        }
      }
      // A contract after code on the same line, and the code before it.
      assertScoped(on(9), "@invariant", `keyword.other.contract.${flavor}`);
      assertScoped(on(9), "1", "constant.numeric");
      // A string inside a contract is a string, `//` and escapes included.
      for (const token of on(10)) {
        assert.ok(
          token.scopes.includes(contract) &&
            !token.scopes.join("|").includes("comment"),
          `line 10 ${JSON.stringify(token.text)} is contract code, got ${token.scopes.join("|")}`,
        );
      }
      for (const text of ['"a // b"', '"c\\"d"', '"a // bc"']) {
        assertScoped(on(10), text, "string.quoted.double");
      }
      assertScoped(on(10), "==", "keyword.operator");
      // The header that picks a module's checker is a directive, not a remark.
      const directive = `meta.directive.${flavor}`;
      for (const token of on(11)) {
        assert.ok(
          token.scopes.includes(directive) &&
            !token.scopes.join("|").includes("comment"),
          `line 11 ${JSON.stringify(token.text)} is a directive, got ${token.scopes.join("|")}`,
        );
      }
      assertScoped(on(11), "osprey", `keyword.other.directive.${flavor}`);
      assertScoped(on(11), "types", "variable.parameter.directive");
      assertScoped(on(11), "flavor", "variable.parameter.directive");
      assertScoped(on(11), "bounded", "entity.name.type.discipline");
      assertScoped(on(11), "ml", "entity.name.type.discipline");
      for (const token of on(12)) {
        assert.ok(
          token.scopes.join("|").includes("comment") &&
            !token.scopes.includes(directive),
          `line 12 ${JSON.stringify(token.text)} stays a comment, got ${token.scopes.join("|")}`,
        );
      }
      // The contract ends with its line: the next line is ordinary code.
      const after = tokenize(grammar, "// @law f(x) == x\ny = 2");
      assert.ok(
        !after
          .filter((t) => t.line === 2)
          .some((t) => t.scopes.includes(contract)),
      );
    });
  }

  test("osprey-ml block contracts (* @law ... *) highlight as code while (** doc *) stays comment", async () => {
    const grammar = await grammarFor("source.osprey-ml");
    const tokens = tokenize(
      grammar,
      [
        "(* @law clamp(x, lo, hi) >= lo when lo <= hi *)",
        "(** @law doc comment stays doc comment *)",
        "(* ordinary block comment *)",
      ].join("\n"),
    );
    const on = (line: number) => tokens.filter((t) => t.line === line);
    for (const token of on(1)) {
      assert.ok(
        token.scopes.includes("meta.contract.osprey-ml") &&
          !token.scopes.join("|").includes("comment"),
        `line 1 ${JSON.stringify(token.text)} is contract, got ${token.scopes.join("|")}`,
      );
    }
    assertScoped(on(1), "@law", "keyword.other.contract.osprey-ml");
    assertScoped(on(1), "clamp", "entity.name.function");
    assertScoped(on(1), "when", "keyword.control.contract");
    for (const line of [2, 3]) {
      for (const token of on(line)) {
        assert.ok(
          token.scopes.join("|").includes("comment") &&
            !token.scopes.includes("meta.contract.osprey-ml"),
          `line ${line} ${JSON.stringify(token.text)} stays comment, got ${token.scopes.join("|")}`,
        );
      }
    }
  });

  test("Python flavor injection grammar highlights # @law and # osprey: contracts, never inside strings or non-Osprey tooling", async () => {
    const grammar = await grammarFor("source.python");
    const tokens = tokenize(
      grammar,
      [
        "# osprey: flavor=python types=contracts",
        "# @law lo <= clamp(x, lo, hi) <= hi when lo <= hi",
        "# @ensures result == @old(total) + 1",
        "# @type NonEmpty = List<int>",
        "# ordinary remark about @law",
        "## double-hash remark about @law",
        "# @type: ignore",
        "x = 1  # @requires n > 0",
        's = "# @law inside string stays string"',
      ].join("\n"),
    );
    const on = (line: number) => tokens.filter((t) => t.line === line);
    assertScoped(on(1), "osprey", "keyword.other.directive.osprey-python");
    assertScoped(
      on(1),
      "contracts",
      "entity.name.type.discipline.osprey-python",
    );
    for (const line of [2, 3, 4]) {
      for (const token of on(line)) {
        assert.ok(
          token.scopes.includes("meta.contract.osprey-python") &&
            !token.scopes.join("|").includes("comment"),
          `py line ${line} ${JSON.stringify(token.text)} is contract, got ${token.scopes.join("|")}`,
        );
      }
    }
    assertScoped(on(2), "@law", "keyword.other.contract.osprey-python");
    assertScoped(on(2), "clamp", "entity.name.function");
    assertScoped(on(2), "when", "keyword.control.contract");
    assertScoped(on(3), "result", "variable.language.result");
    assertScoped(on(3), "@old", "keyword.other.contract");
    assertScoped(on(4), "@type", "keyword.other.contract.osprey-python");
    for (const line of [5, 6, 7]) {
      for (const token of on(line)) {
        assert.ok(
          token.scopes.join("|").includes("comment") &&
            !token.scopes.includes("meta.contract.osprey-python"),
          `py line ${line} stays comment, got ${token.scopes.join("|")}`,
        );
      }
    }
    assert.ok(
      on(8).every((t) => !t.scopes.includes("meta.contract.osprey-python")),
      "trailing # @requires after code is ignored by checker and must stay a comment",
    );
    assert.ok(
      on(9).every((t) => !t.scopes.includes("meta.contract.osprey-python")),
      "string literal containing # @law must not trigger contract injection",
    );
  });

  for (const hostScope of ["source.ts", "source.tsx", "source.dart"] as const) {
    test(`${hostScope} injection grammar highlights // @law, /* @requires */ and // osprey: directives, ignoring JSDoc @type {Foo}`, async () => {
      const grammar = await grammarFor(hostScope);
      const tokens = tokenize(
        grammar,
        [
          "// osprey: flavor=typescript types=contracts",
          "// @law lo <= clamp(x, lo, hi) <= hi when lo <= hi",
          "/* @requires x in 0..100 */",
          "// @type Positive = int",
          "// plain remark about @law",
          "/// @law doc comment stays doc",
          "/** @requires jsdoc stays doc */",
          "// @type {Foo}",
          "/* @type {string} */",
          "const x = 1; // @requires x > 0",
          'const s = "// @law inside string";',
        ].join("\n"),
      );
      const on = (line: number) => tokens.filter((t) => t.line === line);
      assertScoped(on(1), "osprey", "keyword.other.directive.osprey-slash");
      assertScoped(
        on(1),
        "contracts",
        "entity.name.type.discipline.osprey-slash",
      );
      for (const line of [2, 3, 4]) {
        for (const token of on(line)) {
          assert.ok(
            token.scopes.includes("meta.contract.osprey-slash") &&
              !token.scopes.join("|").includes("comment"),
            `${hostScope} line ${line} ${JSON.stringify(token.text)} is contract, got ${token.scopes.join("|")}`,
          );
        }
      }
      assertScoped(on(2), "@law", "keyword.other.contract.osprey-slash");
      assertScoped(on(2), "clamp", "entity.name.function");
      assertScoped(on(3), "@requires", "keyword.other.contract.osprey-slash");
      assertScoped(on(3), "..", "keyword.operator.range");
      assertScoped(on(4), "@type", "keyword.other.contract.osprey-slash");
      for (const line of [5, 6, 7, 8, 9]) {
        for (const token of on(line)) {
          assert.ok(
            token.scopes.join("|").includes("comment") &&
              !token.scopes.includes("meta.contract.osprey-slash"),
            `${hostScope} line ${line} stays comment, got ${token.scopes.join("|")}`,
          );
        }
      }
      assert.ok(
        on(10).every((t) => !t.scopes.includes("meta.contract.osprey-slash")),
        `trailing // @requires in ${hostScope} must stay a comment`,
      );
      assert.ok(
        on(11).every((t) => !t.scopes.includes("meta.contract.osprey-slash")),
        `string literal in ${hostScope} must not trigger contract injection`,
      );
    });
  }
});
