// [TYPE-GENERICS-NO-WRAP] TypeScript twin of results_beside_values.test.osp (#933).
function whole(x) {
  return x > 0 ? Success(x) : Error("low");
}

function written(x: int): Result<int, string> {
  return x;
}

function told(r: Result<int, string>) {
  return `${r}`;
}

test("a list keeps each result it is given", () => {
  check("literal", "[Success(1), Error(low)]", `${[whole(1), whole(0)]}`);
  check("appended", "[Success(1), Error(low)]", `${listAppend([whole(1)], whole(0))}`);
  check("prepended", "[Error(low), Success(1)]", `${listPrepend([whole(1)], whole(0))}`);
  check("from none", "[Success(9)]", `${listAppend([], whole(9))}`);
  check("wrapped", "[Success(1), Success(5)]", `${listAppend([whole(1)], Success(5))}`);
  check("in a map", "1", `${mapLength(mapSet(Map(), "a", whole(1)))}`);
});

test("a bare value is wrapped where the result is written", () => {
  check("return", "Success(5)", `${written(5)}`);
  check("negative", "Success(-1)", `${written(-1)}`);
  check("parameter", "Success(5) Error(low)", `${told(5)} ${told(whole(0))}`);
});
