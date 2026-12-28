// [TYPE-GENERICS-EMPTY] TypeScript twin of empty_values_under_a_name.test.osp,
// sharing its golden (#942).
type Person = { readonly name: string; readonly age: int };

const words = [];
const table = Map();
const failed = Error("failed");

function made() {
  return [];
}

function or(found, fallback) {
  switch (found.kind) {
    case "success":
      return found.value;
    case "error":
      return fallback;
  }
}

function whole(x): Result<int, string> {
  return Success(x);
}

function reason(r) {
  switch (r.kind) {
    case "success":
      return r.value + "";
    case "error":
      return r.message;
  }
}

test("an empty list or map is of the type each use gives it", () => {
  check("text", "no", or(listGet(words, 0), "no"));
  check("numbers", "7 2.5", `${or(listGet(words, 0), 7)} ${or(listGet(words, 9), 2.5)}`);
  check("record", "Ann", or(listGet(words, 0), { name: "Ann", age: 3 } satisfies Person).name);
  check("nested", "[[]] [[], [1]]", `${listAppend(words, [])} ${listAppend(listAppend(words, []), [1])}`);
  check("result", "[Success(1)]", `${listAppend(words, whole(1))}`);
  const grown = listAppend(words, "x");
  const more = listAppend(words, 7);
  check("the name stays empty", "[] 0 1 1", `${words} ${words.length} ${grown.length} ${more.length}`);
  check("returned", "t 5", `${or(listGet(made(), 0), "t")} ${or(listGet(made(), 0), 5)}`);
  const larger = mapSet(table, "k", 1.5);
  check("map", "0 1 1.5 gone 4", `${mapLength(table)} ${mapLength(larger)} ${or(mapGet(larger, "k"), 0.5)} ${or(mapGet(table, "k"), "gone")} ${or(mapGet(table, "k"), 4)}`);
});

test("a bare error or success is of the type each use gives it", () => {
  check("each type", "z 4 1.5", `${or(failed, "z")} ${or(failed, 4)} ${or(failed, 1.5)}`);
  check("in a list", "[Success(1), Error(failed)]", `${[whole(1), failed]}`);
  check("text", "failed", reason(failed));
});
