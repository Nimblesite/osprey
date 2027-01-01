import * as path from "path";
import * as fs from "fs";
import { workspace, ExtensionContext } from "vscode";
import {
  CloseAction,
  ErrorAction,
  Executable,
  LanguageClientOptions,
  TransportKind,
} from "vscode-languageclient/node";

// shipwrightPlatform maps the Node platform/arch to the Shipwright platform id
// (e.g. darwin-arm64, win32-x64) used in the bundled binary path. Both inputs
// are parameters rather than direct `process` reads so every arm of the mapping
// is reachable from a unit test: a VSIX is staged for platforms CI never runs
// on, and a mapping that is only ever exercised for the host's own triple is
// the half of this function most likely to be wrong.
export function shipwrightPlatform(
  platform: NodeJS.Platform = process.platform,
  arch: string = process.arch,
): string {
  const cpu = arch === "arm64" ? "arm64" : "x64";
  const os =
    platform === "win32" ? "win32" : platform === "darwin" ? "darwin" : "linux";
  return `${os}-${cpu}`;
}

// resolveBundledCompiler returns the absolute path to the version-matched
// osprey binary bundled in this VSIX for the current platform, or undefined
// when running unbundled (e.g. a local dev install). The release pipeline
// stages it at bin/<platform>/osprey[.exe]. [EDITOR-VERSIONING] Exported so
// both the bundled-present and unbundled branches can be unit tested.
export function resolveBundledCompiler(
  context: ExtensionContext,
): string | undefined {
  const exe = process.platform === "win32" ? ".exe" : "";
  const bundled = context.asAbsolutePath(
    path.join("bin", shipwrightPlatform(), `osprey${exe}`),
  );
  return fs.existsSync(bundled) ? bundled : undefined;
}

/** The version of an extension built in a checkout; a release stamps its own. */
const DEVELOPMENT_VERSION = "0.0.0-dev";

const modifiedAt = (file: string | undefined): number =>
  (file && fs.statSync(file, { throwIfNoEntry: false })?.mtimeMs) || 0;

// newerCheckoutCompiler returns the newest compiler that `make build` wrote in
// an open Osprey checkout, when it is newer than `bundled` or nothing is
// bundled: rebuilding the compiler does
// not restage the extension, and the old server reports the old rules. Only for
// an extension built in a checkout: a released one runs the compiler it was
// matched with. [EDITOR-VERSIONING-CHECKOUT]
export function newerCheckoutCompiler(
  context: ExtensionContext,
  bundled: string | undefined,
  folders: readonly string[],
): string | undefined {
  if (context.extension?.packageJSON?.version !== DEVELOPMENT_VERSION) {
    return undefined;
  }
  const exe = process.platform === "win32" ? ".exe" : "";
  return folders
    .filter((folder) =>
      fs.existsSync(path.join(folder, "src/toolchain/crates/osprey-cli")),
    )
    .map((folder) => path.join(folder, "target", "release", `osprey${exe}`))
    .filter((built) => modifiedAt(built) > modifiedAt(bundled))
    .reduce<string | undefined>(
      (newest, built) =>
        modifiedAt(built) > modifiedAt(newest) ? built : newest,
      undefined,
    );
}

// extensionCompiler is the compiler used when no setting names one: the bundled
// one or a newer one of this checkout, then a plain `osprey` on PATH.
function extensionCompiler(context: ExtensionContext): string {
  const bundled = resolveBundledCompiler(context);
  const folders = workspace.isTrusted ? (workspace.workspaceFolders ?? []) : [];
  const open = folders.map((folder) => folder.uri.fsPath);
  return newerCheckoutCompiler(context, bundled, open) ?? bundled ?? "osprey";
}

// looksLikePath reports whether a configured compiler value is a filesystem
// path (absolute or relative) rather than a bare command name resolved on PATH.
// Only path-like values are existence-checked; a bare `osprey` is left for the
// OS to resolve at spawn time.
export function looksLikePath(value: string): boolean {
  return value.includes("/") || value.includes("\\");
}

// inWorkspace anchors a relative path-like compiler setting at the first
// workspace folder, so a repository can pin the compiler it builds in its
// checked-in .vscode/settings.json (e.g. `target/release/osprey`) instead of
// the extension's bundled release, which predates the branch's language
// changes (#570). Bare names and absolute paths pass through. [EDITOR-VERSIONING]
export function inWorkspace(value: string): string {
  const root = workspace.workspaceFolders?.[0]?.uri.fsPath;
  return root && looksLikePath(value) && !path.isAbsolute(value)
    ? path.join(root, value)
    : value;
}

// serverExecutable starts the language server over stdio. macOS keeps the pages
// a program frees, so a server that had checked a large workspace held 3 GB
// with 0.5 GB in use; this setting of its allocator hands them back (#1030).
// vscode-languageclient passes Executable.options.env straight to child_process.spawn
// without merging process.env, so spread `env` to preserve PATH, HOME, and TMPDIR.
// [LSP-MEMORY-RETENTION], [LSP-TRANSPORT]
export function serverExecutable(
  command: string,
  platform: NodeJS.Platform = process.platform,
  env: NodeJS.ProcessEnv = process.env,
): Executable {
  const server = { command, args: ["lsp"], transport: TransportKind.stdio };
  const options = { env: { ...env, MallocSpaceEfficient: "1" } };
  return platform === "darwin" ? { ...server, options } : server;
}

