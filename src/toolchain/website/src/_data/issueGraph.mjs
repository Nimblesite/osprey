// The open-issue graph that `make -C src/osprey/packages issue-graph` draws into
// target/issue-graph/ [ISSUE-GRAPH-CI]: graph.svg is the picture and graph.json the facts
// behind the page's hover card and details panel. The site builds without them: the
// /docs/issue-graph/ page then says how to make one. Nothing generated is committed.
import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";

const OUT = new URL("../../../../../target/issue-graph/", import.meta.url);
const PANEL = new URL("../../issue-graph/panel.css", import.meta.url);

const read = (name) => {
  const path = fileURLToPath(new URL(name, OUT));
  return existsSync(path) ? readFileSync(path, "utf8") : "";
};

export default function issueGraph() {
  const svg = read("graph.svg");
  // `<` escaped so no issue title can close the embedding <script> element.
  const json = svg ? read("graph.json").replaceAll("<", "\\u003c") : "";
  return { svg, json, panelCss: svg ? readFileSync(fileURLToPath(PANEL), "utf8") : "" };
}
