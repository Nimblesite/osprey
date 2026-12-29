// Real DAP launch and LSP/DAP separation [DEBUGGER-EDITOR-LAUNCH]
// [DEBUGGER-PROTOCOLS].
import {
  workspace,
  ExtensionContext,
  window,
  commands,
  debug,
  DebugAdapterExecutable,
  languages,
  type OutputChannel,
} from "vscode";
import * as fs from "fs";
import {
  CodeActionRequest,
  Executable,
  LanguageClient,
  LanguageClientOptions,
  RevealOutputChannelOn,
  ServerOptions,
  TransportKind,
} from "vscode-languageclient/node";
import { registerDebugLaunch } from "./debug-launch";
import { claimedSources, flavorSelectors } from "./flavor-documents";
import { registerOspreyDebugPanel } from "./debug-panel";
import { registerProfilerCommands } from "./profiler/profile-run";
import {
  registerProfiler,
  type OspreyProfiler,
} from "./profiler/profiler-host";
import { registerTestDocsCommand } from "./test-docs-panel";
import { registerOspreyTestExplorer } from "./test-explorer";
import { registerTestDebugProfile } from "./test-debug";
import { registerTestProfileProfile } from "./test-profile";
import { registerWarningFixes, warningFixMiddleware } from "./warning-fixes";

import {
  resolveServerCommand,
  makeClientFailureHandling,
  defaultOspreyDebugConfigForEditor,
  ospreyLanguageForFile,
} from "./client-config";
import {
  resolveLldbDapExecutable,
  missingLldbDapMessage,
} from "./debug-config";
import {
  compileCurrentFile,
  compileAndRunCurrentFile,
} from "./compile-commands";
import { registerNativeApplications } from "./native-apps";
import { registerPackageWorkspace } from "./package-workspace";
import { defaultFrontend, registerPackageCommands } from "./package-commands";
import { registerModuleExplorer } from "./module-explorer";
import { registerLocalRegistry } from "./local-registry";
import { huntCurrentFile } from "./hunt";

// @nimblesite/shipwright-vscode is ESM-only; this extension is CommonJS, so it
// is loaded via dynamic import() (never a static require) inside activate().

let client: LanguageClient;

/** What `activate` publishes: the shared profiler UI and the running language client. */
export interface OspreyExtensionApi {
  readonly profiler: OspreyProfiler;
  getLspClient(): LanguageClient | undefined;
}

