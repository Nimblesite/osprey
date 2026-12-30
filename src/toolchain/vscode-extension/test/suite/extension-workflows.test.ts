// Public extension E2E and rendering boundary workflows covering framed layout
// defaults/errors, webview control edge cases, and Module Explorer command/hover paths.

import * as assert from "assert";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";
import * as sinon from "sinon";
import * as vscode from "vscode";
import {
  ModuleExplorerProvider,
  projectChildren,
  type ModuleNode,
  type ProjectNode,
} from "../../client/src/module-explorer";
import { renderFrame } from "../../client/src/osprey-ui/frame";
import { renderShown } from "../../client/src/osprey-ui/webview/render";
import {
  FLAGS,
  type Control,
  type Shown,
} from "../../client/src/osprey-ui/webview/rows";
import { EXTENSION_ID } from "./profiler-kit";

const BASE_FRAME = {
  grow: false,
  width: 0,
  height: 0,
  top: 4,
  right: 4,
  bottom: 4,
  left: 4,
  radius: 2,
  fill: "",
  line: "",
};
const BASE_LOOK = {
  ink: 0xffffffff,
  fill: 0,
  size: 14,
  padding: 4,
  spacing: 4,
  radius: 2,
  weight: 400,
};
const BASE_FIT = { width: 0, height: 0, grow: 0, flags: 0, border: 0 };

function control(partial: Partial<Control> & Pick<Control, "kind">): Control {
  return {
    action: null,
    words: "",
    hint: "",
    look: BASE_LOOK,
    fit: BASE_FIT,
    value: 0,
    children: [],
    ...partial,
  };
}

function makeProvider(dir: string, file: string): ModuleExplorerProvider {
  return new ModuleExplorerProvider({
    projectRoots: () => [dir],
    sourceGraph: async () => ({ ok: { sources: [file], declarations: [] } }),
    packageGraph: async () => ({
      ok: { direct: [], packages: [], findings: [] },
    }),
    plainSources: async () => [],
    hasUnsavedEdits: () => false,
    trusted: () => true,
  });
}

