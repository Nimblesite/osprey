// Implements [EDITOR-VSIX-WORKBENCH]: opens the Osprey Native applications bundled beside the
// compiler. Each application ships its own host manifest; nothing here names one. The host grants
// only the [UI-EFFECTS] capabilities the manifest lists, over the application's own assets, its own
// store and the one document it was launched to open.
import * as fs from "node:fs";
import * as os from "node:os";
import * as path from "node:path";
import { Uri, window, type ExtensionContext } from "vscode";
import { shipwrightPlatform } from "./client-config";
import { createLocalExecutor } from "./osprey-ui/local-capabilities";
import type { DocumentDialogs } from "./osprey-ui/document-capabilities";
import {
  nativeContext,
  registerNativePanel,
  type NativeApplication,
} from "./osprey-ui/panel";

const MANIFEST = "vscode-host.json";

interface HostManifest {
  readonly key: string;
  readonly command: string;
  readonly view: string;
  readonly title: string;
  readonly loading: string;
  readonly artifact: string;
  readonly assets: string;
  readonly stylesheet?: string;
  readonly symbols?: string;
  readonly icon?: string;
  readonly capabilities: readonly string[];
  readonly opens?: { readonly argument: string };
}

/** A bundled file name: one path segment, so a manifest never reaches outside its own folder. */
function segment(value: unknown, field: string): string {
  if (typeof value !== "string" || !/^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(value))
    throw new Error(`Host manifest field ${field} is not a file name`);
  return value;
}

function text(value: unknown, field: string): string {
  if (typeof value !== "string" || value === "")
    throw new Error(`Host manifest field ${field} is missing`);
  return value;
}

const optional = (value: unknown, field: string): string | undefined =>
  value === undefined ? undefined : segment(value, field);

/** Read one application's host manifest, refusing anything malformed. */
export function readHostManifest(folder: string): HostManifest {
  const raw = JSON.parse(
    fs.readFileSync(path.join(folder, MANIFEST), "utf8"),
  ) as Record<string, unknown>;
  const capabilities = raw.capabilities;
  if (
    !Array.isArray(capabilities) ||
    !capabilities.every((item) => typeof item === "string")
  )
    throw new Error("Host manifest field capabilities is not a list of names");
  const opens = raw.opens as Record<string, unknown> | undefined;
  return {
    key: segment(raw.key, "key"),
    command: text(raw.command, "command"),
    view: text(raw.view, "view"),
    title: text(raw.title, "title"),
    loading: text(raw.loading, "loading"),
    artifact: segment(raw.artifact, "artifact"),
    assets: segment(raw.assets, "assets"),
    stylesheet: optional(raw.stylesheet, "stylesheet"),
    symbols: optional(raw.symbols, "symbols"),
    icon: optional(raw.icon, "icon"),
    capabilities,
    ...(opens
      ? { opens: { argument: text(opens.argument, "opens.argument") } }
      : {}),
  };
}

function chosen(uri: Uri | undefined): string | undefined {
  if (uri && uri.scheme !== "file")
    throw new Error(`Unsupported document scheme: ${uri.scheme}`);
  return uri?.fsPath;
}

function dialogs(): DocumentDialogs {
  return {
    open: async (types) =>
      chosen(
        (
          await window.showOpenDialog({
            canSelectFiles: true,
            canSelectFolders: false,
            canSelectMany: false,
            ...(types.length ? { filters: { Documents: [...types] } } : {}),
          })
        )?.[0],
      ),
    save: async (name) =>
      chosen(
        await window.showSaveDialog({
          defaultUri: Uri.file(path.join(os.homedir(), name)),
        }),
      ),
  };
}

function application(
  context: ExtensionContext,
  folder: string,
  manifest: HostManifest,
  resource?: Uri,
): NativeApplication {
  const assets = path.join(folder, manifest.assets);
  const document = manifest.opens ? chosen(resource) : undefined;
  const launch =
    document === undefined || manifest.opens === undefined
      ? []
      : [manifest.opens.argument, document];
  return {
    key: JSON.stringify([manifest.key, ...launch]),
    artifact: path.join(folder, manifest.artifact),
    assets,
    context: nativeContext(launch),
    execute: createLocalExecutor({
      assetRoot: assets,
      dialogs: dialogs(),
      granted: manifest.capabilities,
      documents: document === undefined ? [] : [document],
      storeRoot: path.join(context.globalStorageUri.fsPath, manifest.key),
    }),
    ...(manifest.stylesheet ? { stylesheet: manifest.stylesheet } : {}),
    ...(manifest.symbols ? { symbols: manifest.symbols } : {}),
    ...(manifest.icon ? { icon: manifest.icon } : {}),
  };
}

/** The folders of the applications bundled for this platform, each holding a host manifest. */
export function bundledApplications(extensionPath: string): string[] {
  const root = path.join(extensionPath, "bin", shipwrightPlatform(), "apps");
  if (!fs.existsSync(root)) return [];
  return fs
    .readdirSync(root)
    .map((name) => path.join(root, name))
    .filter((folder) => fs.existsSync(path.join(folder, MANIFEST)));
}

/** Register every bundled application's command through the shared native panel host. */
export function registerNativeApplications(context: ExtensionContext): void {
  for (const folder of bundledApplications(context.extensionPath)) {
    const manifest = readHostManifest(folder);
    registerNativePanel(context, {
      command: manifest.command,
      view: manifest.view,
      title: manifest.title,
      loading: manifest.loading,
      prepare: async (resource) =>
        application(context, folder, manifest, resource),
    });
  }
}
