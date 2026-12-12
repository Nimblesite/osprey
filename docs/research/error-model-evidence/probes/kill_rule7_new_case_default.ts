// Rule 7 acceptance test, TypeScript flavor: `default` over the cases of a union. Run live on osprey 0.39.2.
// [PROBE-EXPECT] reject: `default` is not supported in a `switch`. List every `kind` with its own `case`.
type LoadError = { kind: "notFound" } | { kind: "parse" } | { kind: "timeout" };

function describe(e: LoadError): string {
  switch (e.kind) {
    case "notFound": return "not found";
    default: return "something else";
  }
}

function main() {
  print(describe({ kind: "timeout" }));
}
