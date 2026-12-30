// DAP session stop and breakpoint-verification tracker shared by dap-harness.ts.
import * as vscode from "vscode";

const RESUME_REQUESTS = new Set([
  "continue",
  "next",
  "stepIn",
  "stepOut",
  "stepBack",
  "reverseContinue",
  "goto",
  "restartFrame",
]);
const RUNNING_EVENTS = new Set(["continued", "exited", "terminated"]);

interface DapRequestMessage {
  seq?: number;
  command?: string;
  arguments?: { source?: { path?: string }; breakpoints?: { line: number }[] };
}

interface DapBreakpointInfo {
  verified?: boolean;
  line?: number;
  source?: { path?: string };
}

interface DapOutboundMessage {
  type?: string;
  event?: string;
  command?: string;
  request_seq?: number;
  success?: boolean;
  body?: {
    threadId?: number;
    reason?: string;
    breakpoints?: DapBreakpointInfo[];
    breakpoint?: DapBreakpointInfo;
  };
}

export interface StopRecord {
  threadId?: number;
  reason?: string;
}

const stops = new Map<string, StopRecord>();
const pendingSetBreakpoints = new Map<
  string,
  Map<number, { path: string; lines: number[] }>
>();
const verifiedBreakpoints = new Map<string, Set<string>>();
const liveSessions = new Set<string>();

export const normDebugPath = (filePath: string): string =>
  filePath.replace(/\\/g, "/").toLowerCase();

const bpKey = (filePath: string, line: number): string =>
  `${normDebugPath(filePath)}:${line}`;

function recordVerified(
  sessionId: string,
  filePath: string,
  line: number,
): void {
  let set = verifiedBreakpoints.get(sessionId);
  if (!set) {
    set = new Set();
    verifiedBreakpoints.set(sessionId, set);
  }
  set.add(bpKey(filePath, line));
}

function recordSetBreakpointsResponse(
  sessionId: string,
  message: DapOutboundMessage,
): void {
  const pending =
    typeof message.request_seq === "number"
      ? pendingSetBreakpoints.get(sessionId)?.get(message.request_seq)
      : undefined;
  if (typeof message.request_seq === "number") {
    pendingSetBreakpoints.get(sessionId)?.delete(message.request_seq);
  }
  (message.body?.breakpoints ?? []).forEach((bp, idx) => {
    const filePath = bp.source?.path ?? pending?.path;
    if (!bp.verified || !filePath) {
      return;
    }
    if (typeof bp.line === "number") {
      recordVerified(sessionId, filePath, bp.line);
    }
    const requested = pending?.lines[idx];
    if (typeof requested === "number") {
      recordVerified(sessionId, filePath, requested);
    }
  });
}

function trackSession(
  session: vscode.DebugSession,
): vscode.DebugAdapterTracker {
  liveSessions.add(session.id);
  return {
    onWillReceiveMessage: (message: DapRequestMessage) => {
      if (RESUME_REQUESTS.has(message.command ?? "")) {
        stops.delete(session.id);
      }
      if (
        message.command === "setBreakpoints" &&
        typeof message.seq === "number" &&
        message.arguments?.source?.path
      ) {
        let map = pendingSetBreakpoints.get(session.id);
        if (!map) {
          map = new Map();
          pendingSetBreakpoints.set(session.id, map);
        }
        map.set(message.seq, {
          path: message.arguments.source.path,
          lines: (message.arguments.breakpoints ?? []).map((bp) => bp.line),
        });
      }
    },
    onDidSendMessage: (message: DapOutboundMessage) => {
      if (
        message.type === "response" &&
        message.command === "setBreakpoints" &&
        message.success
      ) {
        recordSetBreakpointsResponse(session.id, message);
        return;
      }
      if (message.type !== "event") {
        return;
      }
      if (message.event === "stopped") {
        stops.set(session.id, {
          threadId: message.body?.threadId,
          reason: message.body?.reason,
        });
      } else if (RUNNING_EVENTS.has(message.event ?? "")) {
        stops.delete(session.id);
      } else if (message.event === "breakpoint") {
        const bp = message.body?.breakpoint;
        if (bp?.verified && bp.source?.path && typeof bp.line === "number") {
          recordVerified(session.id, bp.source.path, bp.line);
        }
      }
    },
    onWillStopSession: () => {
      liveSessions.delete(session.id);
      stops.delete(session.id);
      pendingSetBreakpoints.delete(session.id);
      verifiedBreakpoints.delete(session.id);
    },
  };
}

// Registered at load time before any test starts a session.
vscode.debug.registerDebugAdapterTrackerFactory("*", {
  createDebugAdapterTracker: trackSession,
});
vscode.debug.onDidTerminateDebugSession((session) => {
  liveSessions.delete(session.id);
  stops.delete(session.id);
  pendingSetBreakpoints.delete(session.id);
  verifiedBreakpoints.delete(session.id);
});

export function isSessionLive(sessionId: string): boolean {
  return liveSessions.has(sessionId);
}

export function lastStop(sessionId: string): StopRecord | undefined {
  return stops.get(sessionId);
}

export function isBreakpointVerified(
  sessionId: string,
  filePath: string,
  line: number,
): boolean {
  return (
    verifiedBreakpoints.get(sessionId)?.has(bpKey(filePath, line)) ?? false
  );
}
