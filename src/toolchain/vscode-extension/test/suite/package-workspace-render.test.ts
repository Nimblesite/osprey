// [NATIVE-SHM-VIEW] [GPUI-HOST-RENDER] [UI-COMPONENTS]: the webview draws a checked frame as
// DOM - plain view rows through the row view, and the component tree the Node renderer told from
// told rows ([NATIVE-SHM-NODES]). Every kind the application can publish is drawn, every style
// value comes from the row or the component, and the document that loads the webview grants it
// only this extension's own script.
import * as assert from "assert";
import * as fs from "node:fs";
import * as path from "node:path";
import {
  RENDERERS,
  renderWorkspace,
  type RenderOptions,
} from "../../client/src/osprey-ui/render";
import { renderShown } from "../../client/src/osprey-ui/webview/render";
import { readFrame } from "../../client/src/osprey-ui/webview/rows";
import { workspaceHtml } from "../../client/src/osprey-ui/webview-html";
import { frame, unionKinds, type ControlSpec } from "./native-rows-kit";

// The compiled test lives at <ext>/out/test/suite, so the extension root is three levels up.
const extensionRoot = path.resolve(__dirname, "..", "..", "..");

function page(views: readonly ControlSpec[]): string {
  return renderShown(readFrame(frame({ views })));
}

function regions(root: unknown, packages?: unknown): RenderOptions["regions"] {
  const map = new Map<string, { revision: number; node: unknown }>();
  map.set("root", { revision: 3, node: root });
  if (packages !== undefined)
    map.set("packages", { revision: 1, node: packages });
  return map;
}

const screen = {
  kind: "screen",
  title: "Packages",
  subtitle: "Your project",
  toolbar: [],
  children: [{ kind: "slot", key: "packages" }],
};

const rows = {
  kind: "section",
  title: "Packages",
  footer: "",
  children: [
    {
      kind: "field",
      label: "Search",
      value: "",
      prompt: "<script>alert(1)</script>",
      secure: false,
      multiline: false,
      commit: "edit",
      event: 0,
    },
    {
      kind: "rows",
      selected: "a",
      rows: [
        {
          key: "a",
          symbol: "package",
          group: "Installed",
          child: {
            kind: "text",
            text: "<img src=x onerror=alert(1)>",
            role: "body",
            tone: "primary",
          },
        },
      ],
      event: 1,
    },
  ],
};

