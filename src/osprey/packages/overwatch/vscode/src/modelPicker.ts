import * as vscode from "vscode";

interface ModelPreset extends vscode.QuickPickItem {
  readonly provider: string;
  readonly model: string;
  readonly askCustom?: boolean;
}

const PRESETS: readonly ModelPreset[] = [
  {
    label: "$(shield) Local Deterministic Hash",
    description: "local:local-hash-v1",
    detail: "Zero-latency offline 1024-dim IDF-weighted embeddings (no API key or daemon required)",
    provider: "local",
    model: "local-hash-v1",
  },
  {
    label: "$(server) Ollama — Nomic Embed Text",
    description: "ollama:nomic-embed-text",
    detail: "Local neural code embeddings via Ollama (http://127.0.0.1:11434)",
    provider: "ollama",
    model: "nomic-embed-text",
  },
  {
    label: "$(server) Ollama — Qwen3 Embedding",
    description: "ollama:qwen3-embedding:0.6b",
    detail: "Local multilingual code-aware neural embeddings via Ollama",
    provider: "ollama",
    model: "qwen3-embedding:0.6b",
  },
  {
    label: "$(cloud) OpenAI — text-embedding-3-small",
    description: "openai-compat:text-embedding-3-small",
    detail: "OpenAI-compatible embeddings API (uses OPENAI_API_KEY or custom env var)",
    provider: "openai-compat",
    model: "text-embedding-3-small",
  },
  {
    label: "$(cloud) OpenAI — text-embedding-3-large",
    description: "openai-compat:text-embedding-3-large",
    detail: "High-precision 3072-dim OpenAI embeddings",
    provider: "openai-compat",
    model: "text-embedding-3-large",
  },
  {
    label: "$(sparkle) Google Gemini — text-embedding-004",
    description: "gemini:text-embedding-004",
    detail: "Google Gemini embeddings API (uses GEMINI_API_KEY)",
    provider: "gemini",
    model: "text-embedding-004",
  },
  {
    label: "$(edit) Custom Provider / Model / Endpoint…",
    description: "vLLM, LiteLLM, OpenRouter, Voyage, Mistral, custom Ollama tag",
    detail: "Specify any provider, model ID, base URL, and API key environment variable",
    provider: "openai-compat",
    model: "",
    askCustom: true,
  },
];

export async function pickEmbeddingModel(): Promise<boolean> {
  const picked = await vscode.window.showQuickPick(PRESETS, {
    title: "Overwatch: Select Embedding Provider & Model",
    placeHolder: "Pick an offline or neural embedding model (re-embeds incrementally on switch)",
    matchOnDescription: true,
    matchOnDetail: true,
  });
  if (!picked) return false;

  const cfg = vscode.workspace.getConfiguration("overwatch");
  let provider = picked.provider;
  let model = picked.model;
  let url = cfg.get<string>("embedding.url", "");
  let apiKeyEnv = cfg.get<string>("embedding.apiKeyEnv", "");

  if (picked.askCustom) {
    const provPick = await vscode.window.showQuickPick(["local", "ollama", "openai-compat", "gemini"], {
      title: "Select Embedding Provider",
      placeHolder: "Provider protocol",
    });
    if (!provPick) return false;
    provider = provPick;
    const customModel = await vscode.window.showInputBox({
      title: "Embedding Model ID",
      prompt: "Exact model identifier sent to the embedding provider",
      value: cfg.get<string>("embedding.model", "text-embedding-3-small"),
    });
    if (!customModel) return false;
    model = customModel.trim();
    const customUrl = await vscode.window.showInputBox({
      title: "Custom Endpoint Base URL (optional)",
      prompt: "Leave blank for provider default",
      value: url,
    });
    if (customUrl === undefined) return false;
    url = customUrl.trim();
    const customKey = await vscode.window.showInputBox({
      title: "API Key Environment Variable Name (optional)",
      prompt: "Leave blank for OPENAI_API_KEY / GEMINI_API_KEY",
      value: apiKeyEnv,
    });
    if (customKey === undefined) return false;
    apiKeyEnv = customKey.trim();
  }

  await cfg.update("embedding.provider", provider, vscode.ConfigurationTarget.Workspace);
  await cfg.update("embedding.model", model, vscode.ConfigurationTarget.Workspace);
  await cfg.update("embedding.url", url, vscode.ConfigurationTarget.Workspace);
  await cfg.update("embedding.apiKeyEnv", apiKeyEnv, vscode.ConfigurationTarget.Workspace);
  return true;
}
