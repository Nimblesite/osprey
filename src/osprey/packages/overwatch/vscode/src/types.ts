import { execFile } from "node:child_process";
import * as fs from "node:fs";
import * as path from "node:path";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);

export interface OverwatchNeighbor {
  readonly testId: string;
  readonly testPath: string;
  readonly testSymbol: string;
  readonly testStartLine: number;
  readonly testEndLine: number;
  readonly cosine: number;
  readonly literalOverlap: number;
  readonly score: number;
  readonly sharedLiterals: readonly string[];
}

export interface OverwatchFinding {
  readonly severity: "Overfitted" | "Suspect" | "NeedsReview" | string;
  readonly code: {
    readonly id: string;
    readonly path: string;
    readonly symbol: string;
    readonly language: string;
    readonly startLine: number;
    readonly endLine: number;
    readonly contentHash: string;
  };
  readonly topScore: number;
  readonly topCosine: number;
  readonly topLiteralOverlap: number;
  readonly hypothesis: string;
  readonly detectedBy?: string;
  readonly kernelStatus?: string;
  readonly kernelWitness?: string;
  readonly kernelFixtures?: number;
  readonly verdict: { readonly kind: string; readonly reason?: string };
  readonly neighbors: readonly OverwatchNeighbor[];
}

export interface OverwatchReport {
  readonly root: string;
  readonly analysisMode?: string;
  readonly embeddingProvider: string;
  readonly embeddingModel: string;
  readonly stats: {
    readonly filesScanned: number;
    readonly filesReparsed?: number;
    readonly codeUnits: number;
    readonly testUnits: number;
    readonly added: number;
    readonly updated: number;
    readonly evicted: number;
    readonly unchanged: number;
    readonly salsaRevision?: number;
    readonly salsaEarlyCutoffs?: number;
    readonly salsaMemoHits?: number;
    readonly freshJudgeCalls: number;
    readonly cachedJudgeCalls: number;
  };
  readonly findings: readonly OverwatchFinding[];
}

export interface OverwatchSettings {
  readonly binaryPath: string;
  readonly analysisMode?: string;
  readonly provider: string;
  readonly model: string;
  readonly embeddingUrl: string;
  readonly apiKeyEnv: string;
  readonly highThreshold: number;
  readonly reviewThreshold: number;
  readonly judgeMode: string;
  readonly lspEnabled: boolean;
}

export function resolveBinary(extensionPath: string, configuredPath: string): string {
  if (configuredPath.trim() !== "" && fs.existsSync(configuredPath.trim())) {
    return configuredPath.trim();
  }
  const bundled = path.join(extensionPath, "bin", process.platform === "win32" ? "overwatch.exe" : "overwatch");
  if (fs.existsSync(bundled)) return bundled;
  return "overwatch";
}

export function buildCliArgs(root: string, settings: OverwatchSettings, changedFile?: string): string[] {
  const args = [
    "scan",
    root,
    "--format",
    "json",
    "--mode",
    settings.analysisMode || "both",
    "--provider",
    settings.provider,
    "--model",
    settings.model,
    "--threshold",
    String(settings.highThreshold),
    "--review",
    String(settings.reviewThreshold),
    "--judge",
    settings.judgeMode,
  ];
  if (changedFile && changedFile.trim() !== "") {
    args.push("--changed", changedFile.trim());
  }
  if (settings.embeddingUrl.trim() !== "") {
    args.push("--embedding-url", settings.embeddingUrl.trim());
  }
  if (settings.apiKeyEnv.trim() !== "") {
    args.push("--api-key-env", settings.apiKeyEnv.trim());
  }
  return args;
}

export async function runOverwatchScan(
  binary: string,
  root: string,
  settings: OverwatchSettings,
  changedFile?: string,
): Promise<{ report: OverwatchReport; rawJson: string }> {
  const args = buildCliArgs(root, settings, changedFile);
  const { stdout } = await execFileAsync(binary, args, {
    maxBuffer: 8 * 1024 * 1024,
    timeout: 60_000,
    env: process.env,
  });
  const trimmed = stdout.trim();
  const report = JSON.parse(trimmed) as OverwatchReport;
  return { report, rawJson: trimmed };
}

export function buildAntiOverfitBrief(finding: OverwatchFinding): string {
  const top = finding.neighbors[0];
  const testLine = top
    ? `${top.testPath}::${top.testSymbol}:${top.testStartLine} (score=${top.score.toFixed(3)}, cosine=${top.cosine.toFixed(3)})`
    : "(none)";
  const lits = top?.sharedLiterals?.length ? `\nShared Fixture Literals: ${top.sharedLiterals.join(", ")}` : "";
  return [
    "Overwatch Overfitting Candidate",
    `Code: ${finding.code.path}::${finding.code.symbol}:${finding.code.startLine}-${finding.code.endLine}`,
    `Severity: ${finding.severity} (score ${finding.topScore.toFixed(3)})`,
    `Closest Mirrored Test: ${testLine}${lits}`,
    `Hypothesis: ${finding.hypothesis}`,
    "Next Step: Apply the anti-overfit workflow — add adversarial input permutations until tests fail from overfitting, commit failing tests first, then implement a principled general fix.",
  ].join("\n");
}