suite("native row rendering", () => {
  test("every published control kind is drawn, and a choice draws nothing", () => {
    const kinds = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16];
    for (const kind of kinds) {
      const drawn = page([
        {
          kind,
          action: 1,
          words: "words",
          hint: "search",
          width: 10,
          height: 10,
        },
      ]);
      if (kind === 5)
        assert.ok(
          drawn.includes("flex-grow:1"),
          "a gap draws its flexible space",
        );
      else if (kind === 10)
        assert.ok(
          !drawn.includes("hidden"),
          "a choice draws no element of its own",
        );
      else if (kind === 13)
        assert.ok(
          drawn.includes('<canvas class="osp-canvas"'),
          `a canvas is drawn: ${drawn}`,
        );
      else
        assert.ok(
          drawn.includes("osp-view-control"),
          `kind ${kind} is drawn: ${drawn}`,
        );
    }
    assert.ok(
      !page([{ kind: 10, words: "hidden" }]).includes("hidden"),
      "a choice never leaks its words",
    );
  });

  test("a nested page keeps drawing order, parents and fixed extents", () => {
    const drawn = page([
      { kind: 0, words: "Page", fill: 0x101010ff, padding: 20 },
      { kind: 2, parent: 0, words: "Title", size: 32, weight: 800 },
      { kind: 1, parent: 0, spacing: 10, grow: 1 },
      { kind: 3, parent: 2, action: 0, words: "One", width: 100, height: 40 },
      { kind: 3, parent: 2, action: 1, words: "Two" },
    ]);
    assert.ok(drawn.indexOf("Title") < drawn.indexOf("One"), drawn);
    assert.ok(drawn.indexOf("One") < drawn.indexOf("Two"), drawn);
    assert.strictEqual(
      (drawn.match(/data-ordinal="[01]" data-words=""/g) ?? []).length,
      2,
    );
    assert.ok(drawn.includes("width:100px"), drawn);
    assert.ok(drawn.includes("height:40px"), drawn);
    assert.ok(drawn.includes("flex-grow:1"), drawn);
    assert.ok(drawn.includes("background:#101010ff"), drawn);
  });

  test("image rows use only host-approved asset URIs", () => {
    const controls: readonly ControlSpec[] = [
      { kind: 12, words: "media/logo.png", width: 40 },
    ];
    const missing = renderShown(readFrame(frame({ views: controls })));
    assert.ok(missing.includes("osp-view-image-missing"), missing);
    assert.ok(
      !missing.includes('src="media/logo.png"'),
      "an unresolved path is never a src",
    );
    const approved = renderShown(readFrame(frame({ views: controls })), {
      assets: new Map([
        ["media/logo.png", "vscode-resource://approved/logo.png"],
      ]),
    });
    assert.ok(
      approved.includes('src="vscode-resource://approved/logo.png"'),
      approved,
    );
    assert.ok(!approved.includes("osp-view-image-missing"), approved);
  });

  test("a canvas draws a scene surface with its control number and focus identity", () => {
    const drawn = renderShown(
      readFrame(
        frame({
          views: [{ kind: 13, action: 3 }],
          scenes: [
            { code: 20, index: 0, x: 400, y: 300, width: 1 },
            {
              code: 0,
              x: 100,
              y: 100,
              width: 200,
              height: 100,
              colour: 0x336699ff,
            },
          ],
        }),
      ),
    );
    assert.ok(drawn.includes('<canvas class="osp-canvas"'), drawn);
    assert.ok(drawn.includes('data-scene="0"'), drawn);
    assert.ok(drawn.includes('data-ordinal="3"'), drawn);
    assert.ok(drawn.includes("min-height:320px"), drawn);
    assert.ok(drawn.includes('role="img"'), drawn);
  });

  test("a sheet leads with a dismissal that delivers its control number", () => {
    const drawn = page([
      { kind: 16, action: 8, words: "Details" },
      { kind: 2, parent: 0, words: "Body" },
    ]);
    assert.ok(drawn.includes('data-ordinal="8" data-words=""'), drawn);
    assert.ok(drawn.includes('aria-label="Dismiss"'), drawn);
    assert.ok(drawn.indexOf("Dismiss") < drawn.indexOf("Body"), drawn);
  });

  test("the webview document loads only this extension's script and escapes its values", () => {
    const html = workspaceHtml({
      nonce: "n0nce",
      assetUri: "vscode-resource://icon.png",
      scriptUri: "vscode-resource://out/webview/webview/main.js?x=<script>",
      cspSource: "vscode-resource:",
      loadingText: "<script>alert(1)</script>",
    });
    assert.ok(html.includes("script-src vscode-resource: 'nonce-n0nce'"), html);
    assert.ok(html.includes('<script type="module" nonce="n0nce"'), html);
    assert.ok(
      html.includes("out/webview/webview/main.js?x=&lt;script&gt;"),
      html,
    );
    assert.ok(!html.includes("<script>alert(1)</script>"), html);
    assert.ok(html.includes("&lt;script&gt;alert(1)&lt;/script&gt;"), html);
    assert.ok(html.includes("connect-src 'none'"), html);
    assert.ok(html.includes("default-src 'none'"), html);
    assert.ok(
      html.includes("font-src vscode-resource: data:"),
      "only approved local resources and embedded fonts are allowed",
    );
    assert.ok(
      html.includes(".codicon-add:before"),
      "the document carries the official Codicon font this renderer draws",
    );
  });

  test("a refused frame leaves the last good drawing untouched", () => {
    const good = readFrame(
      frame({ views: [{ kind: 0 }, { kind: 2, parent: 0, words: "Kept" }] }),
    );
    const refused = (): string =>
      renderShown(
        readFrame({
          shapes: new ArrayBuffer(0),
          views: new ArrayBuffer(7),
          text: new ArrayBuffer(0),
        }),
      );
    assert.ok(renderShown(good).includes("Kept"));
    assert.throws(refused, /whole number of rows/);
  });
});

