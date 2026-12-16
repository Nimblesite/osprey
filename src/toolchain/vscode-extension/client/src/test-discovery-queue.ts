// The bounded, coalescing queue test discovery runs through ([TESTING-VSCODE]).

import * as os from "os";
import type * as vscode from "vscode";

/** Parallel `--list-tests` processes; discovery is a parse, so cores bound it. */
const DISCOVERY_WORKERS = Math.max(2, os.availableParallelism());

/**
 * Coalesced discovery: a file resolves at most once at a time, a change landing
 * mid-resolve queues exactly one more pass, and at most `workers` resolves run
 * together. `schedule` settles once the queue drains.
 */
export function makeDiscoveryQueue(
  refresh: (uri: vscode.Uri) => Promise<unknown>,
  workers: number = DISCOVERY_WORKERS,
): (uris: readonly vscode.Uri[]) => Promise<void> {
  const pending = new Map<string, vscode.Uri>();
  const running = new Set<string>();
  const drained: (() => void)[] = [];
  const pump = (): void => {
    for (const [key, uri] of pending) {
      if (running.size >= workers) {
        break;
      }
      if (!running.has(key)) {
        pending.delete(key);
        running.add(key);
        void refresh(uri)
          .catch(() => undefined)
          .finally(() => {
            running.delete(key);
            pump();
          });
      }
    }
    if (running.size === 0 && pending.size === 0) {
      for (const settle of drained.splice(0)) {
        settle();
      }
    }
  };
  return (uris) => {
    for (const uri of uris) {
      pending.set(uri.toString(), uri);
    }
    const done = new Promise<void>((settle) => drained.push(settle));
    pump();
    return done;
  };
}
