import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  GitBranchList,
  GitCommitDetails,
  GitCommitResult,
  GitConflictFilePayload,
  GitDiffScope,
  GitFileDiffPayload,
  GitHistoryPage,
  GitInstallationInfo,
  GitMergeResult,
  GitOperationEvent,
  GitOutputEvent,
  GitRepositoryStatus,
  GitSwitchBranchResult,
} from "@/services/git/gitTypes";

export async function gitDiscoverInstallation(): Promise<GitInstallationInfo> {
  return invoke<GitInstallationInfo>("git_discover_installation");
}

export async function gitGetStatus(
  workspaceRoot: string,
): Promise<GitRepositoryStatus> {
  return invoke<GitRepositoryStatus>("git_get_status", { workspaceRoot });
}

export async function gitInitRepository(
  workspaceRoot: string,
): Promise<GitRepositoryStatus> {
  return invoke<GitRepositoryStatus>("git_init_repository", { workspaceRoot });
}

export async function gitStageFile(
  workspaceRoot: string,
  filePath: string,
): Promise<void> {
  return invoke<void>("git_stage_file", { workspaceRoot, filePath });
}

export async function gitUnstageFile(
  workspaceRoot: string,
  filePath: string,
): Promise<void> {
  return invoke<void>("git_unstage_file", { workspaceRoot, filePath });
}

export async function gitStageAll(workspaceRoot: string): Promise<void> {
  return invoke<void>("git_stage_all", { workspaceRoot });
}

export async function gitUnstageAll(workspaceRoot: string): Promise<void> {
  return invoke<void>("git_unstage_all", { workspaceRoot });
}

export async function gitDiscardFile(
  workspaceRoot: string,
  filePath: string,
  isUntracked: boolean,
): Promise<void> {
  return invoke<void>("git_discard_file", {
    workspaceRoot,
    filePath,
    isUntracked,
  });
}

export async function gitGetFileDiff(
  workspaceRoot: string,
  filePath: string,
  scope: GitDiffScope,
  commitHash?: string,
): Promise<GitFileDiffPayload> {
  return invoke<GitFileDiffPayload>("git_get_file_diff", {
    workspaceRoot,
    filePath,
    scope,
    commitHash: commitHash ?? null,
  });
}

export async function gitApplyHunk(
  workspaceRoot: string,
  patch: string,
  reverse: boolean,
): Promise<void> {
  return invoke<void>("git_apply_hunk", { workspaceRoot, patch, reverse });
}

export async function gitCommit(
  workspaceRoot: string,
  message: string,
): Promise<GitCommitResult> {
  return invoke<GitCommitResult>("git_commit", { workspaceRoot, message });
}

export async function gitListBranches(
  workspaceRoot: string,
): Promise<GitBranchList> {
  return invoke<GitBranchList>("git_list_branches", { workspaceRoot });
}

export async function gitCreateBranch(
  workspaceRoot: string,
  name: string,
  checkout = true,
): Promise<string> {
  return invoke<string>("git_create_branch", { workspaceRoot, name, checkout });
}

export async function gitSwitchBranch(
  workspaceRoot: string,
  name: string,
  confirmDirty = false,
): Promise<GitSwitchBranchResult> {
  return invoke<GitSwitchBranchResult>("git_switch_branch", {
    workspaceRoot,
    name,
    confirmDirty,
  });
}

export async function gitDeleteBranch(
  workspaceRoot: string,
  name: string,
  force = false,
): Promise<string> {
  return invoke<string>("git_delete_branch", { workspaceRoot, name, force });
}

export async function gitMergeBranch(
  workspaceRoot: string,
  name: string,
): Promise<GitMergeResult> {
  return invoke<GitMergeResult>("git_merge_branch", { workspaceRoot, name });
}

export async function gitLoadConflictFile(
  workspaceRoot: string,
  filePath: string,
): Promise<GitConflictFilePayload> {
  return invoke<GitConflictFilePayload>("git_load_conflict_file", {
    workspaceRoot,
    filePath,
  });
}

export async function gitSaveConflictResolution(
  workspaceRoot: string,
  filePath: string,
  content: string,
  lineEnding: "LF" | "CRLF" | null,
  markResolved: boolean,
): Promise<void> {
  return invoke<void>("git_save_conflict_resolution", {
    workspaceRoot,
    filePath,
    content,
    lineEnding,
    markResolved,
  });
}

export async function gitAbortMerge(workspaceRoot: string): Promise<string> {
  return invoke<string>("git_abort_merge", { workspaceRoot });
}

export async function gitGetHistory(
  workspaceRoot: string,
  skip = 0,
  limit = 50,
  filePath?: string | null,
): Promise<GitHistoryPage> {
  return invoke<GitHistoryPage>("git_get_history", {
    workspaceRoot,
    skip,
    limit,
    filePath: filePath ?? null,
  });
}

export async function gitGetCommitDetails(
  workspaceRoot: string,
  hash: string,
): Promise<GitCommitDetails> {
  return invoke<GitCommitDetails>("git_get_commit_details", {
    workspaceRoot,
    hash,
  });
}

export async function gitFetch(workspaceRoot: string): Promise<string> {
  return invoke<string>("git_fetch", { workspaceRoot });
}

export async function gitPull(workspaceRoot: string): Promise<string> {
  return invoke<string>("git_pull", { workspaceRoot });
}

export async function gitPush(workspaceRoot: string): Promise<string> {
  return invoke<string>("git_push", { workspaceRoot });
}

export async function gitClone(
  url: string,
  destinationParent: string,
  folderName?: string,
): Promise<string> {
  return invoke<string>("git_clone", {
    url,
    destinationParent,
    folderName: folderName ?? null,
  });
}

export async function gitCancelOperation(
  workspaceRoot: string,
): Promise<boolean> {
  return invoke<boolean>("git_cancel_operation", { workspaceRoot });
}

export async function onGitOperation(
  handler: (event: GitOperationEvent) => void,
): Promise<UnlistenFn> {
  return listen<GitOperationEvent>("git://operation", (evt) => {
    handler(evt.payload);
  });
}

export async function onGitOutput(
  handler: (event: GitOutputEvent) => void,
): Promise<UnlistenFn> {
  return listen<GitOutputEvent>("git://output", (evt) => {
    handler(evt.payload);
  });
}
