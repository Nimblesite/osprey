// Shared executable lookup across PATH and standard package-manager folders
// ([EDITOR-PACKAGE-CLIENT-FOUND], #1027; [WINDOWS-GNU-TARGET], #168).
import * as fs from "fs";
import * as path from "path";
import { looksLikePath, shipwrightPlatform } from "./client-config";

export interface ExecutableLookupHost {
  env?: NodeJS.ProcessEnv;
  existsSync?: (filePath: string) => boolean;
  readFile?: (filePath: string) => string;
  platform?: NodeJS.Platform;
  arch?: string;
  installerDirs?: readonly string[];
}

export interface PackageClientResolution {
  readonly executable?: string;
  readonly searched: readonly string[];
}

export function findExecutableOnPath(
  command: string,
  env: NodeJS.ProcessEnv,
  existsSync: (filePath: string) => boolean,
  delimiter: string = path.delimiter,
  join: (...parts: string[]) => string = path.join,
): string | undefined {
  for (const dir of (env.PATH ?? env.Path ?? "").split(delimiter)) {
    if (!dir) continue;
    const candidate = join(dir, command);
    if (existsSync(candidate)) return candidate;
  }
  return undefined;
}

/** Scoop puts a launcher on PATH (`shims\\tool.exe`) beside a `.shim` file whose
 *  `path = "..."` line names the real binary. VS Code runs that binary directly (#168). [WINDOWS-GNU-TARGET] */
export function unshim(
  candidate: string,
  existsSync: (filePath: string) => boolean,
  readFile: (filePath: string) => string,
): string {
  const shim = candidate.replace(/\.exe$/i, ".shim");
  if (shim === candidate || !existsSync(shim)) return candidate;
  const target = /^\s*path\s*=\s*"?([^"\r\n]+?)"?\s*$/m.exec(readFile(shim))?.[1];
  return target && existsSync(target) ? target : candidate;
}

function defaultInstallerDirs(platform: NodeJS.Platform, env: NodeJS.ProcessEnv): string[] {
  if (platform === "darwin") return ["/opt/homebrew/bin", "/usr/local/bin"];
  if (platform === "linux") return ["/home/linuxbrew/.linuxbrew/bin", "/usr/local/bin"];
  if (platform !== "win32") return [];
  const scoop = [
    env.SCOOP ? path.win32.join(env.SCOOP, "shims") : undefined,
    env.USERPROFILE ? path.win32.join(env.USERPROFILE, "scoop", "shims") : undefined,
    env.SCOOP_GLOBAL ? path.win32.join(env.SCOOP_GLOBAL, "shims") : "C:\\ProgramData\\scoop\\shims",
  ];
  return [...new Set(scoop.filter((dir): dir is string => Boolean(dir)))];
}

function firstInstalled(
  name: string,
  dirs: readonly string[],
  join: (...parts: string[]) => string,
  existsSync: (filePath: string) => boolean,
  searched: string[],
): string | undefined {
  for (const dir of dirs) {
    const candidate = join(dir, name);
    searched.push(candidate);
    if (existsSync(candidate)) return candidate;
  }
  return undefined;
}

function lookupContext(host: ExecutableLookupHost) {
  const platform = host.platform ?? process.platform;
  const env = host.env ?? process.env;
  const existsSync = host.existsSync ?? fs.existsSync;
  const readFile = host.readFile ?? ((file: string) => fs.readFileSync(file, "utf8"));
  const delimiter = platform === "win32" ? ";" : ":";
  const join = platform === "win32" ? path.win32.join : path.posix.join;
  const dirs = host.installerDirs ?? defaultInstallerDirs(platform, env);
  return { platform, env, existsSync, readFile, delimiter, join, dirs };
}

function lookupCommand(
  name: string,
  ctx: ReturnType<typeof lookupContext>,
  searched: string[],
): PackageClientResolution {
  searched.push("PATH");
  const found =
    findExecutableOnPath(name, ctx.env, ctx.existsSync, ctx.delimiter, ctx.join) ??
    firstInstalled(name, ctx.dirs, ctx.join, ctx.existsSync, searched);
  return { executable: found ? unshim(found, ctx.existsSync, ctx.readFile) : undefined, searched };
}

/** Resolve `osprey-pkg`: setting, bundled binary, PATH, then Homebrew/Linuxbrew/Scoop ([EDITOR-PACKAGE-CLIENT-FOUND]). */
export function resolvePackageClient(
  options: { configured?: string; extensionPath?: string } = {},
  host: ExecutableLookupHost = {},
): PackageClientResolution {
  const ctx = lookupContext(host);
  const configured = options.configured?.trim();
  if (configured) {
    if (!looksLikePath(configured)) return lookupCommand(configured, ctx, []);
    const executable = ctx.existsSync(configured) ? unshim(configured, ctx.existsSync, ctx.readFile) : undefined;
    return { executable, searched: [configured] };
  }
  const name = ctx.platform === "win32" ? "osprey-pkg.exe" : "osprey-pkg";
  const bundled = options.extensionPath
    ? ctx.join(options.extensionPath, "bin", shipwrightPlatform(ctx.platform, host.arch), name)
    : undefined;
  if (bundled && ctx.existsSync(bundled)) return { executable: bundled, searched: [bundled] };
  return lookupCommand(name, ctx, bundled ? [bundled] : []);
}

/** Actionable message naming every place searched when `osprey-pkg` is missing (#1027). */
export function missingPackageClientMessage(
  executable: string,
  searched: readonly string[] = [],
): string {
  const places = searched.length ? ` Searched ${searched.join(", ")}.` : "";
  return `The Osprey package client \`${executable}\` was not found.${places} Install it with \`brew install nimblesite/tap/osprey-pkg\`, or set \`osprey.packages.frontendPath\`.`;
}
