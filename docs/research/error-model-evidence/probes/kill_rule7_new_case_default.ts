// Rule 7 acceptance test, TypeScript flavor: `default` over the cases of a union. Run live on osprey 0.39.2.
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
