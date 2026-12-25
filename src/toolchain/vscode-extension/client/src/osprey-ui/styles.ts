// The package workspace's complete stylesheet. It follows the editor theme for
// surfaces, text and borders; the navy/cyan identity lives in the brand
// lockup and accents so the page belongs in any VS Code colour theme.

export const WORKSPACE_STYLES = `
#osprey-runtime-status:not([hidden]) { position: fixed; bottom: 36px; left: 16px; z-index: 100; padding: 8px 12px; border: 1px solid var(--osp-border); border-radius: 4px; color: var(--osp-text); background: var(--osp-surface); opacity: 0; animation: osp-shown 0s 250ms forwards; }
@keyframes osp-shown { to { opacity: 1; } }
#osprey-root[aria-busy="true"] canvas { pointer-events: none; }
:root {
  color-scheme: light dark;
  --osp-canvas: var(--vscode-editor-background, light-dark(#f6f8fb, #0c1325));
  --osp-surface: var(--vscode-sideBar-background, light-dark(#ffffff, #161d2e));
  --osp-raised: var(--vscode-editorWidget-background, light-dark(#ffffff, #1d2538));
  --osp-text: var(--vscode-foreground, light-dark(#17223a, #dce1fb));
  --osp-muted: var(--vscode-descriptionForeground, light-dark(#5b6884, #9aa6c8));
  --osp-border: var(--vscode-panel-border, light-dark(#dce3ef, #2b354c));
  --osp-accent: var(--vscode-textLink-foreground, light-dark(#006b86, #77d7f4));
  --osp-accent-strong: var(--osp-brand-accent, light-dark(#006b86, #22b8cf));
  --osp-danger: var(--vscode-errorForeground, #d9534f);
  --osp-good: var(--vscode-testing-iconPassed, #3fb950);
  --osp-caution: var(--vscode-editorWarning-foreground, #d29922);
  --osp-radius: 12px;
  --osp-motion: 160ms;
  --osp-aside-width: 340px;
}
* { box-sizing: border-box; }
html, body { height: 100%; }
body {
  margin: 0;
  background: var(--osp-canvas);
  color: var(--osp-text);
  font-family: var(--vscode-font-family, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif);
  font-size: var(--vscode-font-size, 13px);
  line-height: 1.45;
  overflow: hidden;
}
button, input, textarea, select { font: inherit; color: inherit; }
.osp-math { font-family: "STIX Two Math", "Latin Modern Math", math; font-size: 1.25em; line-height: normal; max-width: 100%; }
.osp-editor { min-width: 0; }
.osp-editor-label { display: block; color: var(--osp-muted); margin-bottom: 12px; }
.osp-editor-surface { position: relative; min-height: 320px; }
.osp-editor-mirror, .osp-editor textarea { margin: 0; padding: 12px; width: 100%; min-height: 320px; font: 20px/1.7 "STIX Two Text", Georgia, serif; letter-spacing: normal; white-space: pre-wrap; overflow-wrap: break-word; tab-size: 4; border: 0; }
.osp-editor-mirror { position: absolute; inset: 0; pointer-events: none; overflow: hidden; }
.osp-editor-line { display: block; }
.osp-editor-underlined { text-decoration: underline wavy; text-underline-offset: 5px; }
.osp-editor textarea { display: block; position: relative; resize: vertical; background: transparent; color: transparent; caret-color: var(--osp-text); }
.osp-editor textarea:focus-visible { outline-offset: -2px; }
.osp-editor-feedback { margin: 8px 0 0; padding: 0; list-style: none; font-size: 14px; }
.osp-editor-feedback:empty { display: none; }
.osp-editor-inline .osp-editor-label, .osp-editor-inline .osp-editor-mirror { display: none; }
.osp-editor-inline textarea { color: var(--osp-text); resize: none; padding: 12px 0; border: 0; box-shadow: none; width: 100%; background: transparent; }
/* A compact editor is as tall as its text, not a document page. */
.osp-editor-inline .osp-editor-surface, .osp-editor-inline textarea { min-height: 0; }
.osp-editor-inline textarea { field-sizing: content; }
/* Writing in place shows the caret, not a box: a compact editor draws no focus outline. */
.osp-editor-inline textarea:focus, .osp-editor-inline textarea:focus-visible { outline: none; box-shadow: none; }
/* A document editor in a frame sized to the window fills it; the frame owns the height, so no grip. */
.osp-framed[style*="100dvh"] > .osp-editor:not(.osp-editor-inline), .osp-framed[style*="100dvh"] > .osp-editor:not(.osp-editor-inline) > label { flex: 1; min-height: 0; display: flex; flex-direction: column; }
.osp-framed[style*="100dvh"] > .osp-editor:not(.osp-editor-inline) .osp-editor-surface { flex: 1; min-height: 0; }
.osp-framed[style*="100dvh"] > .osp-editor:not(.osp-editor-inline) textarea { height: 100%; resize: none; }
.osp-editor-inline textarea::placeholder { font-style: italic; color: var(--osp-muted); }
.osp-editor-feedback li { margin-top: 8px; }
.osp-board { position: relative; width: 100%; height: min(70vh, 900px); min-height: 320px; overflow: hidden; background: var(--osp-board, #202723); }
.osp-board > img { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; pointer-events: none; border-radius: 0; }
.osp-board canvas { position: relative; display: block; width: 100%; height: 100%; touch-action: none; color: var(--osp-chalk, #ECEDE5); cursor: crosshair; }
.osp-layer { position: relative; min-width: 0; min-height: 0; }
.osp-layer-fill { display: flex; flex-direction: column; flex: 1; align-self: stretch; }
.osp-layer > :not(:first-child) { position: absolute; inset: 0; pointer-events: none; }
:is(.osp-layer > :not(:first-child), .osp-layer > :not(:first-child) *):is([data-event-ordinal], a, label, video, [data-context-host], .osp-dialog, .osp-alert, .osp-framed[style*="background:"]) { pointer-events: auto; }
.osp-themed { display: flex; flex-direction: column; flex: 1; min-height: 0; min-width: 0; }
.osp-dialog { position: absolute; inset: 0; z-index: 20; display: flex; justify-content: flex-end; align-items: flex-start; outline: none; }
.osp-dialog > .osp-framed { max-width: 100%; }
/* A dialog whose body the application did not frame is a centred card over a backdrop; a notice over a page is an opaque card the person presses to dismiss. */
.osp-layer > .osp-dialog:not(:has(> .osp-framed)) { position: fixed; z-index: 40; justify-content: center; align-items: center; padding: 16px; background: rgb(0 0 0 / 35%); }
.osp-layer > .osp-dialog:not(:has(> .osp-framed)) > * { width: min(480px, 100%); padding: 20px; border-radius: 12px; background: var(--osp-raised); box-shadow: 0 12px 32px rgb(0 0 0 / 25%); }
/* [UI-COMPONENTS] A layer draws its children in order: whatever follows a dialog sits above its backdrop. */
.osp-layer > .osp-dialog ~ :not(.osp-dialog) { z-index: 45; }
.osp-layer > .osp-alert { position: fixed; inset: auto 16px 16px auto; z-index: 50; max-width: min(420px, calc(100% - 32px)); background: var(--osp-raised); box-shadow: 0 8px 24px rgb(0 0 0 / 18%); cursor: pointer; }
.osp-framed[style*="--osp-frame-icon-label:"] .osp-button > span:not(.codicon):not(.osp-symbol) { display: var(--osp-frame-icon-label); }
.osp-symbol { display: inline-block; flex: 0 0 auto; width: 1em; height: 1em; vertical-align: middle; background: currentColor; mask-image: var(--osp-symbol-image); mask-position: center; mask-size: contain; mask-repeat: no-repeat; }
.osp-framed[style*="--osp-frame-symbol-size:"] :is(.osp-symbol, .codicon):not(.osp-icon *) { font-size: var(--osp-frame-symbol-size) !important; }
.osp-framed[style*="--osp-frame-button-padding:"] .osp-button { padding: var(--osp-frame-button-padding); width: 100%; }
.osp-axis-horizontal > .osp-framed[data-frame-width="fill"] { flex: 1; min-width: 0; }
/* A growing frame sized to the window still shares a row's width; its height stays the window's. */
.osp-axis-horizontal > .osp-framed[data-frame-grow="true"][style*="100dvh"] { flex: 1 1 0 !important; }
.osp-framed[style*="--osp-frame-row-padding:"] .osp-row { padding: var(--osp-frame-row-padding); border: var(--osp-frame-row-border); border-radius: var(--osp-frame-row-radius); background: transparent; box-shadow: none; }
.osp-framed[style*="--osp-frame-row-padding:"] .osp-row:hover { background: color-mix(in srgb, var(--osp-accent) 7%, transparent); }
.osp-framed[style*="--osp-frame-row-padding:"] .osp-row.osp-selected { background: var(--osp-brand-selection); }
.osp-framed[style*="--osp-frame-row-padding:"] .osp-rows { gap: var(--osp-stack-gap, 6px); }
.osp-framed[style*="--osp-frame-line-height:"] .osp-text { line-height: var(--osp-frame-line-height) !important; }
.osp-framed[style*="--osp-frame-tracking:"] .osp-text { letter-spacing: var(--osp-frame-tracking) !important; }
.osp-framed[style*="--osp-frame-control-padding:"] .osp-button { padding-inline: var(--osp-frame-control-padding); }
.osp-rich-text { white-space: pre-wrap; overflow-wrap: anywhere; }
.osp-framed > .osp-axis-horizontal { align-items: var(--osp-stack-align, center) !important; }
.osp-framed > .osp-stack { gap: var(--osp-stack-gap, 12px); }
.osp-framed .osp-button { flex-direction: var(--osp-frame-symbol-direction, row); }
.osp-framed .osp-board > img { mask-image: var(--osp-frame-backdrop-mask, none); mask-composite: intersect; mix-blend-mode: var(--osp-frame-backdrop-blend, normal); }
.osp-framed[data-frame-grow="true"] > .osp-stack { flex: 1; min-height: 0; }
.osp-framed { --osp-font-serif: "STIX Two Text", Georgia, serif; --osp-font-sans: "Geist", sans-serif; --osp-font-mono: Menlo, ui-monospace, monospace; }
.osp-framed[style*="--osp-frame-font:"] .osp-text { font-family: var(--osp-frame-font) !important; }
.osp-framed[style*="--osp-frame-text-size:"] .osp-text { font-size: var(--osp-frame-text-size) !important; }
.osp-framed[style*="--osp-frame-font-style:"] .osp-text { font-style: var(--osp-frame-font-style) !important; }
.osp-framed[style*="--osp-frame-control-height:"] .osp-button { min-height: var(--osp-frame-control-height); }
.osp-framed[style*="--osp-frame-control-fill:"] .osp-button-plain { background: var(--osp-frame-control-fill); border-color: transparent; }
.osp-framed[style*="--osp-frame-ink:"] .osp-button-plain { color: var(--osp-frame-ink); }
.osp-framed[style*="--osp-frame-control-fill:"] .osp-button-plain:hover:not(:disabled) { background: var(--osp-frame-control-fill); border-color: transparent; }
.osp-framed[style*="--osp-frame-icon-label:"] .osp-button { min-width: var(--osp-frame-control-height, 32px); }
.osp-framed[style*="--osp-frame-font:"] .osp-button { font-family: var(--osp-frame-font); }
.osp-framed[style*="--osp-frame-text-size:"] .osp-button { font-size: var(--osp-frame-text-size); }
.osp-framed[style*="--osp-frame-text-size:"] .osp-math { font-size: calc(var(--osp-frame-text-size) * var(--osp-frame-math-scale, 1)) !important; }
.osp-framed[style*="--osp-frame-text-size:"] .osp-editor textarea, .osp-framed[style*="--osp-frame-text-size:"] .osp-editor-mirror, .osp-framed[style*="--osp-frame-text-size:"] .osp-editor-surface { font-size: var(--osp-frame-text-size) !important; }
.osp-framed[style*="--osp-frame-font:"] .osp-editor textarea, .osp-framed[style*="--osp-frame-font:"] .osp-editor-mirror, .osp-framed[style*="--osp-frame-font:"] .osp-editor-surface { font-family: var(--osp-frame-font) !important; }
.osp-media-image, .osp-media-video { display: block; width: 100%; max-width: 100%; height: auto; border-radius: 4px; }
.osp-media-video { background: var(--osp-board, #202723); }
@media (forced-colors: active) { .osp-editor-mirror { display: none; } .osp-editor textarea { color: CanvasText; } }
button { cursor: pointer; }
button:disabled { cursor: default; opacity: .48; }
button[data-paused]:disabled { opacity: 1; animation: osp-paused 0s 250ms forwards; }
@keyframes osp-paused { to { opacity: .48; } }
:focus-visible { outline: 2px solid var(--osp-accent); outline-offset: 2px; }
.osp-shell { height: 100vh; display: flex; flex-direction: column; min-height: 0; }
#osprey-root { flex: 1 1 auto; min-height: 0; overflow: hidden; }
.osp-root { height: 100%; display: flex; flex-direction: column; }
.osp-region { min-height: 0; }
.osp-screen { display: flex; flex-direction: column; height: 100%; min-height: 0; }
.osp-screen-header {
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: 16px;
  padding: 14px 24px;
  border-bottom: 1px solid var(--osp-border);
  background:
    linear-gradient(100deg, color-mix(in srgb, var(--osp-brand-canvas, #0b1b33) 16%, transparent), transparent 46%),
    linear-gradient(0deg, var(--osp-surface), var(--osp-surface));
}
.osp-brand-lockup { display: flex; align-items: center; gap: 10px; min-width: 88px; }
.osp-brand { width: 28px; height: 28px; border-radius: 7px; object-fit: contain; }
.osp-brand-word { font-weight: 700; letter-spacing: .02em; color: var(--osp-accent-strong); }
.osp-brand-name { font-weight: 700; letter-spacing: .035em; text-transform: uppercase; font-size: 10px; color: var(--osp-muted); }
.osp-screen-titles h1 { margin: 0; font-size: 19px; line-height: 1.2; letter-spacing: -.01em; }
.osp-screen-titles p { margin: 3px 0 0; color: var(--osp-muted); font-size: 12px; }
.osp-toolbar { display: flex; align-items: center; justify-content: flex-end; gap: 8px; flex-wrap: wrap; }
.osp-screen-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px 16px 16px;
  overflow: auto;
}
.osp-screen-body > .osp-split, .osp-screen-body > .osp-aside { flex: 1; min-height: 0; }
.osp-stack { display: flex; gap: 12px; min-width: 0; }
.osp-axis-vertical { flex-direction: column; }
.osp-axis-horizontal { flex-direction: row; align-items: center; flex-wrap: wrap; }
.osp-split { display: flex; gap: 18px; min-height: 0; min-width: 0; }
.osp-pane { flex: 1 1 0; min-width: 0; min-height: 0; overflow: auto; padding-right: 2px; }
.osp-aside { display: flex; gap: 0; min-height: 0; min-width: 0; }
.osp-aside-pane { flex: 1 1 0; min-width: 0; min-height: 0; overflow: auto; }
.osp-aside-column { flex: 0 0 var(--osp-aside-width); width: var(--osp-aside-width); min-width: 0; overflow: auto; }
.osp-side-leading .osp-aside-column { order: 0; }
.osp-side-trailing .osp-aside-column { order: 2; }
.osp-splitter { flex: 0 0 9px; width: 9px; display: flex; align-items: center; justify-content: center; cursor: col-resize; border-radius: 6px; }
.osp-splitter span { width: 2px; height: 42px; border-radius: 2px; background: var(--osp-border); transition: background var(--osp-motion); }
.osp-splitter:hover span, .osp-splitter:focus-visible span, .osp-splitter.osp-dragging span { background: var(--osp-accent); }
.osp-section {
  background: var(--osp-surface);
  border: 1px solid var(--osp-border);
  border-radius: var(--osp-radius);
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-width: 0;
}
.osp-section-title { font-size: 11px; font-weight: 700; letter-spacing: .08em; text-transform: uppercase; color: var(--osp-muted); }
.osp-section-body { display: flex; flex-direction: column; gap: 10px; min-width: 0; }
.osp-section-footer { color: var(--osp-muted); font-size: 11px; border-top: 1px solid var(--osp-border); padding-top: 10px; }
.osp-text { margin: 0; white-space: pre-wrap; }
.osp-role-display { font-size: 30px; line-height: 1.1; font-weight: 700; letter-spacing: -.02em; }
.osp-role-large { font-size: 22px; line-height: 1.2; font-weight: 650; letter-spacing: -.01em; }
.osp-role-title { font-size: 18px; font-weight: 650; }
.osp-role-heading { font-size: 15px; font-weight: 650; }
.osp-role-lead { font-size: 15px; color: var(--osp-muted); }
.osp-role-headline { font-size: 14px; font-weight: 600; }
.osp-role-callout { font-size: 13px; font-weight: 550; }
.osp-role-caption { font-size: 11.5px; color: var(--osp-muted); }
.osp-role-eyebrow { font-size: 10px; font-weight: 700; letter-spacing: .1em; text-transform: uppercase; }
.osp-role-mono { font-family: var(--vscode-editor-font-family, "SFMono-Regular", Consolas, monospace); font-size: 12px; }
.osp-tone-primary { color: var(--osp-text); }
.osp-tone-secondary { color: var(--osp-muted); }
.osp-tone-accent { color: var(--osp-accent); }
.osp-tone-good { color: var(--osp-good); }
.osp-tone-caution { color: var(--osp-caution); }
.osp-tone-danger { color: var(--osp-danger); }
.osp-symbol-unknown { color: var(--osp-danger) !important; }
.codicon { flex: 0 0 auto; }
.osp-icon { display: inline-flex; color: var(--osp-muted); font-size: var(--osp-frame-text-size, 32px); }
.osp-icon > :is(.osp-symbol, .codicon) { font-size: inherit; }
.osp-framed[style*="color:"] .osp-icon { color: inherit; }
.osp-label { display: inline-flex; align-items: center; gap: 7px; }
.osp-pair { display: grid; grid-template-columns: minmax(90px, .5fr) 1fr; gap: 12px; padding: 7px 0; border-bottom: 1px solid var(--osp-border); }
.osp-pair-label { color: var(--osp-muted); }
.osp-pair-value { font-family: var(--vscode-editor-font-family, monospace); overflow-wrap: anywhere; }
.osp-badge { display: inline-flex; align-items: center; gap: 6px; width: fit-content; padding: 3px 9px 3px 7px; border-radius: 999px; font-size: 11px; font-weight: 600; border: 1px solid color-mix(in srgb, currentColor 35%, transparent); background: color-mix(in srgb, currentColor 10%, transparent); }
.osp-badge .codicon { font-size: 13px; }
.osp-badge.osp-tone-primary { color: var(--osp-text); }
.osp-button { display: inline-flex; align-items: center; justify-content: center; gap: 7px; border: 1px solid var(--osp-border); background: var(--osp-raised); color: var(--osp-text); border-radius: 8px; padding: 7px 12px; min-height: 32px; transition: background var(--osp-motion), border-color var(--osp-motion); }
.osp-button:hover:not(:disabled) { border-color: var(--osp-accent); background: color-mix(in srgb, var(--osp-accent) 8%, var(--osp-raised)); }
.osp-button-prominent { background: var(--osp-accent-strong); border-color: transparent; color: light-dark(#ffffff, #06111f); font-weight: 650; }
.osp-button-filled { background: var(--osp-brand-accent, var(--osp-accent-strong)); color: var(--osp-brand-canvas, var(--osp-surface)); border-radius: 5px; }
.osp-button-prominent:hover:not(:disabled), .osp-button-filled:hover:not(:disabled) { background: color-mix(in srgb, var(--osp-brand-accent, #22b8cf) 82%, white); }
.osp-button-destructive { color: var(--osp-danger); border-color: color-mix(in srgb, var(--osp-danger) 55%, transparent); background: transparent; }
.osp-button-destructive:hover:not(:disabled) { background: color-mix(in srgb, var(--osp-danger) 10%, transparent); border-color: var(--osp-danger); }
.osp-button .codicon { font-size: 15px; }
.osp-field { display: flex; flex-direction: column; gap: 6px; min-width: 0; }
.osp-field > span { font-size: 11px; font-weight: 650; letter-spacing: .02em; color: var(--osp-muted); }
.osp-field input, .osp-field textarea, .osp-field select {
  width: 100%; border: 1px solid var(--osp-brand-outline, var(--vscode-input-border, var(--osp-border)));
  background: var(--osp-brand-surface, var(--vscode-input-background, var(--osp-raised))); color: var(--osp-brand-primary, var(--vscode-input-foreground, var(--osp-text)));
  border-radius: 8px; padding: 8px 10px; outline: none; transition: border-color var(--osp-motion), box-shadow var(--osp-motion);
}
.osp-picker { position: relative; display: flex; align-items: center; min-width: 0; color: var(--osp-muted); }
.osp-picker select { appearance: none; width: 100%; min-height: var(--osp-frame-control-height, 32px); padding: 0 28px 0 8px; border: 0; border-radius: 8px; background: transparent; color: inherit; font: inherit; cursor: pointer; }
.osp-picker > :last-child { position: absolute; right: 10px; pointer-events: none; font-size: 9px; }
.osp-framed[style*="--osp-frame-font:"] :is(.osp-picker select, .osp-field input, .osp-field textarea, .osp-field > span) { font-family: var(--osp-frame-font); }
.osp-framed[style*="--osp-frame-text-size:"] :is(.osp-picker select, .osp-field input, .osp-field textarea) { font-size: var(--osp-frame-text-size); }
.osp-framed[style*="--osp-frame-control-height:"] .osp-field input { min-height: var(--osp-frame-control-height); }
.osp-field input:focus, .osp-field textarea:focus, .osp-field select:focus { border-color: var(--osp-accent); box-shadow: 0 0 0 1px var(--osp-accent); }
.osp-field textarea { resize: vertical; min-height: 72px; }
.osp-field input::placeholder, .osp-field textarea::placeholder { color: var(--osp-muted); }
.osp-root ::selection { background: color-mix(in srgb, var(--osp-accent) 30%, transparent); }
/* Quiet controls draw no chrome of their own: the frame is the field, the placeholder its caption. */
.osp-framed[style*="--osp-frame-control-fill:"] .osp-field > span { display: none; }
.osp-framed[style*="--osp-frame-control-fill:"] .osp-field input { border: 0; background: transparent; box-shadow: none; outline: none; }
.osp-framed[style*="--osp-frame-control-fill:"]:has(> .osp-field input:focus) { box-shadow: 0 0 0 3px color-mix(in srgb, var(--osp-accent) 28%, transparent); border-color: var(--osp-accent); }
.osp-toggle { display: inline-flex; align-items: center; gap: 10px; border: 0; background: transparent; padding: 5px 0; }
.osp-switch { width: 32px; height: 18px; border-radius: 999px; border: 1px solid var(--osp-border); background: var(--osp-canvas); display: inline-flex; align-items: center; padding: 2px; transition: background var(--osp-motion); }
.osp-switch span { width: 12px; height: 12px; border-radius: 50%; background: var(--osp-muted); transition: transform var(--osp-motion), background var(--osp-motion); }
.osp-toggle.osp-on .osp-switch { background: var(--osp-accent-strong); border-color: transparent; }
.osp-toggle.osp-on .osp-switch span { transform: translateX(14px); background: var(--osp-canvas); }
.osp-rows { display: flex; flex-direction: column; gap: 2px; }
.osp-row-group { font-size: 10px; font-weight: 700; letter-spacing: .09em; text-transform: uppercase; color: var(--osp-muted); padding: 12px 8px 5px; }
.osp-row { display: flex; align-items: flex-start; gap: 10px; width: 100%; text-align: left; border: 1px solid transparent; background: transparent; border-radius: 9px; padding: 9px 10px; }
.osp-row:hover { background: color-mix(in srgb, var(--osp-accent) 7%, transparent); }
.osp-row.osp-selected { background: color-mix(in srgb, var(--osp-accent) 12%, var(--osp-surface)); border-color: color-mix(in srgb, var(--osp-accent) 45%, transparent); }
.osp-row .codicon { margin-top: 2px; color: var(--osp-muted); }
.osp-row-cell { min-width: 0; flex: 1; }
.osp-tabs { display: flex; flex-direction: column; gap: 12px; }
.osp-tablist { display: flex; gap: 4px; border-bottom: 1px solid var(--osp-border); }
.osp-tab { display: inline-flex; align-items: center; gap: 6px; border: 0; border-bottom: 2px solid transparent; background: transparent; color: var(--osp-muted); padding: 8px 11px; margin-bottom: -1px; }
.osp-tab.osp-selected { color: var(--osp-text); border-bottom-color: var(--osp-accent); font-weight: 600; }
.osp-tabbody { min-height: 0; }
.osp-disclosure { border: 1px solid var(--osp-border); border-radius: 10px; background: var(--osp-surface); overflow: hidden; }
.osp-disclosure-head { display: flex; align-items: center; gap: 8px; width: 100%; text-align: left; border: 0; background: transparent; padding: 10px 12px; font-weight: 600; }
.osp-disclosure-arrow { display: inline-flex; transition: transform var(--osp-motion); color: var(--osp-muted); }
.osp-disclosure-arrow.osp-open { transform: rotate(90deg); }
.osp-disclosure-body { padding: 0 12px 12px; display: flex; flex-direction: column; gap: 10px; }
.osp-alert { position: relative; display: flex; gap: 10px; padding: 10px 12px; border: 1px solid color-mix(in srgb, var(--osp-caution) 45%, transparent); background: color-mix(in srgb, var(--osp-caution) 9%, transparent); border-radius: 9px; }
.osp-alert strong { display: block; }
/* The button covers the whole card: press anywhere, or use the keyboard. */
.osp-alert-dismiss { align-self: flex-start; margin-left: auto; padding: 2px; border: 0; background: none; color: inherit; }
.osp-alert-dismiss::after { content: ""; position: absolute; inset: 0; border-radius: inherit; }
.osp-alert p { margin: 2px 0 0; color: var(--osp-muted); }
.osp-alert-icon { color: var(--osp-caution); }
.osp-menu { position: fixed; z-index: 20; min-width: 220px; display: flex; flex-direction: column; gap: 2px; padding: 6px; background: var(--vscode-menu-background, var(--osp-raised)); border: 1px solid var(--vscode-menu-border, var(--osp-border)); border-radius: 9px; box-shadow: 0 10px 26px rgba(0, 0, 0, .28); }
.osp-menu[hidden], .osp-disclosure-body[hidden] { display: none; }
.osp-context-body { min-width: 0; }
.osp-context-host { min-width: 0; }
.osp-empty { display: flex; flex-direction: column; align-items: center; justify-content: center; text-align: center; gap: 8px; padding: 44px 24px; border: 1px dashed var(--osp-border); border-radius: var(--osp-radius); background: color-mix(in srgb, var(--osp-surface) 70%, transparent); min-height: 240px; }
.osp-empty-symbol { color: var(--osp-accent); }
.osp-empty-symbol .codicon { font-size: 32px; }
.osp-empty h2 { margin: 4px 0 0; font-size: 16px; }
.osp-empty p { margin: 0; color: var(--osp-muted); max-width: 46ch; }
.osp-link { display: inline-flex; align-items: center; gap: 6px; color: var(--osp-accent); text-decoration: none; }
.osp-link:hover { text-decoration: underline; }
.osp-link-disabled { color: var(--osp-muted); }
.osp-divider { border: 0; border-top: 1px solid var(--osp-border); width: 100%; margin: 2px 0; }
.osp-spacer { flex: 1 1 auto; }
.osp-segments { display: inline-flex; gap: 2px; }
.osp-segment { width: 16px; height: 5px; border-radius: 999px; background: currentColor; }
.osp-segment.osp-tone-primary { color: var(--osp-muted); }
.osp-progress { display: grid; grid-template-columns: 1fr auto; gap: 6px 10px; align-items: center; }
.osp-progress-track { grid-column: 1 / -1; height: 5px; border-radius: 999px; background: var(--osp-border); overflow: hidden; }
.osp-progress-track span { display: block; width: 35%; height: 100%; background: var(--osp-accent); border-radius: inherit; animation: osp-pulse 1.4s ease-in-out infinite alternate; }
.osp-progress-label { font-weight: 600; }
.osp-meter { display: grid; gap: 4px; }
.osp-meter-track { height: 6px; border-radius: 999px; background: var(--osp-border); overflow: hidden; }
.osp-meter-track span { display: block; height: 100%; background: currentColor; border-radius: inherit; }
.osp-meter-label { color: var(--osp-muted); font-size: 11px; }
.osp-progress-detail { color: var(--osp-muted); font-size: 11px; }
.osp-swatch { display: inline-flex; align-items: center; gap: 7px; }
.osp-swatch > span:first-child { width: 18px; height: 18px; border-radius: 5px; border: 1px solid var(--osp-border); background: linear-gradient(135deg, var(--osp-swatch-light) 50%, var(--osp-swatch-dark) 50%); }
.osp-slot { display: contents; }
.osp-loading { height: 100%; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 12px; color: var(--osp-muted); }
.osp-spinner { width: 24px; height: 24px; border-radius: 50%; border: 2px solid var(--osp-border); border-top-color: var(--osp-accent); animation: osp-spin .8s linear infinite; }
#osprey-diagnostics { flex: 0 0 auto; margin: 12px 24px 0; padding: 9px 12px; border: 1px solid var(--osp-danger); border-radius: 8px; color: var(--osp-danger); white-space: pre-wrap; overflow-wrap: anywhere; background: color-mix(in srgb, var(--osp-danger) 8%, transparent); }
#osprey-diagnostics[hidden] { display: none; }
@keyframes osp-spin { to { transform: rotate(360deg); } }
@keyframes osp-pulse { from { opacity: .45; } to { opacity: 1; } }
@media (max-width: 900px) {
  .osp-split { flex-direction: column; flex: 0 0 auto !important; }
  .osp-split > .osp-pane { flex: 0 0 auto; overflow: visible; }
  .osp-aside { flex-direction: column; }
  .osp-aside-column { flex-basis: auto; width: 100%; }
  .osp-splitter { display: none; }
  .osp-brand-name { display: none; }
  .osp-brand-lockup { min-width: 0; }
}
@media (max-width: 600px) {
  .osp-screen-header { grid-template-columns: minmax(0, 1fr); }
  .osp-toolbar { justify-content: flex-start; }
}
@media (prefers-reduced-motion: reduce) {
  *, *::before, *::after { animation-duration: .01ms !important; transition-duration: .01ms !important; }
}
body.vscode-high-contrast .osp-section, body.vscode-high-contrast .osp-button { border-width: 2px; }
body.vscode-high-contrast .osp-row.osp-selected { outline: 1px solid var(--osp-accent); }
`;

