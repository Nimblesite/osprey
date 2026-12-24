import * as vscode from "vscode";
import { LanguageClient, TransportKind, type LanguageClientOptions, type ServerOptions } from "vscode-languageclient/node";
import type { OverwatchSettings } from "./types";

export class OverwatchLspManager {
  private client: LanguageClient | undefined;

  public async start(binary: string, workspaceRoot: string, settings: OverwatchSettings): Promise<void> {
    await this.stop();
    if (!settings.lspEnabled) return;

    const args = ["lsp", workspaceRoot, "--provider", settings.provider, "--model", settings.model];
    if (settings.embeddingUrl.trim() !== "") args.push("--embedding-url", settings.embeddingUrl.trim());
    if (settings.apiKeyEnv.trim() !== "") args.push("--api-key-env", settings.apiKeyEnv.trim());

    const serverOptions: ServerOptions = {
      command: binary,
      args,
      transport: TransportKind.stdio,
      options: { cwd: workspaceRoot },
    };

    const clientOptions: LanguageClientOptions = {
      documentSelector: [
        { scheme: "file", language: "osprey" },
        { scheme: "file", language: "osprey-ml" },
        { scheme: "file", language: "rust" },
        { scheme: "file", language: "typescript" },
        { scheme: "file", language: "typescriptreact" },
        { scheme: "file", language: "javascript" },
        { scheme: "file", language: "javascriptreact" },
        { scheme: "file", language: "python" },
        { scheme: "file", language: "dart" },
        { scheme: "file", language: "go" },
        { scheme: "file", language: "c" },
        { scheme: "file", language: "cpp" },
        { scheme: "file", language: "csharp" },
        { scheme: "file", language: "fsharp" },
        { scheme: "file", language: "php" },
        { scheme: "file", language: "java" },
        { scheme: "file", language: "swift" },
        { scheme: "file", language: "kotlin" },
      ],
      initializationOptions: {
        embeddingProvider: settings.provider,
        embeddingModel: settings.model,
        embeddingUrl: settings.embeddingUrl,
        apiKeyEnv: settings.apiKeyEnv,
      },
    };

    this.client = new LanguageClient("overwatch", "Overwatch Overfitting LSP", serverOptions, clientOptions);
    await this.client.start();
  }

  public async stop(): Promise<void> {
    if (!this.client) return;
    const current = this.client;
    this.client = undefined;
    await current.stop();
  }
}
