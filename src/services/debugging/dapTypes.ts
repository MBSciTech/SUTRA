export interface DapAdapterUserConfig {
  enabled: boolean;
  command: string | null;
  args: string[] | null;
}

export interface DapAdapterDiscoveryInfo {
  id: string;
  displayName: string;
  languages: string[];
  enabled: boolean;
  available: boolean;
  resolvedExecutable: string | null;
  command: string;
  args: string[];
  installHint: string;
}

export interface DapBreakpointSpec {
  line: number;
  condition?: string | null;
  hitCondition?: string | null;
  logMessage?: string | null;
}

export interface DapBreakpointEntry extends DapBreakpointSpec {
  id: string;
  path: string;
  enabled: boolean;
  verified: boolean;
  message?: string | null;
}

export interface DapBreakpointResult {
  id: number | null;
  verified: boolean;
  line: number | null;
  message: string | null;
  sourcePath: string | null;
}

export interface DapThread {
  id: number;
  name: string;
}

export interface DapStackFrame {
  id: number;
  name: string;
  sourcePath: string | null;
  sourceName: string | null;
  line: number;
  column: number;
}

export interface DapScope {
  name: string;
  variablesReference: number;
  expensive: boolean;
}

export interface DapVariable {
  name: string;
  value: string;
  type: string | null;
  variablesReference: number;
  evaluateName: string | null;
}

export interface DapEvaluateResult {
  result: string;
  type: string | null;
  variablesReference: number;
}

export interface DapLaunchConfig {
  sessionName: string | null;
  adapterId: string;
  request: "launch" | "attach";
  program: string | null;
  args: string[];
  cwd: string | null;
  stopOnEntry: boolean | null;
  host: string | null;
  port: number | null;
}

export type DapSessionStatus =
  | "idle"
  | "starting"
  | "running"
  | "paused"
  | "stopped"
  | "error";

export interface DapSessionStatusEvent {
  sessionId: string;
  workspaceKey: string;
  adapterId: string;
  status: DapSessionStatus | string;
  message: string | null;
}

export interface DapStoppedEvent {
  sessionId: string;
  workspaceKey: string;
  reason: string;
  description: string | null;
  threadId: number | null;
  allThreadsStopped: boolean;
  text: string | null;
}

export interface DapContinuedEvent {
  sessionId: string;
  workspaceKey: string;
  threadId: number | null;
  allThreadsContinued: boolean;
}

export interface DapOutputEvent {
  sessionId: string;
  workspaceKey: string;
  category: string;
  output: string;
}

export interface DapTerminatedEvent {
  sessionId: string;
  workspaceKey: string;
  exitCode: number | null;
}

export interface DapConsoleEntry {
  id: string;
  category: "stdout" | "stderr" | "console" | "eval-input" | "eval-result" | "error" | string;
  text: string;
  timestampMs: number;
}

export interface DapWatchEntry {
  id: string;
  expression: string;
  value: string | null;
  type: string | null;
  error: string | null;
}
