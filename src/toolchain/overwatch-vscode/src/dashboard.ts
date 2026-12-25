// The dashboard: `assets/overwatch-ui.wasm`, compiled from Osprey, in a webview
// ([OVERWATCH-UI]). This file only answers what the view asks of the editor.

import { randomBytes } from "node:crypto";
import { readFileSync } from "node:fs";
import * as path from "node:path";
import * as vscode from "vscode";
import { document as answer, type Ask, type Completion } from "../../vscode-extension/client/src/osprey-ui/asks";
import { renderWorkspace } from "../../vscode-extension/client/src/osprey-ui/render";
import { createWorkspaceSession, type WorkspaceSession } from "../../vscode-extension/client/src/osprey-ui/session";
import { compileWasi } from "../../vscode-extension/client/src/osprey-ui/wasi";
import { startNativeRuntime } from "../../vscode-extension/client/src/osprey-ui/wasi-runner";
import { workspaceHtml } from "../../vscode-extension/client/src/osprey-ui/webview-html";
import { Mailbox, readSources, reportFor, type Scans } from "./hostBridge";
import { openOptions } from "./wasmHost";

export type OpenLocation = (file: string, line: number) => Promise<void>;

function isDark(): boolean {
  const { kind } = vscode.window.activeColorTheme;
  return kind === vscode.ColorThemeKind.Dark || kind === vscode.ColorThemeKind.HighContrast;
}

export class Dashboard implements vscode.Disposable {
  private readonly folder: string;
  private panel: vscode.WebviewPanel | undefined;

  constructor(
    context: vscode.ExtensionContext,
    private readonly scans: Scans,
    private readonly openLocation: OpenLocation,
  ) {
    this.folder = context.extensionPath;
  }

  /** Shows the dashboard of the folder `root`. */
  public async show(root: string): Promise<void> {
    if (this.panel !== undefined) {
      this.panel.reveal();
      return;
    }
    const panel = this.createPanel();
    this.panel = panel;
    const compiled = await compileWasi(readFileSync(path.join(this.folder, "assets", "overwatch-ui.wasm")));
    const mailbox = new Mailbox();
    const stop = new AbortController();
    const session = createWorkspaceSession({
      runtime: startNativeRuntime(compiled, stop.signal),
      send: (message) => void panel.webview.postMessage(message),
      execute: (ask) => this.execute(ask, root, mailbox),
      draw: (frame, regions, slices) => renderWorkspace({ regions, slices, theme: frame.theme, brand: false, loadingText: "Starting Overwatch…" }),
      report: (error) => void vscode.window.showErrorMessage(`Overwatch: ${error.message}`),
    });
    const listening = this.scans.subscribe((result) => mailbox.deliver(result));
    panel.onDidDispose(() => {
      this.panel = undefined;
      listening.dispose();
      mailbox.close();
      session.dispose();
      stop.abort();
    });
    this.connect(panel, session, root);
  }

  public dispose(): void {
    this.panel?.dispose();
  }

  private createPanel(): vscode.WebviewPanel {
    const inFolder = (...parts: string[]): vscode.Uri => vscode.Uri.file(path.join(this.folder, ...parts));
    const panel = vscode.window.createWebviewPanel("overwatch.dashboard", "Overwatch", vscode.ViewColumn.One, {
      enableScripts: true,
      retainContextWhenHidden: true,
      localResourceRoots: [inFolder("out"), inFolder("assets")],
    });
    panel.iconPath = inFolder("media", "overwatch-activity.svg");
    return panel;
  }

  private connect(panel: vscode.WebviewPanel, session: WorkspaceSession, root: string): void {
    panel.webview.onDidReceiveMessage((message: { readonly type?: unknown } | undefined) => {
      if (message?.type === "ready") void session.start(openOptions(isDark(), ["--root", root]));
      else session.message(message);
    });
    const uriOf = (...parts: string[]): string => panel.webview.asWebviewUri(vscode.Uri.file(path.join(this.folder, ...parts))).toString();
    panel.webview.html = workspaceHtml({
      nonce: randomBytes(18).toString("base64"),
      assetUri: "",
      scriptUri: uriOf("out", "webview.js"),
      cspSource: panel.webview.cspSource,
      loadingText: "Starting Overwatch…",
      stylesheetUri: uriOf("assets", "overwatch.css"),
    });
  }

  private async execute(ask: Ask, root: string, mailbox: Mailbox): Promise<Completion> {
    if (ask.kind === "read-texts") return readSources(ask, root);
    const operation = ask.kind === "host-call" ? ask.text(2) : ask.kind;
    const given = new Map(ask.kind === "host-call" ? ask.pairs(3).map(({ name, value }) => [name, value]) : []);
    switch (operation) {
      case "scan":
      case "nextReport":
        return reportFor(ask, this.scans, mailbox);
      case "openLocation":
        await this.openLocation(given.get("path") ?? "", Number(given.get("line") ?? 1));
        return answer({ ok: true });
      case "copyBrief":
        await vscode.env.clipboard.writeText(given.get("text") ?? "");
        return answer({ ok: true });
      case "openSettings":
        void vscode.commands.executeCommand("overwatch.pickJudge");
        return answer({ ok: true });
      default:
        throw new Error(`The editor cannot do this: ${operation}`);
    }
  }
}
