// The open-issue graph that `make -C src/osprey/packages issue-graph` draws into
// target/issue-graph/graph.svg [ISSUE-GRAPH-CI]. The site builds without it: the
// /docs/issue-graph/ page then says how to make one. Nothing generated is committed.
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const GRAPH = fileURLToPath(new URL("../../../../../target/issue-graph/graph.svg", import.meta.url));

export default function issueGraph() {
  return { svg: existsSync(GRAPH) ? readFileSync(GRAPH, "utf8") : "" };
}
