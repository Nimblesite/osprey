// The Module Explorer's hovers: a code element shows the editor's own hover at its name (#600).
import * as fs from "fs";
import { commands, Position, Uri, workspace } from "vscode";
import type { Hover } from "vscode";
import type { ModuleNode } from "./module-explorer";

const HOVER_SEPARATOR = "\n\n---\n\n";
const SYMBOL_ICON = "symbol-";
/** A code element (namespace, module or member) leaves its tooltip undefined, as VS Code resolves only that, for the editor's hover. */
export const hoversInEditor = (node: ModuleNode) =>
  node.icon?.startsWith(SYMBOL_ICON) === true && node.location !== undefined;

/** Every hover's text: a string part as itself, a Markdown part by its value, separated by rules. */
function hoverText(hovers: readonly Hover[]): string {
  return hovers
    .flatMap((hover) => hover.contents)
    .map((part) => (typeof part === "string" ? part : part.value))
    .join(HOVER_SEPARATOR);
}

/** The column of `label` on `line` at or after `from`; undefined when it is not there. */
function labelColumn(
  line: string,
  label: string,
  from: number,
): number | undefined {
  const column = line.indexOf(label, from);
  return column < 0 ? undefined : column;
}

/** The editor's own hover at a node's name in its file; undefined when the name or any hover is missing. */
export async function editorHover(
  node: ModuleNode,
): Promise<string | undefined> {
  const location = node.location;
  if (!location) return undefined;
  const document = await workspace.openTextDocument(Uri.file(location.file));
  const line = location.line - 1;
  if (line < 0 || line >= document.lineCount) return undefined;
  const column = labelColumn(
    document.lineAt(line).text,
    node.label,
    location.column,
  );
  if (column === undefined) return undefined;
  const hovers = await commands.executeCommand<Hover[]>(
    "vscode.executeHoverProvider",
    document.uri,
    new Position(line, column),
  );
  return hovers.length ? hoverText(hovers) : undefined;
}

/** How long a row waits for the editor's hover before showing its own kind and name (#600). */
export const HOVER_LIMIT_MS = 300;

/** `work`'s answer, or `undefined` once `limit` milliseconds pass first. */
export function within<T>(
  work: Promise<T | undefined>,
  limit: number,
): Promise<T | undefined> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = new Promise<undefined>((resolve) => {
    timer = setTimeout(() => resolve(undefined), limit);
  });
  return Promise.race([work, late]).finally(() => clearTimeout(timer));
}

/** A hover is reused while its file is unchanged: the row's id and the file's modification time. */
export function hoverKey(node: ModuleNode): string {
  const file = node.location?.file ?? "";
  try {
    return `${node.id}\n${fs.statSync(file).mtimeMs}`;
  } catch {
    return `${node.id}\n`;
  }
}
