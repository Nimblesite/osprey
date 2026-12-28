// [FLAVOR-TS-ISARRAY] TypeScript twin of family_questions.test.osp. JavaScript
// asks only one of the three questions, `Array.isArray`, and gives these answers.
interface Point {
  readonly x: int;
  readonly items: readonly int[];
}

function half(n): int {
  return n;
}

function asked(value) {
  return `${Array.isArray(value)}`;
}

function unknown(value: unknown) {
  return asked(value);
}

function kind(value: unknown) {
  if (Array.isArray(value)) {
    return "list";
  } else {
    return "other";
  }
}

test("a value of a known type says which family it is", () => {
  check("list", "true", asked([1]));
  check("empty list", "true", asked([]));
  check("list of lists", "true", asked([["é"], []]));
  check("list of functions", "true", asked([half]));
  check("map", "false", asked(new Map<string, int>()));
  check("function", "false", asked(half));
  check("lambda", "false", asked((n) => n + 1));
  check("least int", "false", asked(0 - 9223372036854775807));
  check("float", "false", asked(0.5));
  check("bool", "false", asked(true));
  check("empty text", "false", asked(""));
  check("text that looks like a list", "false", asked("[1]"));
  check("record that holds a list", "false", asked({ x: 1, items: [1] } satisfies Point));
});

test("a value of an unknown type says the same", () => {
  check("list", "true", unknown([1]));
  check("function", "false", unknown(half));
  check("text", "false", unknown("[1]"));
  check("record", "false", unknown({ x: 1, items: [] } satisfies Point));
});

test("the answer decides a branch and joins other conditions", () => {
  check("kinds", "list other", `${kind([])} ${kind("")}`);
  check("not", "false", `${!Array.isArray([1])}`);
  check("and", "true", `${Array.isArray([1]) && !Array.isArray(1)}`);
  check("or", "true", `${Array.isArray(1) || Array.isArray([1])}`);
  check("answer of an answer", "false", `${Array.isArray(Array.isArray([1]))}`);
});
