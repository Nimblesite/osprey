// Pure Osprey Native WASM live webview bridge for VSIX E2E verification & real screenshots.
// Runs BOTH real compiled Osprey WASM modules:
//   - `assets/overwatch-ext.wasm` (centralized Osprey Signal<T> extension controller)
//   - `assets/overwatch-ui.wasm`  (Osprey Native WASM Dashboard)
// plus the real bundled ARC `bin/overwatch` binary (scan + lsp). Zero TS state or signal libs.
import { randomBytes } from "node:crypto";
import { spawn } from "node:child_process";
import * as fs from "node:fs";
import * as http from "node:http";
import * as os from "node:os";
import * as path from "node:path";
import { document as askDoc, required, type Ask, type Completion } from "../src/osprey-ui/asks";
import { renderWorkspace } from "../src/osprey-ui/render";
import { createWorkspaceSession, type WorkspaceSession } from "../src/osprey-ui/session";
import { compileWasi } from "../src/osprey-ui/wasi";
import { startNativeRuntime } from "../src/osprey-ui/wasi-runner";
import { workspaceHtml } from "../src/osprey-ui/webview-html";
import { execOverwatchScan, OverwatchWasmHost, type ExtSettingsInput } from "../src/wasmHost";

const extRoot = path.resolve(__dirname, "..");
const workspaceRoot = process.argv[2] || "/tmp/ow-demo-cf6";
const port = Number(process.argv[3] || "0");
const darkInitial = process.argv[4] !== "light";

const wasmPath = path.join(extRoot, "assets", "overwatch-ui.wasm");
const cssPath = path.join(extRoot, "assets", "overwatch.css");
const webviewJsPath = path.join(extRoot, "out", "webview.js");
const overwatchBin = path.join(extRoot, "bin", "overwatch");

const defaultSettings: ExtSettingsInput = {
  binaryPath: overwatchBin,
  analysisMode: "both",
  provider: "local",
  model: "local-hash-v1",
  embeddingUrl: "",
  apiKeyEnv: "",
  highThreshold: "0.52",
  reviewThreshold: "0.42",
  judgeMode: "off",
  lspEnabled: true,
};

function hostArgsMap(ask: Ask): Map<string, string> {
  const out = new Map<string, string>();
  const flat = ask.texts(3);
  for (let i = 0; i + 1 < flat.length; i += 2) {
    out.set(flat[i] ?? "", flat[i + 1] ?? "");
  }
  return out;
}

function safeRead(root: string, filePath: string): { path: string; text: string; error: string } {
  try {
    const abs = path.isAbsolute(filePath) ? filePath : path.join(root, filePath);
    const text = fs.readFileSync(abs, "utf8");
    return { path: filePath, text: text.slice(0, 4 * 1024 * 1024), error: "" };
  } catch (err) {
    return { path: filePath, text: "", error: err instanceof Error ? err.message : String(err) };
  }
}

async function probeLspDiagnostics(root: string): Promise<number> {
  return new Promise((resolve) => {
    const child = spawn(overwatchBin, ["lsp", root], { stdio: ["pipe", "pipe", "pipe"] });
    let buf = Buffer.alloc(0);
    let count = 0;
    const timer = setTimeout(() => {
      child.kill();
      resolve(count);
    }, 4500);

    const sendMsg = (obj: unknown): void => {
      const body = Buffer.from(JSON.stringify(obj), "utf8");
      child.stdin.write(`Content-Length: ${body.length}\r\n\r\n`);
      child.stdin.write(body);
    };

    child.stdout.on("data", (chunk: Buffer) => {
      buf = Buffer.concat([buf, chunk]);
      while (true) {
        const sep = buf.indexOf("\r\n\r\n");
        if (sep < 0) break;
        const header = buf.slice(0, sep).toString("utf8");
        const m = /Content-Length:\s*(\d+)/i.exec(header);
        if (!m) break;
        const len = Number(m[1]);
        if (buf.length < sep + 4 + len) break;
        const payload = buf.slice(sep + 4, sep + 4 + len).toString("utf8");
        buf = buf.slice(sep + 4 + len);
        try {
          const msg = JSON.parse(payload) as Record<string, unknown>;
          if (msg.method === "textDocument/publishDiagnostics") {
            const params = msg.params as { diagnostics?: unknown[] };
            count += (params.diagnostics || []).length;
          }
          if (msg.id === 1) {
            sendMsg({ jsonrpc: "2.0", method: "initialized", params: {} });
            for (const rel of ["cli/test_plan.rs", "codegen/lambdas.rs", "dart/static_cells.rs"]) {
              const abs = path.join(root, rel);
              if (fs.existsSync(abs)) {
                sendMsg({
                  jsonrpc: "2.0",
                  method: "textDocument/didOpen",
                  params: {
                    textDocument: {
                      uri: `file://${abs}`,
                      languageId: "rust",
                      version: 1,
                      text: fs.readFileSync(abs, "utf8"),
                    },
                  },
                });
              }
            }
            setTimeout(() => {
              clearTimeout(timer);
              child.kill();
              resolve(count);
            }, 900);
          }
        } catch {
          // ignore
        }
      }
    });

    sendMsg({
      jsonrpc: "2.0",
      id: 1,
      method: "initialize",
      params: { processId: process.pid, rootUri: `file://${root}`, capabilities: {} },
    });
  });
}

