// Live probe for Rule 7 / TypeScript flavor lowering (OspreyPi6 Step 3 + NeonFx):
// Under osprey 0.39.1 (`osprey-syntax/src/typescript/statements.rs:461-464`),
// `case "error": return 0;` lowers to bare `Pattern::Binding("Error")` because no field is read.
// Draft 7 fixes this by desugaring failure cases to `Failure { error: _ }` (never a bare binding).
function f(s: string) {
  const r = parseInt(s);
  switch (r.kind) {
    case "success": return r.value;
    case "error": return 0;
  }
}

function main() {
  print(`${f("nope")}`);
}