suite("package workspace component renderer", () => {
  test("native split children display both keyed package panes", () => {
    const map = new Map(
      regions(
        {
          kind: "split",
          children: [
            { kind: "slot", key: "packages" },
            { kind: "slot", key: "details" },
          ],
        },
        rows,
      ),
    );
    map.set("details", {
      revision: 1,
      node: {
        kind: "text",
        text: "Package details",
        role: "body",
        tone: "primary",
      },
    });
    const html = renderWorkspace({ regions: map });
    assert.ok(html.includes("Search"), html);
    assert.ok(html.includes("Package details"), html);
    assert.strictEqual((html.match(/class="osp-pane"/g) ?? []).length, 2);
  });

  test("a secret field hides its words, a long field wraps, and each field commits as told", () => {
    const fieldOf = (shape: Record<string, unknown>) => ({
      kind: "section",
      title: "Keys",
      footer: "",
      children: [
        {
          kind: "field",
          label: "API key",
          value: "sk-<1>",
          prompt: "Paste a key",
          secure: false,
          multiline: false,
          commit: "edit",
          event: 0,
          ...shape,
        },
      ],
    });
    const drawn = (shape: Record<string, unknown>) =>
      renderWorkspace({ regions: regions(screen, fieldOf(shape)) });
    const secret = drawn({ secure: true, commit: "submit" });
    assert.ok(
      secret.includes('type="password"'),
      `a secure field never shows its key: ${secret}`,
    );
    assert.ok(secret.includes('data-commit="submit"'), secret);
    assert.ok(
      secret.includes('value="sk-&lt;1&gt;"') && !secret.includes("sk-<1>"),
      secret,
    );
    const plain = drawn({});
    assert.ok(
      plain.includes('type="text"') && plain.includes('data-commit="edit"'),
      plain,
    );
    const long = drawn({ multiline: true, value: "line one\n<b>two</b>" });
    assert.ok(
      long.includes(
        '<textarea aria-label="API key" rows="4" placeholder="Paste a key"',
      ),
      long,
    );
    assert.ok(
      long.includes("&lt;b&gt;two&lt;/b&gt;</textarea>") &&
        !long.includes("<b>two"),
      long,
    );
    assert.ok(
      !long.includes("<input"),
      "a multiline field is a text area, not an input",
    );
  });

  test("untrusted text and placeholders are escaped while slots render their region", () => {
    const html = renderWorkspace({
      regions: regions(screen, rows),
      assetUri: "vscode-resource://icon.png",
    });
    assert.ok(!html.includes("<img src=x"), html);
    assert.ok(!html.includes("<script>alert"), html);
    assert.ok(html.includes("&lt;img src=x onerror=alert(1)&gt;"), html);
    assert.ok(html.includes("&lt;script&gt;alert(1)&lt;/script&gt;"), html);
    assert.ok(html.includes('data-region-key="packages"'), html);
    assert.ok(html.includes('data-region-revision="1"'), html);
  });

  test("control provenance names the region, revision and ordinal the framework issued", () => {
    const html = renderWorkspace({ regions: regions(screen, rows) });
    const packages = html.slice(html.indexOf('data-region-key="packages"'));
    assert.ok(
      packages.startsWith(
        'data-region-key="packages" data-region-revision="1"',
      ),
      html,
    );
    assert.ok(
      packages.includes('data-event-ordinal="0"') &&
        packages.includes('data-event-ordinal="1"'),
      html,
    );
    assert.ok(html.includes('data-focus="packages:0"'), html);
    assert.ok(html.includes('data-focus="packages:1"'), html);
    assert.ok(
      html.includes('data-region-key="root" data-region-revision="3"'),
      html,
    );
  });

  test("control provenance names the region, revision and ordinal the framework issued (extra: a later revision is named and focus stays per region)", () => {
    const map = regions(screen, rows) as Map<
      string,
      { revision: number; node: unknown }
    >;
    map.set("packages", { revision: 9, node: rows });
    const html = renderWorkspace({ regions: map });
    assert.ok(
      html.includes('data-region-key="packages" data-region-revision="9"'),
      html,
    );
    assert.ok(!html.includes('data-region-revision="1"'), html);
    assert.strictEqual(
      html.match(/data-focus="packages:\d+"/g)?.length,
      2,
      html,
    );
    assert.ok(
      !html.includes('data-focus="root:'),
      "the slot's controls belong to the region that told them",
    );
  });

  test("the framework brand renders the approved local logo", () => {
    // The brand is the screen header's lockup now that it is no longer a node of its own.
    const html = renderWorkspace({
      regions: regions(screen, rows),
      assetUri: "vscode-resource://approved-logo.png",
    });
    assert.ok(
      html.includes(
        '<div class="osp-brand-lockup"><img class="osp-brand" src="vscode-resource://approved-logo.png" alt="Osprey" />',
      ),
      html,
    );
    assert.ok(
      renderWorkspace({ regions: regions(screen, rows) }).includes(
        '<span class="osp-brand osp-brand-word">Osprey</span>',
      ),
    );
    const unbranded = renderWorkspace({
      regions: regions(screen, rows),
      brand: false,
    });
    assert.ok(
      !unbranded.includes("osp-brand"),
      "a host drawing another application leaves the lockup off",
    );
    assert.ok(
      unbranded.includes(
        '<header class="osp-screen-header"><div class="osp-screen-titles">',
      ),
      unbranded,
    );
    assert.throws(
      () => renderWorkspace({ regions: regions({ kind: "brand" }) }),
      /Unknown native component: brand/,
    );
  });

  test("the framework brand renders the approved local logo (extra: a hostile logo URI is escaped)", () => {
    const html = renderWorkspace({
      regions: regions(screen, rows),
      assetUri: 'x" onerror="alert(1)',
    });
    assert.ok(html.includes('src="x&quot; onerror=&quot;alert(1)"'), html);
    assert.ok(!html.includes('onerror="alert(1)"'), html);
    assert.strictEqual(
      html.match(/class="osp-brand"/g)?.length,
      1,
      "one lockup per screen",
    );
  });

  test("the document keeps a nonce CSP with no remote connection and a local Codicon font", () => {
    const html = workspaceHtml({
      nonce: "abc123",
      assetUri: "",
      scriptUri: "vscode-resource://main.js",
      cspSource: "vscode-resource:",
    });
    assert.ok(
      html.includes("script-src vscode-resource: 'nonce-abc123'"),
      html,
    );
    assert.ok(html.includes("connect-src 'none'"), html);
    assert.ok(
      html.includes("font-src vscode-resource: data:"),
      "only approved local resources and embedded fonts are allowed",
    );
    assert.ok(
      !html.includes("font-src *") && !html.includes("font-src https:"),
    );
    assert.ok(html.includes('nonce="abc123"'), html);
    assert.ok(
      !html.includes("default-src *") && html.includes("default-src 'none'"),
      html,
    );
    assert.ok(
      html.includes(".codicon-add:before"),
      "the Codicon font is embedded, never fetched",
    );
  });

  test("the document keeps a nonce CSP with no remote connection and a local Codicon font (extra: every source list names only local resources)", () => {
    const html = workspaceHtml({
      nonce: "n",
      assetUri: "",
      scriptUri: "vscode-resource://main.js",
      cspSource: "vscode-resource:",
    });
    const policy =
      html.match(/Content-Security-Policy" content="([^"]*)"/)?.[1] ?? "";
    for (const directive of policy
      .split(";")
      .map((item) => item.trim())
      .filter(Boolean)) {
      const sources = directive.split(/\s+/).slice(1);
      for (const source of sources)
        assert.ok(
          [
            "'none'",
            "vscode-resource:",
            "data:",
            "blob:",
            "'unsafe-inline'",
            "'nonce-n'",
          ].includes(source),
          `${directive}: ${source}`,
        );
    }
    assert.ok(!/https?:/.test(policy), policy);
  });

  test("the application palette becomes sanitized light-dark custom properties", () => {
    const html = renderWorkspace({
      regions: regions({
        kind: "text",
        text: "x",
        role: "body",
        tone: "primary",
      }),
      theme: {
        tokens: [
          { name: "accent", light: "#006B86", dark: "#77D7F4" },
          { name: "bad;}", light: "red", dark: "#fff" },
        ],
      },
    });
    assert.ok(
      html.includes("--osp-brand-accent: light-dark(#006B86, #77D7F4);"),
      html,
    );
    assert.ok(!html.includes("bad;}"), html);
  });

  test("an unknown native component is a protocol defect, not a silent blank", () => {
    assert.throws(
      () => renderWorkspace({ regions: regions({ kind: "mystery" }) }),
      /Unknown native component/,
    );
  });

  test("every framework node kind is drawn here, scenes as the canvas the frame's scene rows name", () => {
    // Every `Node` constructor in src/osprey/packages/native/src/node.ospml, as the walk names it
    // ([NATIVE-HOSTS-COVERAGE]), so a component added to the framework fails here until the
    // webview draws it or refuses it by name.
    const kinds = unionKinds("node.ospml", "type Node A =", {
      Typeset: "math",
    });
    assert.ok(
      kinds.includes("meter") &&
        kinds.includes("context-menu") &&
        kinds.includes("scene"),
      kinds.join(","),
    );
    assert.deepStrictEqual(Object.keys(RENDERERS).sort(), [...kinds].sort());
    const scene = renderWorkspace({
      regions: regions({
        kind: "scene",
        width: 400,
        height: 300,
        zoom: 0,
        event: 7,
      }),
    });
    assert.ok(scene.includes('<canvas class="osp-canvas"'), scene);
    assert.ok(scene.includes('data-ordinal="7"'), scene);
  });

  // Drawn here without Osprey Native's source (#561): the scene canvas and every leaf component,
  // with hostile text escaped, unknown tones and colours refused, and both states of each control.
  test("the scene canvas and leaf components draw their state and escape their text", () => {
    const draw = (node: Record<string, unknown>): string =>
      renderWorkspace({ regions: regions(node) });
    const scene = draw({ kind: "scene", sceneRow: 2, event: 7 });
    assert.ok(
      scene.includes(
        '<canvas class="osp-canvas" tabindex="0" role="img" aria-label="Scene" data-scene="2" data-ordinal="7"',
      ),
      scene,
    );
    const label = draw({
      kind: "label",
      symbol: "star",
      label: "<b>Saved</b>",
    });
    assert.ok(
      label.includes('class="osp-label"') &&
        label.includes("<span>&lt;b&gt;Saved&lt;/b&gt;</span>"),
      label,
    );
    assert.ok(
      draw({ kind: "spacer" }).includes(
        '<span class="osp-spacer" aria-hidden="true"></span>',
      ),
    );
    assert.ok(draw({ kind: "divider" }).includes('<hr class="osp-divider" />'));
    const bars = draw({
      kind: "segments",
      label: "3 & 1",
      tones: ["caution", "nonsense", "danger"],
    });
    assert.ok(bars.includes('role="img" aria-label="3 &amp; 1"'), bars);
    assert.deepStrictEqual(
      [...bars.matchAll(/osp-segment osp-tone-(\w+)/g)].map((m) => m[1]),
      ["caution", "primary", "danger"],
    );
    const nothing = draw({
      kind: "empty",
      symbol: "tray",
      title: "No <packages>",
      detail: "Add one",
    });
    assert.ok(
      nothing.includes("<h2>No &lt;packages&gt;</h2><p>Add one</p>"),
      nothing,
    );
    const loading = draw({
      kind: "progress",
      label: "Fetching",
      detail: '2 of "5"',
    });
    assert.ok(
      loading.includes('role="progressbar" aria-label="Fetching"'),
      loading,
    );
    assert.ok(
      loading.includes(
        '<span class="osp-progress-detail">2 of &quot;5&quot;</span>',
      ),
      loading,
    );
    const swatch = draw({
      kind: "swatch",
      name: "Ink",
      light: "#112233",
      dark: "red;x:y",
    });
    assert.ok(
      swatch.includes(
        "--osp-swatch-light:#112233;--osp-swatch-dark:transparent",
      ),
      swatch,
    );
    assert.ok(swatch.includes("<span>Ink</span>"), swatch);
    const off = draw({ kind: "toggle", label: "Wrap", on: false, event: 3 });
    const on = draw({ kind: "toggle", label: "Wrap", on: true, event: 3 });
    assert.ok(
      off.includes('class="osp-toggle" role="switch" aria-checked="false"'),
      off,
    );
    assert.ok(
      on.includes(
        'class="osp-toggle osp-on" role="switch" aria-checked="true"',
      ),
      on,
    );
    assert.ok(
      off.includes("data-event-ordinal=") && on.includes("data-event-ordinal="),
      off + on,
    );
    const child = { kind: "text", text: "inside" };
    const shut = draw({
      kind: "disclosure",
      title: "More",
      expanded: false,
      event: 4,
      children: [child],
    });
    const open = draw({
      kind: "disclosure",
      title: "More",
      expanded: true,
      event: 4,
      children: [child],
    });
    assert.ok(
      shut.includes('aria-expanded="false"') &&
        shut.includes('<div class="osp-disclosure-body" hidden>'),
      shut,
    );
    assert.ok(
      open.includes('aria-expanded="true"') &&
        open.includes("osp-disclosure-arrow osp-open"),
      open,
    );
    assert.ok(
      open.includes('<div class="osp-disclosure-body">') &&
        open.includes("inside"),
      open,
    );
  });

  test("each layout and control draws both sides of its state", () => {
    const draw = (node: unknown, packages?: unknown): string =>
      renderWorkspace({ regions: regions(node, packages) });
    const rich = draw({
      kind: "rich-text",
      runs: [
        { text: "bold", italic: false, ink: "", emphasis: "strong" },
        { text: "mono", italic: true, ink: "accent", emphasis: "code" },
        { text: "<plain>", italic: false, ink: "", emphasis: "none" },
      ],
    });
    assert.ok(
      rich.includes(
        '<span style="font-weight:600;font-style:normal">bold</span>',
      ),
      rich,
    );
    assert.ok(
      rich.includes(
        '<span style="color:var(--osp-brand-accent);font-family:var(--osp-font-mono);font-style:italic">mono</span>',
      ),
      rich,
    );
    assert.ok(
      rich.includes('<span style="font-style:normal">&lt;plain&gt;</span>'),
      rich,
    );
    for (const runs of [
      undefined,
      "runs",
      new Array(100001).fill({ text: "", italic: false, ink: "" }),
    ]) {
      assert.throws(
        () => draw({ kind: "rich-text", runs }),
        /bounded run list/,
      );
    }
    const swatch = draw({
      kind: "swatch",
      name: "Ink",
      light: "blue",
      dark: "#AbCdEf",
    });
    assert.ok(
      swatch.includes(
        "--osp-swatch-light:transparent;--osp-swatch-dark:#AbCdEf",
      ),
      swatch,
    );
    const slotted = draw(
      {
        kind: "stack",
        axis: "horizontal",
        children: [
          { kind: "slot", key: "packages" },
          { kind: "slot", key: "absent" },
        ],
      },
      { kind: "slot", key: "packages" },
    );
    assert.ok(
      slotted.includes('<div class="osp-stack osp-axis-horizontal">'),
      slotted,
    );
    assert.ok(
      slotted.includes('data-region-key="packages" data-region-revision="1"'),
      slotted,
    );
    assert.ok(
      slotted.includes(
        '<div class="osp-slot" data-region-slot="packages"></div>',
      ),
      "a region that slots itself stops",
    );
    assert.ok(
      slotted.includes(
        '<div class="osp-slot" data-region-slot="absent"></div>',
      ),
      slotted,
    );
    assert.ok(
      draw({ kind: "stack", axis: "diagonal", children: [] }).includes(
        "osp-axis-vertical",
      ),
    );
    const titled = draw({
      kind: "section",
      title: "Deps",
      footer: "2 <items>",
      children: [],
    });
    assert.ok(
      titled.includes('<header class="osp-section-title">Deps</header>') &&
        titled.includes("2 &lt;items&gt;</footer>"),
      titled,
    );
    const bare = draw({ kind: "section", children: [] });
    assert.ok(!bare.includes("<header") && !bare.includes("<footer"), bare);
    const frame = (grow: boolean) => ({
      kind: "framed",
      style: {
        name: "column",
        width: 430,
        height: 0,
        top: 0,
        right: 0,
        bottom: 0,
        left: 0,
        radius: 0,
        gap: 0,
        fill: "canvas",
        ink: "chalk",
        line: "divider",
        grow: grow,
      },
      body: { kind: "spacer" },
    });
    const grow = frame(true);
    assert.ok(
      draw({
        kind: "layer",
        children: [{ kind: "themed", body: grow }],
      }).includes("osp-layer osp-layer-fill"),
    );
    assert.ok(
      draw({
        kind: "layer",
        children: [
          {
            kind: "aside",
            pane: { kind: "spacer" },
            aside: { kind: "spacer" },
          },
        ],
      }).includes("osp-layer-fill"),
    );
    for (const children of [[frame(false)], []]) {
      assert.ok(
        !draw({ kind: "layer", children }).includes("osp-layer-fill"),
        JSON.stringify(children),
      );
    }
    let themed: unknown = grow;
    for (let depth = 0; depth < 66; depth++)
      themed = { kind: "themed", body: themed };
    assert.throws(
      () => draw({ kind: "layer", children: [themed] }),
      /depth limit/,
    );
    const leading = draw({
      kind: "aside",
      side: "leading",
      width: 300,
      pane: { kind: "text", text: "P" },
      aside: { kind: "text", text: "A" },
    });
    assert.ok(
      leading.includes("osp-aside osp-side-leading") &&
        leading.indexOf("osp-aside-column") < leading.indexOf("osp-aside-pane"),
      leading,
    );
    const tabs = draw({
      kind: "tabs",
      selected: "b",
      event: 5,
      tabs: [
        { key: "a", label: "First", child: { kind: "text", text: "one" } },
        { key: "b", label: "Second", child: { kind: "text", text: "two" } },
      ],
    });
    assert.ok(
      tabs.includes('class="osp-tab" aria-selected="false"') &&
        tabs.includes('class="osp-tab osp-selected" aria-selected="true"'),
      tabs,
    );
    assert.ok(tabs.includes("two") && !tabs.includes(">one<"), tabs);
    const list = draw({
      kind: "rows",
      selected: "y",
      event: 6,
      rows: [
        {
          key: "x",
          group: "Mine",
          symbol: "star",
          child: { kind: "text", text: "x" },
        },
        { key: "y", group: "Mine", child: { kind: "text", text: "y" } },
        { key: "z", group: "Theirs", child: { kind: "text", text: "z" } },
      ],
    });
    assert.deepStrictEqual(
      [...list.matchAll(/osp-row-group" role="presentation">(\w+)/g)].map(
        (m) => m[1],
      ),
      ["Mine", "Theirs"],
    );
    assert.ok(
      list.includes(
        'aria-selected="true" class="osp-row osp-selected" data-row-key="y"',
      ),
      list,
    );
    assert.ok(
      list.includes('aria-selected="false" class="osp-row" data-row-key="x"') &&
        list.includes('aria-label="Items"'),
      list,
    );
    const enabled = draw({
      kind: "button",
      label: "Add",
      role: "destructive",
      enabled: true,
      event: 8,
    });
    const disabled = draw({
      kind: "button",
      label: "Add",
      role: "nonsense",
      enabled: false,
      event: 8,
    });
    assert.ok(
      enabled.includes("osp-button osp-button-destructive") &&
        !enabled.includes(" disabled"),
      enabled,
    );
    assert.ok(
      disabled.includes("osp-button osp-button-plain") &&
        disabled.includes(" disabled"),
      disabled,
    );
    const picked = draw({
      kind: "picker",
      label: "Org",
      selected: "b",
      event: 9,
      choices: [
        { key: "a", label: "A" },
        { key: "b", label: "B" },
      ],
    });
    assert.ok(
      picked.includes(
        '<option value="a">A</option><option value="b" selected>B</option>',
      ),
      picked,
    );
    const alert = draw({
      kind: "alert",
      visible: true,
      title: "Careful",
      message: "<now>",
      event: 10,
    });
    assert.ok(
      alert.includes('role="alert"') &&
        alert.includes("<strong>Careful</strong><p>&lt;now&gt;</p>"),
      alert,
    );
    assert.ok(
      /<button type="button" class="osp-alert-dismiss" aria-label="Dismiss" data-event-ordinal="10"/.test(
        alert,
      ),
      `the keyboard can dismiss a notice: ${alert}`,
    );
    assert.ok(
      alert.includes("codicon-close"),
      `with the real close icon: ${alert}`,
    );
    assert.ok(
      !alert.replace(/<button[^>]*>/, "").includes("data-event-ordinal"),
      `one control sends the event, once: ${alert}`,
    );
    const fixed = draw({
      kind: "alert",
      visible: true,
      title: "Careful",
      message: "stay",
    });
    assert.ok(
      fixed.includes('role="alert"') && !fixed.includes("<button"),
      `a notice nobody can dismiss offers no button: ${fixed}`,
    );
    const waiting = renderWorkspace({ regions: new Map() });
    assert.ok(
      waiting.includes(
        '<div class="osp-loading"><span class="osp-spinner" aria-hidden="true"></span><p>Loading your packages…</p></div>',
      ),
      waiting,
    );
    assert.ok(!waiting.includes("osp-root"), waiting);
  });

  test("a meter fills its share of the total, clamped, in its tone", () => {
    const html = renderWorkspace({
      regions: regions({
        kind: "stack",
        axis: "vertical",
        children: [
          {
            kind: "meter",
            label: "30 of 120 used",
            value: 30,
            total: 120,
            tone: "caution",
          },
          {
            kind: "meter",
            label: "<over>",
            value: 500,
            total: 120,
            tone: "nonsense",
          },
        ],
      }),
    });
    assert.ok(
      html.includes(
        'class="osp-meter osp-tone-caution" role="meter" aria-valuemin="0" aria-valuemax="120" aria-valuenow="30" aria-label="30 of 120 used"',
      ),
      html,
    );
    assert.ok(html.includes('style="width:25.0%"'), html);
    assert.ok(
      html.includes(
        'class="osp-meter osp-tone-accent" role="meter" aria-valuemin="0" aria-valuemax="120" aria-valuenow="120" aria-label="&lt;over&gt;"',
      ),
      html,
    );
    assert.ok(html.includes('style="width:100.0%"'), html);
  });

  test("malformed or excessive trees fail explicitly instead of rendering a partial screen", () => {
    for (const node of [null, [], {}, { kind: 1 }]) {
      assert.throws(
        () => renderWorkspace({ regions: regions(node) }),
        /not an object with a kind/,
      );
    }
    let deep: unknown = { kind: "text", text: "leaf" };
    for (let depth = 0; depth < 66; depth++)
      deep = { kind: "stack", children: [deep] };
    assert.throws(
      () => renderWorkspace({ regions: regions(deep) }),
      /too deep/,
    );
    assert.throws(
      () => renderWorkspace({ regions: regions(screen, rows), maxNodes: 2 }),
      /too large/,
    );
  });

  test("invalid control addresses stay inert and malformed list entries cannot create actions", () => {
    for (const event of [
      undefined,
      "1",
      -1,
      0.5,
      Number.MAX_SAFE_INTEGER + 1,
    ]) {
      const html = renderWorkspace({
        regions: regions({ kind: "field", event }),
      });
      assert.ok(!html.includes("data-event-ordinal="), html);
    }
    const html = renderWorkspace({
      regions: regions({
        kind: "stack",
        children: [
          { kind: "rows", rows: [null] },
          { kind: "picker", choices: [null] },
          { kind: "tabs", tabs: [null] },
          { kind: "stack", children: "invalid" },
          { kind: "alert", visible: false },
          { kind: "text", role: "invalid", tone: "invalid" },
        ],
      }),
    });
    assert.ok(
      !html.includes("<option") && !html.includes("osp-row-button"),
      html,
    );
  });

  test("a context menu keeps its secondary actions out of the body until opened", () => {
    const menu = {
      kind: "context-menu",
      body: { kind: "text", text: "Package", role: "body", tone: "primary" },
      items: [
        {
          kind: "button",
          label: "Add",
          symbol: "add",
          role: "plain",
          enabled: true,
          event: 2,
        },
      ],
    };
    const html = renderWorkspace({ regions: regions(menu) });
    assert.ok(html.includes("data-context-host"), html);
    assert.ok(html.includes('role="menu" hidden'), html);
    assert.ok(html.includes('data-event-ordinal="2"'), html);
  });

  test("symbols name official Codicons and never emit hand-drawn artwork", () => {
    const html = renderWorkspace({
      regions: regions({
        kind: "stack",
        axis: "vertical",
        children: [
          {
            kind: "badge",
            label: "Installed",
            symbol: "package",
            tone: "good",
          },
          { kind: "icon", symbol: "not-a-symbol" },
        ],
      }),
    });
    assert.ok(html.includes("codicon codicon-package"), html);
    assert.ok(!html.includes("not-a-symbol"), html);
  });

  test("an unknown symbol draws a visible placeholder an application's tests can find, never a decoy icon (#477)", () => {
    // The package editor once named SF-style symbols the map lacks; each drew as the info mark.
    const unknown = [
      "shippingbox",
      "checkmark.circle",
      "questionmark.folder",
      "xmark",
      "trash",
      "<img src=x>",
      "info ",
    ];
    for (const name of unknown) {
      const html = renderWorkspace({
        regions: regions({
          kind: "stack",
          axis: "vertical",
          children: [
            { kind: "icon", symbol: name },
            { kind: "badge", label: "Installed", symbol: name, tone: "good" },
            {
              kind: "button",
              label: "Remove",
              symbol: name,
              role: "plain",
              enabled: true,
              event: 1,
            },
          ],
        }),
      });
      assert.strictEqual(
        html.split('class="codicon codicon-error osp-symbol-unknown"').length -
          1,
        3,
        `${name}: ${html}`,
      );
      assert.ok(html.includes('title="Unknown symbol"'), html);
      assert.ok(
        !html.includes("codicon-info"),
        `${name} drew the info decoy: ${html}`,
      );
      assert.ok(!html.includes(name), `${name} reached the markup: ${html}`);
    }
    const known = renderWorkspace({
      regions: regions({ kind: "icon", symbol: "info" }),
    });
    assert.ok(
      known.includes("codicon codicon-info") &&
        !known.includes("osp-symbol-unknown"),
      known,
    );
    assert.strictEqual(
      renderWorkspace({
        regions: regions({ kind: "icon", symbol: "" }),
      }).includes("osp-symbol-unknown"),
      false,
    );
  });

  test("every framework symbol draws its own Codicon and a pair shows its label and value", () => {
    // Every `Symbols::name` in src/osprey/packages/native/src/symbol.ospml ([UI-COMPONENTS-SYMBOLS]).
    const names = [
      "add",
      "delete",
      "dismiss",
      "check",
      "warning",
      "info",
      "question",
      "search",
      "settings",
      "star",
      "play",
      "pause",
      "stop",
      "refresh",
      "folder",
      "document",
      "package",
      "inbox",
      "globe",
      "external",
      "lock",
      "shield",
      "branch",
      "tag",
      "clock",
      "person",
      "cursor",
      "chevron",
      "send",
      "terminal",
      "edit",
      "panel",
      "sparkle",
    ];
    for (const name of names) {
      const html = renderWorkspace({
        regions: regions({ kind: "icon", symbol: name }),
      });
      assert.ok(
        name === "info" || !html.includes('codicon-info"'),
        `${name} fell back to the info mark`,
      );
    }
    const html = renderWorkspace({
      regions: regions({ kind: "pair", label: "Digest", value: "<sha>" }),
    });
    assert.ok(
      html.includes(
        '<span class="osp-pair-label">Digest</span><span class="osp-pair-value">&lt;sha&gt;</span>',
      ),
      html,
    );
  });

  test("only HTTPS links are active and the rows label is application text", () => {
    const html = renderWorkspace({
      regions: regions({
        kind: "stack",
        axis: "vertical",
        children: [
          { kind: "link", label: "Guide", url: "https://example.test/guide" },
          { kind: "link", label: "Local", url: "http://127.0.0.1/" },
          { kind: "rows", label: "Findings", selected: "", rows: [] },
        ],
      }),
    });
    assert.ok(html.includes('href="https://example.test/guide"'), html);
    assert.ok(html.includes("osp-link-disabled"), html);
    assert.ok(html.includes('aria-label="Findings"'), html);
    assert.ok(!html.includes("Package rows"), html);
  });

  test("an aside width is clamped to its protocol limits before it reaches the layout", () => {
    const html = renderWorkspace({
      regions: regions({
        kind: "aside",
        side: 'trailing"><img src=x>',
        width: 99999,
        least: 280,
        most: 640,
        event: 3,
        pane: { kind: "text", text: "Pane", role: "body", tone: "primary" },
        aside: { kind: "text", text: "Aside", role: "body", tone: "primary" },
      }),
    });
    assert.ok(html.includes("--osp-aside-width:640px"), html);
    assert.ok(!html.includes("99999"), html);
    assert.ok(!html.includes("<img src=x>"), html);
    assert.ok(
      html.includes('data-side="trailing&quot;&gt;&lt;img src=x&gt;"'),
      html,
    );
    for (const width of [undefined, "bad", 0.5]) {
      const fallback = renderWorkspace({
        regions: regions({
          kind: "aside",
          width,
          pane: { kind: "text" },
          aside: { kind: "text" },
          least: 0,
          most: 0,
        }),
      });
      assert.ok(fallback.includes('data-min="240" data-max="720"'), fallback);
      assert.ok(fallback.includes("--osp-aside-width:240px"), fallback);
    }
  });

  test("the webview delegates real controls, flushes pending edits and restores scroll", () => {
    const source = fs.readFileSync(
      path.join(extensionRoot, "out", "webview", "webview", "client.js"),
      "utf8",
    );
    assert.ok(
      source.includes(
        'closest(event.target, "[data-event-ordinal], [data-ordinal]")',
      ),
      source.slice(0, 400),
    );
    assert.ok(source.includes("flushFields"), source);
    assert.ok(
      source.includes("captureScroll") && source.includes("restoreScroll"),
      source,
    );
    assert.ok(source.includes("restoreScroll(scroll)"), source);
  });

  test("the webview delegates real controls, flushes pending edits and restores scroll (extra: the bundled client parses and names no remote origin)", () => {
    const source = fs.readFileSync(
      path.join(extensionRoot, "out", "webview", "webview", "client.js"),
      "utf8",
    );
    assert.ok(
      !/fetch\(|XMLHttpRequest|WebSocket|https?:\/\//.test(source),
      "the webview client never reaches the network",
    );
    assert.ok(
      source.includes("export"),
      "the client is a module the document's nonce script imports",
    );
  });
});
