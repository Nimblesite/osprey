// Shared pure host-bridge helpers used by the VS Code webview dashboard,
// extension host, and WASM-backed E2E harness (zero duplicated capability logic).

import * as fs from "node:fs";
import * as path from "node:path";
import { document as askDoc, required, type Ask, type Completion } from "../../vscode-extension/client/src/osprey-ui/asks";
import { execOverwatchScan, type ExtSettingsInput, type ExtStateSnapshot, type OverwatchWasmHost } from "./wasmHost";

const MAX_TEXT = 4 * 1024 * 1024;

export function safeReadWorkspaceFile(workspaceRoot: string, filePath: string): { path: string; text: string; error: string } {
  try {
    const resolvedRoot = fs.realpathSync(workspaceRoot);
    const candidate = path.isAbsolute(filePath) ? filePath : path.join(resolvedRoot, filePath);
    const resolved = fs.realpathSync(candidate);
    if (!resolved.startsWith(resolvedRoot + path.sep) && resolved !== resolvedRoot) {
      return { path: filePath, text: "", error: "Path escapes workspace root" };
    }
    const text = fs.readFileSync(resolved, "utf8");
    return { path: filePath, text: text.slice(0, MAX_TEXT), error: "" };
  } catch (err) {
    return { path: filePath, text: "", error: err instanceof Error ? err.message : String(err) };
  }
}

export function hostArgsMap(ask: Ask): Map<string, string> {
  const out = new Map<string, string>();
  const flat = ask.texts(3);
  for (let i = 0; i + 1 < flat.length; i += 2) {
    out.set(flat[i] ?? "", flat[i + 1] ?? "");
  }
  return out;
}

export function isIgnoredRel(rel: string): boolean {
  const norm = rel.replace(/\\/g, "/");
  return (
    norm === "" ||
    norm === ".overwatch" ||
    norm.startsWith(".git/") ||
    norm.startsWith(".overwatch/") ||
    norm.startsWith("target/") ||
    norm.startsWith("node_modules/") ||
    norm.includes("/.git/") ||
    norm.includes("/.overwatch/") ||
    norm.includes("/node_modules/")
  );
}

export function settingsPatchFromArgs(args: Map<string, string>): ExtSettingsInput {
  const patch: Record<string, string> = {};
  if (args.get("mode")) patch.analysisMode = args.get("mode")!;
  if (args.get("provider")) patch.provider = args.get("provider")!;
  if (args.get("model")) patch.model = args.get("model")!;
  if (args.has("embeddingUrl")) patch.embeddingUrl = args.get("embeddingUrl") ?? "";
  if (args.has("apiKeyEnv")) patch.apiKeyEnv = args.get("apiKeyEnv") ?? "";
  if (args.get("highThreshold")) patch.highThreshold = args.get("highThreshold")!;
  if (args.get("reviewThreshold")) patch.reviewThreshold = args.get("reviewThreshold")!;
  if (args.get("judgeMode")) patch.judgeMode = args.get("judgeMode")!;
  return patch;
}

export function handleReadTextsAsk(ask: Ask, workspaceRoot: string): Completion {
  const sliceKey = required(ask, 3, "slice");
  const files = ask.texts(1).map((p) => safeReadWorkspaceFile(workspaceRoot, p));
  return {
    ...askDoc({ files: files.map(({ path: p, error }) => ({ path: p, error })) }),
    slices: [{ key: sliceKey, text: JSON.stringify({ files }) }],
  };
}

export async function runCommittedScan(
  host: OverwatchWasmHost,
  root: string,
  changedFile: string,
  onBegin?: (ticket: number) => void,
): Promise<{ st: ExtStateSnapshot; rawJson: string }> {
  const st = await host.dispatch("ext:beginScan", changedFile ? { changedFile } : {});
  onBegin?.(st.activeTicket);
  const rawJson = await execOverwatchScan(st.binaryPath, st.scanArgs, root);
  await host.dispatch(
    "ext:commitReport",
    changedFile ? { ticket: st.activeTicket, clearedFile: changedFile } : { ticket: st.activeTicket },
    rawJson,
  );
  return { st, rawJson };
}

export async function handleScanOrWatchOp(params: {
  op: "scan" | "watchDelta";
  args: Map<string, string>;
  sliceKey: string;
  fallbackRoot: string;
  host: OverwatchWasmHost;
  setPendingWatchResolve: (resolve: (rel: string) => void) => void;
  onScanComplete?: (info: { st: ExtStateSnapshot; rawJson: string; root: string; changedFile: string }) => void;
}): Promise<Completion> {
  const { op, args, sliceKey, fallbackRoot, host, setPendingWatchResolve, onScanComplete } = params;
  const root = args.get("root") || fallbackRoot;
  let changedFile = "";
  if (op === "watchDelta") {
    changedFile = await new Promise<string>((resolve) => {
      const already = host.state.pendingWatchFile;
      if (already) {
        void host.dispatch("ext:consumeWatch");
        resolve(already);
        return;
      }
      setPendingWatchResolve(resolve);
    });
    if (!changedFile) {
      return { ...askDoc({ ok: true }), slices: [{ key: sliceKey || "watch", text: "" }] };
    }
  }
  const patch = settingsPatchFromArgs(args);
  if (Object.keys(patch).length > 0) {
    await host.dispatch("ext:settings", patch as Record<string, unknown>);
  }
  const { st, rawJson } = await runCommittedScan(host, root, changedFile);
  onScanComplete?.({ st, rawJson, root, changedFile });
  return {
    ...askDoc(changedFile ? { ok: true, changedRel: changedFile } : { ok: true }),
    slices: [{ key: sliceKey || (op === "watchDelta" ? "watch" : "report"), text: rawJson }],
  };
}