// resolveServerCommand picks the osprey binary that backs the language server:
// an explicit user setting, then the version-matched bundled compiler (in a
// checkout, a newer one built there), then a plain `osprey` on PATH. The server is launched as `<command> lsp` over stdio.
// A configured path that points at a MISSING file would make the language
// client fail to spawn (ENOENT) and silently kill every feature — hover,
// diagnostics, go-to-definition. Rather than die, fall back to the bundled/PATH
// compiler and warn. `warn` is injectable so the fallback branch is unit
// testable; it defaults to a no-op. Exported so each branch is unit tested
// independently of a single live activation. [EDITOR-VSCODE],
// [EDITOR-VERSIONING]
export function resolveServerCommand(
  context: ExtensionContext,
  warn: (message: string) => void = () => undefined,
): string {
  const config = workspace.getConfiguration("osprey");
  const userPath = inWorkspace(
    config.get<string>("server.compilerPath") ||
      config.get<string>("server.path") ||
      "",
  );
  if (userPath) {
    if (looksLikePath(userPath) && !fs.existsSync(userPath)) {
      const fallback = extensionCompiler(context);
      warn(
        `osprey.server.compilerPath "${userPath}" does not exist; ` +
          `falling back to "${fallback}". Correct the path in Settings, or clear it to use the compiler that comes with the extension.`,
      );
      return fallback;
    }
    return userPath;
  }
  return extensionCompiler(context);
}

// makeClientFailureHandling builds the language client's failure callbacks: the
// one-shot initialization-failed handler and the runtime error/closed handlers
// that keep the server alive (Continue) or restart it (Restart). These fire only
// on real LSP transport failures, which an integration test cannot reliably
// induce — so they are extracted here and the side effects (`log`, `showError`)
// are injected, letting each callback be unit-tested directly. Behaviour is
// identical to the previous inline handlers.
export function makeClientFailureHandling(
  log: (message: string) => void,
  showError: (message: string) => void,
): Pick<LanguageClientOptions, "initializationFailedHandler" | "errorHandler"> {
  return {
    initializationFailedHandler: (error) => {
      log(`Initialization failed: ${error}`);
      showError(`Osprey language server initialization failed: ${error}`);
      return false;
    },
    errorHandler: {
      error: (error, message, count) => {
        log(
          `Language server error: ${error}, message: ${message}, count: ${count}`,
        );
        return { action: ErrorAction.Continue };
      },
      closed: () => {
        log("Language server connection closed; restarting");
        return { action: CloseAction.Restart };
      },
    },
  };
}

// A minimal stand-in for the active editor the debug provider reads — just the
// document fields the synthesis needs.
export interface ActiveEditorLike {
  document: { languageId: string; fileName: string };
}

// Osprey ships two surface flavors that share one compiler, language server,
// and debug pipeline: the brace flavor (.osp, languageId "osprey") and the ML
// layout flavor (.ospml, languageId "osprey-ml"). The CLI selects the flavor
// from the file extension, so every editor-side filter must accept BOTH — never
// hard-filter to ".osp"/"osprey" alone or ML files silently lose their UX.
const OSPREY_LANGUAGE_IDS = ["osprey", "osprey-ml"];
const OSPREY_FILE_EXTENSIONS = [".osp", ".ospml"];

export function isOspreyFile(fileName: string): boolean {
  return OSPREY_FILE_EXTENSIONS.some((ext) => fileName.endsWith(ext));
}

function isOspreyLanguageId(languageId: string): boolean {
  return OSPREY_LANGUAGE_IDS.includes(languageId);
}

// ospreyLanguageForFile maps an Osprey source file to its VS Code language id —
// the ML layout flavor (.ospml) to "osprey-ml", the brace flavor (.osp) to
// "osprey" — or undefined for a non-Osprey file. ".ospml" is checked first
// because it also ends with "osp". Exported so the mapping is unit-testable.
export function ospreyLanguageForFile(fileName: string): string | undefined {
  if (fileName.endsWith(".ospml")) {
    return "osprey-ml";
  }
  if (fileName.endsWith(".osp")) {
    return "osprey";
  }
  return undefined;
}

function isOspreyDocument(document: ActiveEditorLike["document"]): boolean {
  return (
    isOspreyLanguageId(document.languageId) || isOspreyFile(document.fileName)
  );
}

// applyDefaultOspreyDebugConfig fills an otherwise-empty launch config from the
// active osprey editor, so pressing Run with no `.vscode/launch.json` still
// works ([EDITOR-VSCODE]). It mutates and returns `config`: synthesis happens
// only when type/request/name are all absent AND an osprey document is focused;
// any already-populated config is returned untouched. Pure (no VS Code globals)
// so the debug provider's branches are unit-testable without a debug session.
export function applyDefaultOspreyDebugConfig(
  config: any,
  activeEditor: ActiveEditorLike | undefined,
): any {
  if (!config.type && !config.request && !config.name) {
    if (activeEditor && isOspreyDocument(activeEditor.document)) {
      config.type = "osprey";
      config.name = "Debug Osprey File";
      config.request = "launch";
      config.program = activeEditor.document.fileName;
      config.cwd = path.dirname(activeEditor.document.fileName);
    }
  }
  return config;
}

export function defaultOspreyDebugConfigForEditor(
  activeEditor: ActiveEditorLike | undefined,
): any {
  return applyDefaultOspreyDebugConfig({}, activeEditor);
}

export function defaultDebugOutputPath(program: string): string {
  const exe = process.platform === "win32" ? ".exe" : "";
  return path.join(
    path.dirname(program),
    ".osprey-debug",
    `${path.basename(program, path.extname(program))}${exe}`,
  );
}

/** The nearest folder at or above `file`'s folder that holds an `osprey.toml`. */
export function enclosingProject(file: string): string | undefined {
  for (let dir = path.dirname(file); ; dir = path.dirname(dir)) {
    if (fs.existsSync(path.join(dir, "osprey.toml"))) return dir;
    if (path.dirname(dir) === dir) return undefined;
  }
}
