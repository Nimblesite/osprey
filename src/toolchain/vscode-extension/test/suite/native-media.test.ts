import * as assert from "node:assert/strict";
import { renderWorkspace } from "../../client/src/osprey-ui/render";
import { workspaceHtml } from "../../client/src/osprey-ui/webview-html";
import { symbolIcon, codiconStyle } from "../../client/src/osprey-ui/icons";

const image = {
  kind: "image",
  source: "media/claim.jpg",
  alt: "A claim and its assumptions",
  width: 1200,
  height: 800,
};
const video = {
  kind: "video",
  source: "media/proof.mp4",
  poster: "media/poster.jpg",
  captions: "media/proof.vtt",
  alt: "A proof develops one justified step at a time",
  seconds: 40,
};
const regions = (node: unknown) => new Map([["root", { revision: 1, node }]]);
const resolveAsset = (source: string) =>
  `https://assets.example.test/${source}`;

suite("native semantic symbols", () => {
  test("workbench symbols map to bundled official glyphs and absent symbols draw nothing", () => {
    const expected = {
      "play.fill": "play",
      "circle.lefthalf.filled": "color-mode",
      "square.and.arrow.down": "save",
      "rectangle.and.pencil.and.ellipsis": "preview",
      book: "book",
      textformat: "symbol-text",
      magnifyingglass: "search",
      "chevron.left.forwardslash.chevron.right": "code",
      pencil: "pencil",
      "hand.draw": "move",
      "arrow.uturn.backward": "discard",
      "square.and.pencil": "edit",
      "arrow.up.left.and.arrow.down.right": "screen-full",
      "square.and.arrow.up": "export",
      "arrow.left": "arrow-left",
      "arrow.right": "arrow-right",
      minus: "remove",
      "chevron.left": "chevron-left",
    };
    for (const [semantic, glyph] of Object.entries(expected)) {
      assert.ok(symbolIcon(semantic).includes(`codicon-${glyph}\"`), semantic);
      assert.ok(codiconStyle().includes(`.codicon-${glyph}:before`), glyph);
    }
    assert.strictEqual(symbolIcon(""), "");
    assert.ok(
      symbolIcon("untrusted-unknown-symbol").includes(
        'class="codicon codicon-error osp-symbol-unknown"',
      ),
    );
    assert.ok(!symbolIcon("untrusted-unknown-symbol").includes("codicon-info"));
  });
});

suite("native lesson media", () => {
  test("images retain alternative text and intrinsic proportions without creating an action", () => {
    const html = renderWorkspace({ regions: regions(image), resolveAsset });
    assert.ok(html.includes('alt="A claim and its assumptions"'));
    assert.ok(html.includes('width="1200" height="800"'));
    assert.ok(
      html.includes('src="https://assets.example.test/media/claim.jpg"'),
    );
    assert.ok(!html.includes("data-event-ordinal"));
  });

  test("videos are user-started with a poster and captions enabled by default", () => {
    const html = renderWorkspace({ regions: regions(video), resolveAsset });
    for (const attribute of ["<video", " controls", " playsinline"]) {
      assert.ok(html.includes(attribute), attribute);
    }
    for (const absent of [" autoplay", " loop"]) {
      assert.ok(!html.includes(absent), absent);
    }
    for (const captions of [
      'poster="https://assets.example.test/media/poster.jpg"',
      '<track kind="captions"',
      'src="https://assets.example.test/media/proof.vtt" default',
    ]) {
      assert.ok(html.includes(captions), captions);
    }
    assert.ok(
      html.includes(
        'aria-label="A proof develops one justified step at a time"',
      ),
    );
    assert.ok(!html.includes("data-event-ordinal"));
  });

  test("media text and resolved URLs cannot inject markup", () => {
    const html = renderWorkspace({
      regions: regions({ ...image, alt: '"><script>bad</script>' }),
      resolveAsset: () => 'https://assets.example.test/a.jpg" onerror="bad',
    });
    for (const injected of ["<script>", ' onerror="bad']) {
      assert.ok(!html.includes(injected), injected);
    }
    assert.ok(html.includes("&lt;script&gt;bad&lt;/script&gt;"));
  });

  test("missing assets and malformed media fail explicitly", () => {
    assert.throws(() => renderWorkspace({ regions: regions(image) }), /asset/i);
    for (const node of [
      { ...image, alt: "" },
      { ...image, width: -1 },
      { ...video, seconds: 0 },
      { ...video, captions: "" },
    ]) {
      assert.throws(
        () => renderWorkspace({ regions: regions(node), resolveAsset }),
        /media|asset/i,
      );
    }
    assert.throws(
      () =>
        renderWorkspace({
          regions: regions(image),
          resolveAsset: () => "javascript:alert(1)",
        }),
      /asset/i,
    );
  });

  test("the document permits approved local media without enabling remote connections", () => {
    const html = workspaceHtml({
      nonce: "test",
      assetUri: "",
      scriptUri: "vscode-resource://out/webview/webview/main.js",
      cspSource: "vscode-resource:",
    });
    assert.ok(html.includes("media-src vscode-resource: data: blob:"));
    assert.ok(html.includes("connect-src 'none'"));
  });
});