function serializeMessage(msg: unknown): string {
  return JSON.stringify(msg, (_k, v: unknown) => {
    if (v instanceof ArrayBuffer) {
      return { __ab: Buffer.from(v).toString("base64") };
    }
    if (ArrayBuffer.isView(v)) {
      return { __ab: Buffer.from(v.buffer, v.byteOffset, v.byteLength).toString("base64") };
    }
    return v;
  });
}

interface ScanLogEntry {
  readonly mode: string;
  readonly provider: string;
  readonly model: string;
  readonly root: string;
  readonly findingsCount: number;
  readonly changedFile: string;
  readonly filesReparsed: number;
  readonly salsaRevision: number;
  readonly salsaEarlyCutoffs: number;
  readonly salsaMemoHits: number;
}

async function main(): Promise<void> {
  const compiled = await compileWasi(fs.readFileSync(wasmPath));
  const lspDiagnostics = await probeLspDiagnostics(workspaceRoot);

  // Real compiled Osprey WASM extension controller (`assets/overwatch-ext.wasm`).
  const host = await OverwatchWasmHost.start(extRoot, workspaceRoot, defaultSettings);
  let darkMode = darkInitial;
  let scans: ScanLogEntry[] = [];
  let copiedBriefs: string[] = [];
  let openedLocations: { readonly path: string; readonly line: number }[] = [];

  let sseClient: http.ServerResponse | undefined;
  let pendingMessages: string[] = [];
  let session: WorkspaceSession | undefined;
  let ac: AbortController | undefined;

  const pushToWebview = (msg: unknown): void => {
    const encoded = serializeMessage(msg);
    if (sseClient && !sseClient.writableEnded) {
      sseClient.write(`data: ${encoded}\n\n`);
    } else {
      pendingMessages.push(encoded);
    }
  };

  let fsWatcher: fs.FSWatcher | undefined;
  let pendingWatchResolve: ((rel: string) => void) | undefined;
  let watchDebounce: NodeJS.Timeout | undefined;

  host.subscribe((next) => {
    if (next.pendingWatchFile && pendingWatchResolve) {
      const consumed = next.pendingWatchFile;
      const resolve = pendingWatchResolve;
      pendingWatchResolve = undefined;
      void host.dispatch("ext:consumeWatch");
      resolve(consumed);
    }
  });

  const isIgnoredPath = (rel: string): boolean => {
    const n = rel.replace(/\\/g, "/");
    return (
      n === "" ||
      n.startsWith(".git/") ||
      n.startsWith(".overwatch/") ||
      n === ".overwatch" ||
      n.startsWith("target/") ||
      n.startsWith("node_modules/") ||
      n.includes("/.overwatch/")
    );
  };

  const triggerWatchFile = (relRaw: string): void => {
    const rel = relRaw.replace(/\\/g, "/");
    if (isIgnoredPath(rel)) return;
    if (watchDebounce) clearTimeout(watchDebounce);
    watchDebounce = setTimeout(() => {
      void host.dispatch("ext:queueWatch", { path: rel });
    }, 60);
  };

  const restartFsWatcher = (root: string): void => {
    if (watchDebounce) clearTimeout(watchDebounce);
    watchDebounce = undefined;
    void host.dispatch("ext:consumeWatch");
    if (pendingWatchResolve) {
      pendingWatchResolve("");
      pendingWatchResolve = undefined;
    }
    try {
      fsWatcher?.close();
    } catch {
      // ignore
    }
    fsWatcher = undefined;
    try {
      fsWatcher = fs.watch(root, { recursive: true }, (_ev, filename) => {
        if (typeof filename === "string" && filename.trim() !== "") {
          triggerWatchFile(filename);
        }
      });
    } catch {
      // ignore if directory missing
    }
  };

  const executeCapability = async (ask: Ask): Promise<Completion> => {
    const activeRoot = host.state.workspaceRoot || workspaceRoot;
    if (ask.kind === "read-texts") {
      const sliceKey = required(ask, 3, "slice");
      const files = ask.texts(1).map((p) => safeRead(activeRoot, p));
      return {
        ...askDoc({ files: files.map(({ path: p, error }) => ({ path: p, error })) }),
        slices: [{ key: sliceKey, text: JSON.stringify({ files }) }],
      };
    }
    if (ask.kind === "host-call") {
      const op = ask.text(2);
      const args = hostArgsMap(ask);
      const sliceKey = ask.text(6);
      if (op === "scan" || op === "watchDelta") {
        const root = args.get("root") || activeRoot;
        let changedFile = "";
        if (op === "watchDelta") {
          changedFile = await new Promise<string>((resolve) => {
            const already = host.state.pendingWatchFile;
            if (already) {
              void host.dispatch("ext:consumeWatch");
              resolve(already);
              return;
            }
            pendingWatchResolve = resolve;
          });
          if (!changedFile) {
            return { ...askDoc({ ok: true }), slices: [{ key: sliceKey || "watch", text: "" }] };
          }
        }
        await host.dispatch("ext:settings", {
          analysisMode: args.get("mode") || "both",
          provider: args.get("provider") || "local",
          model: args.get("model") || "local-hash-v1",
          embeddingUrl: args.get("embeddingUrl") ?? "",
          apiKeyEnv: args.get("apiKeyEnv") ?? "",
          highThreshold: args.get("highThreshold") || "0.52",
          reviewThreshold: args.get("reviewThreshold") || "0.42",
          judgeMode: args.get("judgeMode") || "off",
        });
        const st = await host.dispatch("ext:beginScan", changedFile ? { changedFile } : {});
        const rawJson = await execOverwatchScan(st.binaryPath, st.scanArgs, root);
        await host.dispatch(
          "ext:commitReport",
          changedFile ? { ticket: st.activeTicket, clearedFile: changedFile } : { ticket: st.activeTicket },
          rawJson,
        );
        const parsed = JSON.parse(rawJson) as {
          findings?: unknown[];
          stats?: { filesReparsed?: number; salsaRevision?: number; salsaEarlyCutoffs?: number; salsaMemoHits?: number };
        };
        scans = [
          ...scans,
          {
            mode: st.settings.analysisMode,
            provider: st.settings.provider,
            model: st.settings.model,
            root,
            findingsCount: (parsed.findings || []).length,
            changedFile,
            filesReparsed: parsed.stats?.filesReparsed ?? 0,
            salsaRevision: parsed.stats?.salsaRevision ?? 0,
            salsaEarlyCutoffs: parsed.stats?.salsaEarlyCutoffs ?? 0,
            salsaMemoHits: parsed.stats?.salsaMemoHits ?? 0,
          },
        ];
        return { ...askDoc({ ok: true }), slices: [{ key: sliceKey || (op === "watchDelta" ? "watch" : "report"), text: rawJson }] };
      }
      if (op === "copyBrief") {
        copiedBriefs = [...copiedBriefs, args.get("text") ?? ""];
        return askDoc({ copied: true });
      }
      if (op === "openLocation") {
        openedLocations = [
          ...openedLocations,
          {
            path: args.get("path") ?? "",
            line: Math.max(1, Number(args.get("line") ?? "1")),
          },
        ];
        return askDoc({ opened: true });
      }
      return askDoc({ ok: true });
    }
    return { ok: false, detail: `unsupported ${ask.kind}` };
  };

  const startFreshSession = (): WorkspaceSession => {
    const activeRoot = host.state.workspaceRoot || workspaceRoot;
    session?.dispose();
    ac?.abort();
    pendingMessages = [];
    restartFsWatcher(activeRoot);
    ac = new AbortController();
    session = createWorkspaceSession({
      runtime: startNativeRuntime(compiled, ac.signal),
      send: (message) => pushToWebview(message),
      execute: executeCapability,
      draw: (frame, regions, slices) =>
        renderWorkspace({
          regions,
          slices,
          theme: frame.theme,
          brand: false,
          loadingText: "Indexing workspace with Overwatch…",
        }),
      report: (error) => console.error("Overwatch UI error:", error.message),
    });
    return session;
  };

  const server = http.createServer(async (req, res) => {
    const parsed = new URL(req.url || "/", "http://127.0.0.1");
    const url = parsed.pathname;
    if (url === "/" || url === "/webview") {
      const qRoot = parsed.searchParams.get("root");
      const qDark = parsed.searchParams.get("dark");
      await host.dispatch("ext:workspace", { workspaceRoot: qRoot && qRoot.trim() !== "" ? qRoot : workspaceRoot });
      darkMode = qDark !== null ? qDark !== "false" : darkInitial;
      scans = [];
      copiedBriefs = [];
      openedLocations = [];
      const nonce = randomBytes(16).toString("base64");
      let html = workspaceHtml({
        nonce,
        assetUri: "",
        scriptUri: "/webview.js",
        cspSource: "'self'",
        loadingText: "Starting Overwatch Osprey Native engine…",
        stylesheetUri: "/overwatch.css",
      });
      const bridge = `<script nonce="${nonce}">
window.acquireVsCodeApi = function() {
  var revive = function(_k, v) {
    if (v && typeof v === "object" && typeof v.__ab === "string") {
      var bin = atob(v.__ab);
      var bytes = new Uint8Array(bin.length);
      for (var i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
      return bytes.buffer;
    }
    return v;
  };
  var es = new EventSource("/events");
  es.onmessage = function(ev) { window.postMessage(JSON.parse(ev.data, revive), "*"); };
  return {
    postMessage: function(msg) {
      fetch("/message", { method: "POST", headers: { "content-type": "application/json" }, body: JSON.stringify(msg) });
    }
  };
};
</script>`;
      html = html
        .replace("connect-src 'none'", "connect-src 'self'")
        .replace(`<script type="module"`, `${bridge}\n<script type="module"`);
      res.writeHead(200, { "content-type": "text/html; charset=utf-8" });
      res.end(html);
      return;
    }
    if (url === "/webview.js") {
      res.writeHead(200, { "content-type": "application/javascript; charset=utf-8" });
      res.end(fs.readFileSync(webviewJsPath));
      return;
    }
    if (url === "/overwatch.css") {
      res.writeHead(200, { "content-type": "text/css; charset=utf-8" });
      res.end(fs.readFileSync(cssPath));
      return;
    }
    if (url === "/e2e-telemetry") {
      res.writeHead(200, { "content-type": "application/json; charset=utf-8" });
      res.end(
        JSON.stringify({
          scans,
          copiedBriefs,
          openedLocations,
          lspDiagnostics,
          workspaceRoot: host.state.workspaceRoot || workspaceRoot,
          storeRevision: host.state.revision,
          storeFindingsCount: host.state.findingsCount,
          extWasmRevisions: host.state.revisions,
        }),
      );
      return;
    }
    if (url === "/events") {
      res.writeHead(200, {
        "content-type": "text/event-stream",
        "cache-control": "no-cache",
        connection: "keep-alive",
      });
      sseClient = res;
      for (const m of pendingMessages) res.write(`data: ${m}\n\n`);
      pendingMessages = [];
      req.on("close", () => {
        if (sseClient === res) sseClient = undefined;
      });
      return;
    }
    if (url === "/message" && req.method === "POST") {
      let body = "";
      req.on("data", (chunk) => { body += chunk; });
      req.on("end", () => {
        try {
          const msg = JSON.parse(body) as Record<string, unknown>;
          if (msg.type === "ready") {
            const activeRoot = host.state.workspaceRoot || workspaceRoot;
            const s = startFreshSession();
            void s.start({
              platform: "vscode",
              now: Math.floor(Date.now() / 1000),
              offset: 0,
              home: os.homedir(),
              arguments: [
                "--root", activeRoot,
                "--provider", "local",
                "--model", "local-hash-v1",
                "--dark", darkMode ? "true" : "false",
              ],
              dark: darkMode,
            });
          } else {
            session?.message(msg);
          }
        } catch (err) {
          console.error("Message error:", err);
        }
        res.writeHead(204);
        res.end();
      });
      return;
    }
    res.writeHead(404);
    res.end("Not found");
  });

  server.listen(port, "127.0.0.1", () => {
    const addr = server.address();
    const actualPort = typeof addr === "object" && addr ? addr.port : port;
    console.log(JSON.stringify({ ready: true, port: actualPort, lspDiagnostics, workspaceRoot }));
  });
}

void main();