export function activate(context: ExtensionContext): OspreyExtensionApi {
  console.log("Osprey extension is now active!");

  // Create output channel for diagnostics
  const outputChannel = window.createOutputChannel("Osprey Debug");
  outputChannel.appendLine("=== Osprey Extension Activation ===");

  // The shared live profiler ([PROF-VSCODE-SHARED]): the Processes panel,
  // live CPU sessions on running programs through `osprey lsp`, and the
  // debugger-variable bridge. Its client arrives once the server starts.
  const profiler = registerProfiler(context, outputChannel);
  const api: OspreyExtensionApi = { profiler, getLspClient: () => client };
  // CPU profiler ([PROF-VSCODE-FLAME]): the Profile Current File command, the
  // interactive flame-graph webview, and inline heat decorations. Registered
  // before the server-enabled gate — it only needs the compiler CLI — and
  // first, so the Test Explorer's Profile run profile can reuse its heat
  // manager ([TESTING-PROFILE]).
  const heat = registerProfilerCommands(context, () =>
    resolveServerCommand(context),
  );

  // Native Test Explorer integration ([TESTING-VSCODE]). Also before the gate:
  // test discovery/running only needs the compiler CLI, so it must keep
  // working even with the LSP disabled.
  const controller = registerOspreyTestExplorer(context, () =>
    resolveServerCommand(context),
  );
  // The Profile run profile runs a suite under the sampling profiler and opens
  // its flame graph + heat decorations ([TESTING-PROFILE]); the documentation
  // command opens a case's `///` block ([TESTING-DOC]).
  registerTestProfileProfile(
    controller,
    () => resolveServerCommand(context),
    () => heat,
  );
  // The Debug run profile runs a suite under the Osprey debug adapter, so
  // breakpoints inside a `test(...)` body are live and the Testing view offers
  // **Debug Test** ([TESTING-DEBUG-VSCODE]).
  registerTestDebugProfile(context, controller, () =>
    resolveServerCommand(context),
  );
  registerTestDocsCommand(context);
  // The package manager asks to start the bundled local registry when the
  // configured loopback registry does not answer ([PACKAGE-LOCAL-REGISTRY]).
  const localRegistry = registerLocalRegistry(context);
  registerPackageWorkspace(context, (folder) =>
    localRegistry.ensureRunning(folder),
  );
  registerPackageCommands(context);
  registerNativeApplications(context);
  registerModuleExplorer(
    context,
    () => resolveServerCommand(context),
    defaultFrontend(context.extensionPath),
  );
  registerWarningFixes(context, (params) =>
    client.sendRequest(CodeActionRequest.type, params),
  );

  // Check if Osprey server is enabled
  const config = workspace.getConfiguration("osprey");
  if (!config.get("server.enabled", true)) {
    outputChannel.appendLine("Language server is disabled in configuration");
    return api;
  }

  // Shipwright: verify the bundled osprey compiler matches the version this
  // extension expects before we launch it for diagnostics. On mismatch the
  // host surfaces a prompt-reinstall message (hosts.vscode.onMismatch).
  // [EDITOR-VERSIONING]. Best-effort: never block
  // activation on it.
  const manifestPath = context.asAbsolutePath("shipwright.json");
  if (fs.existsSync(manifestPath)) {
    // Adapter normalizing VS Code's Thenable-returning API to the Promise-typed
    // shape the library expects (VscodeApiLike).
    const vscodeApi = {
      workspace: {
        getConfiguration: (s?: string) => workspace.getConfiguration(s),
      },
      window: {
        showErrorMessage: (
          m: string,
          o: { modal: boolean },
          ...items: string[]
        ) => Promise.resolve(window.showErrorMessage(m, o, ...items)),
        showWarningMessage: (
          m: string,
          o: { modal: boolean },
          ...items: string[]
        ) => Promise.resolve(window.showWarningMessage(m, o, ...items)),
      },
    };
    void (async () => {
      try {
        const sw = await import("@nimblesite/shipwright-vscode");
        const r = await sw.activateShipwright(context, {
          vscode: vscodeApi,
          manifestPath,
          showMessages: true,
        });
        outputChannel.appendLine(
          `Shipwright activation: ok=${r.ok}, diagnostics=${r.diagnostics.length}`,
        );
      } catch (e) {
        outputChannel.appendLine(`Shipwright activation error: ${e}`);
      }
    })();
  }

  // The language server is the Rust `osprey lsp` subcommand (the osprey-lsp
  // crate, built on the published lspkit crates), spoken over stdio. Resolve
  // the binary: explicit user setting first, then the version-matched bundled
  // compiler, then `osprey` on PATH. [EDITOR-VSCODE], [LSP-TRANSPORT]
  const resolveServer = () =>
    resolveServerCommand(context, (m) => {
      outputChannel.appendLine(m);
      window.showWarningMessage(m);
    });
  const ospreyCommand = resolveServer();
  outputChannel.appendLine(`Language server command: ${ospreyCommand} lsp`);

  const serverExecutable: Executable = {
    command: ospreyCommand,
    args: ["lsp"],
    transport: TransportKind.stdio,
  };
  const serverOptions: ServerOptions = {
    run: serverExecutable,
    debug: serverExecutable,
  };

  // Closed workspace files are checked from disk; unsaved buffers take precedence.
  // Implements [LSP-DIAGNOSTICS-SCOPE], [LSP-ANALYSIS-SCOPE].
  const clientOptions: LanguageClientOptions = {
    initializationOptions: {
      diagnostics: config.get("diagnostics"),
      analysis: config.get("analysis"),
    },
    middleware: warningFixMiddleware,
    documentSelector: [
      { scheme: "file", language: "osprey" },
      { scheme: "untitled", language: "osprey" },
      { scheme: "file", language: "osprey-ml" },
      { scheme: "untitled", language: "osprey-ml" },
      // Files of the flavors that share an extension, by exact path;
      // the editor's own services keep serving them. [FLAVOR-TS-VERIFICATION]
      ...flavorSelectors(
        claimedSources(
          (workspace.workspaceFolders ?? []).map((folder) => folder.uri.fsPath),
        ),
      ),
    ],
    synchronize: {
      configurationSection: "osprey",
      fileEvents: [
        workspace.createFileSystemWatcher("**/*.osp{,ml}"),
        workspace.createFileSystemWatcher("**/osprey.toml"),
        workspace.createFileSystemWatcher("**/*.py"),
        workspace.createFileSystemWatcher("**/*.ts"),
        workspace.createFileSystemWatcher("**/*.dart"),
        workspace.createFileSystemWatcher("**/*.clj"),
      ],
    },
    outputChannelName: "Osprey Language Server",
    revealOutputChannelOn: RevealOutputChannelOn.Error,
    ...makeClientFailureHandling(
      (message) => outputChannel.appendLine(message),
      (message) => {
        window.showErrorMessage(message);
      },
    ),
  };

  // Create and start the language client
  client = new LanguageClient(
    "ospreyLanguageServer",
    "Osprey Language Server",
    serverOptions,
    clientOptions,
  );

  outputChannel.appendLine("Starting language client...");

  // Status bar reflects live server state and opens logs on click.
  const statusBar = window.createStatusBarItem();
  statusBar.text = "$(sync~spin) Osprey";
  statusBar.tooltip = "Starting Osprey Language Server…";
  const showLogCommand = "osprey.internal.showOutput";
  context.subscriptions.push(
    commands.registerCommand(showLogCommand, () => outputChannel.show(true)),
  );
  statusBar.command = showLogCommand;
  statusBar.show();
  context.subscriptions.push(statusBar);

  // Start the client and server
  client
    .start()
    .then(() => {
      outputChannel.appendLine(
        "SUCCESS: Osprey language server started successfully",
      );
      statusBar.text = "$(check) Osprey";
      statusBar.tooltip = "Osprey Language Server is running";
      profiler.setClient(client);
      console.log("Osprey language server started successfully");
    })
    .catch((error: any) => {
      const errorMsg = `Failed to start Osprey language server: ${error.message || error}`;
      outputChannel.appendLine(`ERROR: ${errorMsg}`);
      outputChannel.appendLine(
        `Error stack: ${error.stack || "No stack trace"}`,
      );
      statusBar.text = "$(error) Osprey";
      statusBar.tooltip =
        "Osprey Language Server failed to start — click to view output";
      console.error("Failed to start Osprey language server:", error);
      void window
        .showErrorMessage(errorMsg, "Open Output")
        .then((choice) => {
          if (choice === "Open Output") outputChannel.show(true);
        });
    });

  // Register debug adapter
  const provider = debug.registerDebugAdapterDescriptorFactory("osprey", {
    createDebugAdapterDescriptor(session: any) {
      const command = resolveLldbDapExecutable(session?.configuration);
      if (!command) {
        const message = missingLldbDapMessage(session?.configuration);
        outputChannel.appendLine(message);
        void window.showErrorMessage(message);
        return undefined;
      }
      return new DebugAdapterExecutable(command);
    },
  });

  context.subscriptions.push(provider);

  // Register the Osprey Debug panel (call stack, locals, program details, and
  // the reserved CPU/memory profiling surfaces). It tracks the live session and
  // refreshes on every stop.
  registerOspreyDebugPanel(context);

  registerDebugLaunch(
    context,
    () => resolveServerCommand(context),
    outputChannel,
  );

  // Auto-detect and force language association for .osp and .ospml files. The
  // ML layout flavor (.ospml) binds to "osprey-ml"; the brace flavor (.osp) to
  // "osprey". ".ospml" must be tested before ".osp" because the former also
  // ends with "osp".
  workspace.onDidOpenTextDocument((document) => {
    outputChannel.appendLine(`📁 Document opened: ${document.fileName}`);
    const target = ospreyLanguageForFile(document.fileName);
    if (target && document.languageId !== target) {
      outputChannel.appendLine(
        `🔧 Forcing language association for ${document.fileName} (was: ${document.languageId})`,
      );
      // Use the proper API to set language
      languages.setTextDocumentLanguage(document, target).then(
        () => {
          outputChannel.appendLine(
            `✅ Successfully set language to ${target} for ${document.fileName}`,
          );
        },
        (error: any) => {
          outputChannel.appendLine(`❌ Failed to set language: ${error}`);
        },
      );
    }
  });

  // Check already open documents
  workspace.textDocuments.forEach((document) => {
    const target = ospreyLanguageForFile(document.fileName);
    if (target && document.languageId !== target) {
      outputChannel.appendLine(
        `🔧 Forcing language association for already open file: ${document.fileName}`,
      );
      languages.setTextDocumentLanguage(document, target);
    }
  });

  // Register commands
  const huntDiagnostics = languages.createDiagnosticCollection("osprey-hunt");
  context.subscriptions.push(huntDiagnostics);
  context.subscriptions.push(
    commands.registerCommand("osprey.compile", () => {
      compileCurrentFile(resolveServerCommand(context));
    }),
    commands.registerCommand("osprey.run", () => {
      compileAndRunCurrentFile(resolveServerCommand(context));
    }),
    commands.registerCommand("osprey.hunt", () => {
      huntCurrentFile(resolveServerCommand(context), huntDiagnostics);
    }),
    commands.registerCommand("osprey.debug", () => {
      void debugCurrentFile(outputChannel);
    }),
    commands.registerCommand("osprey.setLanguage", () => {
      const activeEditor = window.activeTextEditor;
      if (activeEditor) {
        const target =
          ospreyLanguageForFile(activeEditor.document.fileName) ?? "osprey";
        languages.setTextDocumentLanguage(activeEditor.document, target);
        window.showInformationMessage(
          target === "osprey-ml"
            ? "Set language to Osprey ML"
            : "Set language to Osprey",
        );
      }
    }),
    workspace.onDidChangeConfiguration((event: any) => {
      if (
        event.affectsConfiguration("osprey.server") ||
        event.affectsConfiguration("osprey.analysis")
      ) {
        // A running server must never outlive the compiler it was chosen from.
        serverExecutable.command = resolveServer();
        outputChannel.appendLine(
          `Language server command: ${serverExecutable.command} lsp`,
        );
        client.restart().catch((error: unknown) => {
          outputChannel.appendLine(`Language server restart failed: ${error}`);
        });
      } else if (event.affectsConfiguration("osprey.diagnostics")) {
        outputChannel.appendLine("Diagnostic settings applied live.");
      }
    }),
  );
  return api;
}

async function debugCurrentFile(outputChannel: OutputChannel) {
  const config = defaultOspreyDebugConfigForEditor(window.activeTextEditor);
  if (!config.program) {
    window.showErrorMessage("Open a .osp or .ospml file to debug.");
    return;
  }
  if (!(await debug.startDebugging(undefined, config))) {
    void window
      .showErrorMessage(
        `Osprey could not start debugging ${config.program}. The Osprey Debug output says why.`,
        "Show Output",
      )
      .then((choice) => {
        if (choice === "Show Output") outputChannel.show(true);
      });
  }
}

export function deactivate(): Promise<void> | undefined {
  // A server that never started, or whose restart failed, has nothing to stop.
  if (!client?.needsStop()) {
    return undefined;
  }
  return client.stop();
}
