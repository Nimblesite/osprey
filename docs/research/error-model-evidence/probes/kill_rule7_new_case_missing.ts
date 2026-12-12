// Rule 7 acceptance test, TypeScript flavor: the case "timeout" has no `case`. Run live on osprey 0.39.2.
// [PROBE-EXPECT] reject: This match on `LoadError` has no arm for Timeout.
type LoadError = { kind: "notFound" } | { kind: "parse" } | { kind: "timeout" };

function describe(e: LoadError): string {
  switch (e.kind) {
    case "notFound": return "not found";
    case "parse": return "parse";
  }
}

function main() {
  print(describe({ kind: "timeout" }));
}
