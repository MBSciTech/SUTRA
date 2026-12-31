export interface GitInstallationInfo {
  available: boolean;
  executable: string | null;
  version: string | null;
}

export interface GitFileChange {
  path: string;
  origPath: string | null;
  indexStatus: string | null;
  worktreeStatus: string | null;
  staged: boolean;
  unstaged: boolean;
  untracked: boolean;
  conflicted: boolean;
  statusKind: string;
}

export interface GitRepositoryStatus {
  git: GitInstallationInfo;
  isRepository: boolean;
  workspaceRoot: string;
  repoRoot: string | null;
  gitDir: string | null;
  currentBranch: string | null;
  upstreamBranch: string | null;
  headOid: string | null;
  ahead: number;
  behind: number;
  hasCommits: boolean;
  repoState: string;
  isMerging: boolean;
  changes: GitFileChange[];
  error: string | null;
}

export interface GitDiffLine {
  kind: "context" | "add" | "del" | "no-newline";
  text: string;
  oldLine: number | null;
  newLine: number | null;
}

export interface GitDiffHunk {
  id: number;
  header: string;
  oldStart: number;
  oldCount: number;
  newStart: number;
  newCount: number;
  lines: GitDiffLine[];
  patch: string;
}

export type GitDiffScope = "working" | "staged" | "head" | "commit";

export interface GitFileDiffPayload {
  filePath: string;
  scope: GitDiffScope;
  isBinary: boolean;
  isNew: boolean;
  isDeleted: boolean;
  originalContent: string;
  modifiedContent: string;
  hunks: GitDiffHunk[];
  canHunkStage: boolean;
  unsupportedReason: string | null;
}

export interface GitCommitResult {
  hash: string | null;
  output: string;
}

export interface GitBranchInfo {
  name: string;
  isCurrent: boolean;
  isRemote: boolean;
  upstream: string | null;
  subject: string;
  commitHash: string;
}

export interface GitBranchList {
  currentBranch: string | null;
  branches: GitBranchInfo[];
}

export interface GitSwitchBranchResult {
  switched: boolean;
  requiresConfirmation: boolean;
  dirtyCount: number;
  message: string;
}

export interface GitMergeResult {
  status: "merged" | "conflicts" | "up-to-date" | "blocked";
  conflicts: string[];
  output: string;
}

export interface GitConflictRegion {
  id: number;
  startLine: number;
  endLine: number;
  currentLabel: string;
  incomingLabel: string;
  currentContent: string;
  incomingContent: string;
  rawBlock: string;
}

export interface GitConflictFilePayload {
  filePath: string;
  currentStageContent: string;
  incomingStageContent: string;
  workingContent: string;
  lineEnding: "LF" | "CRLF";
  tooComplex: boolean;
  regions: GitConflictRegion[];
  unresolvedCount: number;
}

export interface GitGraphEdge {
  fromLane: number;
  toLane: number;
  targetHash: string;
  isMerge: boolean;
}

export interface GitCommitSummary {
  hash: string;
  shortHash: string;
  parents: string[];
  authorName: string;
  authorEmail: string;
  timestamp: number;
  subject: string;
  refs: string[];
  lane: number;
  laneCount: number;
  passThroughLanes: number[];
  incomingLanes: number[];
  edges: GitGraphEdge[];
}

export interface GitHistoryPage {
  commits: GitCommitSummary[];
  hasMore: boolean;
}

export interface GitCommitFileChange {
  path: string;
  additions: string;
  deletions: string;
}

export interface GitCommitDetails {
  hash: string;
  shortHash: string;
  parents: string[];
  authorName: string;
  authorEmail: string;
  timestamp: number;
  subject: string;
  body: string;
  files: GitCommitFileChange[];
}

export interface GitOperationEvent {
  repoRoot: string;
  operationId: string;
  kind: string;
  label: string;
  status: "running" | "succeeded" | "failed" | "cancelled";
  message: string | null;
}

export interface GitOutputEvent {
  level: "info" | "warn" | "error";
  message: string;
}

export type GitDiffMode = "inline" | "side-by-side";

export type ActiveGitSurface =
  | {
      kind: "diff";
      filePath: string;
      scope: GitDiffScope;
      commitHash?: string;
    }
  | {
      kind: "merge";
      filePath: string;
    }
  | {
      kind: "history";
      filterFilePath?: string | null;
    };
