// [CI-EDITOR-PARITY] A minimal LSP client over stdio for CI gates: it starts
// `osprey lsp`, answers the server's own requests, records every error each
// published file carries, and resolves once the workspace sweep reports its
// work-done progress `end` (#569).
import { spawn } from 'node:child_process';
import { pathToFileURL } from 'node:url';

const ERROR = 1;
const HEADER_END = '\r\n\r\n';

/** Frame one JSON-RPC message the way LSP's stdio transport expects. */
function frame(message) {
  const body = JSON.stringify({ jsonrpc: '2.0', ...message });
  return `Content-Length: ${Buffer.byteLength(body)}${HEADER_END}${body}`;
}

/** Split every complete message off the front of `buffer`. */
function drain(buffer, onMessage) {
  for (;;) {
    const end = buffer.indexOf(HEADER_END);
    if (end < 0) return buffer;
    const length = Number(/Content-Length: (\d+)/i.exec(buffer.subarray(0, end).toString())[1]);
    const start = end + HEADER_END.length;
    if (buffer.length < start + length) return buffer;
    onMessage(JSON.parse(buffer.subarray(start, start + length).toString()));
    buffer = buffer.subarray(start + length);
  }
}

/** The editor's errors (severity 1, or unset, which LSP reads as an error). */
function errorsOf(diagnostics) {
  return diagnostics.filter((d) => (d.severity ?? ERROR) === ERROR).map((d) => `${d.range.start.line + 1}:${d.range.start.character}: ${d.message}`);
}

export class LspSession {
  constructor(compiler, root, diagnostics) {
    this.root = root;
    this.published = new Map();
    this.ended = false;
    this.lastPublish = Date.now();
    this.waiters = new Set();
    this.nextWakeMs = null;
    this.server = spawn(compiler, ['lsp'], { cwd: root, stdio: ['pipe', 'pipe', 'inherit'] });
    let buffer = Buffer.alloc(0);
    this.server.stdout.on('data', (chunk) => { buffer = drain(Buffer.concat([buffer, chunk]), (m) => this.receive(m)); });
    this.send({ id: 1, method: 'initialize', params: this.initializeParams(diagnostics) });
    this.send({ method: 'initialized', params: {} });
  }

  initializeParams(diagnostics) {
    const uri = pathToFileURL(this.root).href;
    return {
      processId: process.pid, rootUri: uri, workspaceFolders: [{ uri, name: 'repo' }],
      capabilities: { window: { workDoneProgress: true }, workspace: { configuration: true } },
      initializationOptions: { diagnostics, analysis: {} },
    };
  }

  send(message) { this.server.stdin.write(frame(message)); }

  receive(message) {
    if (message.method === 'textDocument/publishDiagnostics') {
      this.published.set(message.params.uri, errorsOf(message.params.diagnostics));
      this.lastPublish = Date.now();
    } else if (message.method === '$/progress' && message.params.value?.kind === 'end') {
      this.ended = true;
    }
    if (message.id !== undefined && message.method !== undefined) this.send({ id: message.id, result: null });
    for (const wake of this.waiters) wake();
  }

  /** Open one file as the editor does when a user clicks it. */
  open(file, text) {
    const languageId = file.endsWith('.ospml') ? 'osprey-ml' : 'osprey';
    this.send({ method: 'textDocument/didOpen', params: { textDocument: { uri: pathToFileURL(file).href, languageId, version: 1, text } } });
  }

  /** Resolve once `done()` holds, or reject when `seconds` pass first. */
  until(done, seconds) {
    if (done()) return Promise.resolve();
    return new Promise((resolve, reject) => {
      const deadline = Date.now() + seconds * 1000;
      let timer;
      const finish = (err) => { clearTimeout(timer); this.waiters.delete(check); err ? reject(err) : resolve(); };
      const check = () => {
        this.nextWakeMs = null;
        if (done()) return finish();
        const left = deadline - Date.now();
        if (left <= 0) return finish(new Error(`osprey lsp did not finish within ${seconds}s (${this.published.size} files published)`));
        clearTimeout(timer);
        timer = setTimeout(check, Math.min(left, this.nextWakeMs ?? left));
      };
      this.waiters.add(check);
      check();
    });
  }

  /** The sweep reported its end and nothing has been published for `seconds`. */
  settled(seconds) {
    if (!this.ended) return false;
    const waitMs = seconds * 1000 - (Date.now() - this.lastPublish);
    if (waitMs <= 0) return true;
    this.nextWakeMs = waitMs;
    return false;
  }

  close() { this.server.kill(); }
}