suite("Extension Workflows", () => {
  test("framed layout defaults omitted gap, ink, name and validates lineEdge and style", () => {
    const html = renderFrame(
      {
        style: { ...BASE_FRAME, align: "end", lineEdge: "top", line: "border" },
        body: "hi",
      },
      (b) => String(b),
    );
    for (const part of [
      "--osp-stack-align:flex-end",
      "--osp-stack-gap:0px",
      "border-top:1px solid var(--osp-brand-border)",
      ">hi</div>",
    ]) {
      assert.ok(html.includes(part), `missing ${part} in ${html}`);
    }
    assert.ok(
      html.includes('class="osp-framed"'),
      "omitted name must not emit role class",
    );
    assert.ok(
      !renderFrame(
        { style: { ...BASE_FRAME, ink: "" }, body: "" },
        () => "",
      ).includes("--osp-frame-ink"),
    );
    assert.throws(
      () => renderFrame({ style: null, body: "" }, () => ""),
      /application-authored style/,
    );
    assert.throws(
      () =>
        renderFrame(
          { style: { ...BASE_FRAME, lineEdge: "diagonal" }, body: "" },
          () => "",
        ),
      /lineEdge/,
    );
  });

  test("webview control renderer handles passive, disabled, toggle, picker, canvas, sheet and unknown rows", () => {
    const shown: Shown = {
      controls: [
        control({
          kind: "press",
          action: null,
          words: "Passive",
          fit: { ...BASE_FIT, flags: FLAGS.disabled },
        }),
        control({
          kind: "toggle",
          action: 4,
          words: "Off",
          fit: { ...BASE_FIT, flags: FLAGS.disabled },
        }),
        control({
          kind: "toggle",
          action: 5,
          words: "On",
          fit: { ...BASE_FIT, flags: FLAGS.chosen },
        }),
        control({ kind: "picker", action: 6, words: "Pick", children: [99] }),
        control({ kind: "canvas", action: null }),
        control({ kind: "sheet", action: null, children: [0] }),
        control({ kind: "field", words: "told" }),
      ],
      roots: [0, 1, 2, 3, 4, 5, 6, 99],
      scenes: new Map(),
    };
    const html = renderShown(shown);
    for (const part of [
      "osp-view-press",
      " disabled",
      'aria-checked="false"',
      'aria-checked="true"',
      'data-ordinal="-1"',
      "osp-view-sheet",
    ]) {
      assert.ok(html.includes(part), `missing ${part} in ${html}`);
    }
    assert.ok(
      !html.includes("osp-view-dismiss"),
      "actionless sheet must not render dismiss button",
    );
    assert.ok(!html.includes("told"), "non-visual told row renders empty");
  });

  test("Module Explorer falls back on unknown kinds and reports empty container filter matches", async () => {
    const owner: ProjectNode = {
      id: "/demo",
      label: "demo",
      projectRoot: "/demo",
    };
    const rows = projectChildren(
      owner,
      {
        ok: {
          sources: ["/demo/a.osp"],
          declarations: [
            {
              kind: "namespace",
              name: "demo",
              source: "/demo/a.osp",
              line: 1,
              column: 0,
            },
            {
              kind: "macro",
              name: "demo::alpha",
              source: "/demo/a.osp",
              line: 2,
              column: 0,
            },
          ],
        },
      },
      { ok: { direct: [], packages: [], findings: [] } },
    );
    const ns = rows[1]!;
    assert.strictEqual(ns.children?.[0]?.icon, "symbol-misc");
    const tree = makeProvider("/demo", "/demo/a.osp");
    tree.filterBy("zz_no_match");
    const empty = await tree.getChildren(ns);
    assert.strictEqual(empty[0]?.label, "No matches");
  });

  test("Module Explorer resolves string hover text and falls back on missing hovers or stale locations", async () => {
    const dir = fs.realpathSync(
      fs.mkdtempSync(path.join(os.tmpdir(), "osprey-mod-hover-")),
    );
    const file = path.join(dir, "sample.osp");
    fs.writeFileSync(file, "fn alpha() = 1\n");
    const sandbox = sinon.createSandbox();
    try {
      const tree = makeProvider(dir, file);
      const hover = sandbox
        .stub(vscode.commands, "executeCommand")
        .callThrough()
        .withArgs(
          "vscode.executeHoverProvider",
          sinon.match.any,
          sinon.match.any,
        );
      hover
        .onFirstCall()
        .resolves([
          { contents: ["plain hover text"] } as unknown as vscode.Hover,
        ])
        .resolves([]);
      const node = {
        id: "s1",
        label: "alpha",
        icon: "symbol-function",
        tooltip: "fallback",
        location: { file, line: 1, column: 0 },
      };
      const shown = async (row: ModuleNode) =>
        (await tree.resolveTreeItem(tree.getTreeItem(row), row)).tooltip;
      assert.strictEqual(
        ((await shown(node)) as vscode.MarkdownString).value,
        "plain hover text",
      );
      assert.strictEqual(
        ((await shown(node)) as vscode.MarkdownString).value,
        "plain hover text",
        "an unchanged file reuses its answer (#600)",
      );
      assert.strictEqual(hover.callCount, 1, "and asks the server once");
      tree.refresh();
      assert.strictEqual(await shown(node), "fallback", "a refresh asks again");
      assert.strictEqual(hover.callCount, 2);

      // A server that never answers still leaves the row its kind and name, in time (#600).
      hover.resetBehavior();
      hover.returns(new Promise<never>(() => undefined));
      const slow = { ...node, id: "s0" };
      const started = Date.now();
      assert.strictEqual(await shown(slow), "fallback");
      assert.ok(
        Date.now() - started < 2000,
        `answered after ${Date.now() - started} ms`,
      );
      hover.resetBehavior();
      hover.resolves([]);
      const badLine = {
        ...node,
        id: "s2",
        location: { file, line: 99, column: 0 },
      };
      assert.strictEqual(await shown(badLine), "fallback");
      const badLabel = { ...node, id: "s3", label: "missingName" };
      assert.strictEqual(
        (await tree.resolveTreeItem(tree.getTreeItem(badLabel), badLabel))
          .tooltip,
        "fallback",
      );
      const plain = { id: "p1", label: "Dependencies", tooltip: "kept" };
      assert.strictEqual(
        (await tree.resolveTreeItem(tree.getTreeItem(plain), plain)).tooltip,
        "kept",
      );
    } finally {
      sandbox.restore();
      fs.rmSync(dir, { recursive: true, force: true });
    }
  });

  test("Module Explorer filter, clearFilter and sort commands execute against the active extension", async function () {
    this.timeout(30000);
    // extension.test.ts calls deactivate() right before this suite, stopping the
    // LSP client; these local commands only need extension activation.
    const ext = vscode.extensions.getExtension(EXTENSION_ID);
    assert.ok(ext, `${EXTENSION_ID} must be installed in the test host`);
    if (!ext.isActive) await ext.activate();
    const sandbox = sinon.createSandbox();
    try {
      const inputStub = sandbox.stub(vscode.window, "showInputBox");
      inputStub
        .onFirstCall()
        .resolves("alpha")
        .onSecondCall()
        .resolves(undefined);
      await vscode.commands.executeCommand("osprey.modules.filter");
      await vscode.commands.executeCommand("osprey.modules.filter");
      await vscode.commands.executeCommand("osprey.modules.clearFilter");
      await vscode.commands.executeCommand("osprey.modules.sortAlphabetical");
      assert.strictEqual(inputStub.callCount, 2);
    } finally {
      sandbox.restore();
    }
  });
});