// [NATIVE-SHM-VIEW] Plain view rows: the structural styles of a frame with no told components
// (the Tally example). Their classes are prefixed osp-view- so the component vocabulary's
// stylesheet above never reaches them, and every colour, size and space of a control still
// arrives as an inline declaration its row carries. The scene canvas rules serve both paths.

export const VIEW_STYLES = `
.osp-view { display: flex; flex-direction: column; flex-grow: 1; min-height: 0; overflow: auto; }
.osp-view-control { min-width: 0; }
.osp-view-control.osp-view-press, .osp-view-control.osp-view-toggle, .osp-view-control.osp-view-option { font: inherit; color: inherit; border: 0; }
.osp-view-control.osp-view-entry, .osp-view-control.osp-view-editor { outline: none; }
.osp-view-control.osp-view-entry:focus, .osp-view-control.osp-view-editor:focus { outline: 1px solid var(--vscode-focusBorder); }
.osp-view-led { display: inline-flex; align-items: center; gap: 6px; }
.osp-view-symbol { display: inline-flex; width: 1em; justify-content: center; }
.osp-view-switch { display: inline-flex; width: 1.4em; height: 1.4em; align-items: center; justify-content: center;
  border: 1px solid currentColor; border-radius: 3px; }
.osp-view-switch[data-chosen="true"] { background: currentColor; color: var(--vscode-editor-background); }
.osp-canvas-frame { position: relative; display: flex; min-height: 0; }
.osp-canvas { outline: none; }
.osp-canvas:focus-visible { outline: 1px solid var(--vscode-focusBorder); }
.osp-access { border: 0; background: transparent; }
`;
