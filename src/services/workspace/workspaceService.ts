import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  OpenWorkspacePayload,
  RecentWorkspaceStatus,
  StartupWorkspacePayload,
  WorkspaceEntry,
  WorkspaceFileMatch,
  WorkspaceFsEvent,
  WorkspaceReplaceResult,
  WorkspaceSessionRecord,
  WorkspaceTextSearchResponse,
} from "@/services/workspace/workspaceTypes";

export async function pickWorkspaceFolder(): Promise<OpenWorkspacePayload | null> {
  return invoke<OpenWorkspacePayload | null>("pick_workspace_folder");
}

export async function openWorkspace(path: string): Promise<OpenWorkspacePayload> {
  return invoke<OpenWorkspacePayload>("open_workspace", { path });
}

export async function closeWorkspace(): Promise<void> {
  return invoke<void>("close_workspace");
}

export async function getStartupWorkspaceState(): Promise<StartupWorkspacePayload> {
  return invoke<StartupWorkspacePayload>("get_startup_workspace_state");
}

export async function listRecentWorkspaces(): Promise<RecentWorkspaceStatus[]> {
  return invoke<RecentWorkspaceStatus[]>("list_recent_workspaces");
}

export async function removeRecentWorkspace(rootPath: string): Promise<void> {
  return invoke<void>("remove_recent_workspace", { rootPath });
}

export async function listDirectory(
  workspaceRoot: string,
  dirPath: string,
  includeHidden: boolean,
): Promise<WorkspaceEntry[]> {
  return invoke<WorkspaceEntry[]>("list_directory", {
    workspaceRoot,
    dirPath,
    includeHidden,
  });
}

export async function createWorkspaceFile(
  workspaceRoot: string,
  parentDir: string,
  name: string,
): Promise<WorkspaceEntry> {
  return invoke<WorkspaceEntry>("create_workspace_file_cmd", {
    workspaceRoot,
    parentDir,
    name,
  });
}

export async function createWorkspaceFolder(
  workspaceRoot: string,
  parentDir: string,
  name: string,
): Promise<WorkspaceEntry> {
  return invoke<WorkspaceEntry>("create_workspace_folder_cmd", {
    workspaceRoot,
    parentDir,
    name,
  });
}

export async function renameWorkspaceEntry(
  workspaceRoot: string,
  sourcePath: string,
  newName: string,
): Promise<WorkspaceEntry> {
  return invoke<WorkspaceEntry>("rename_workspace_entry_cmd", {
    workspaceRoot,
    sourcePath,
    newName,
  });
}

export async function deleteWorkspaceEntryToTrash(
  workspaceRoot: string,
  targetPath: string,
): Promise<void> {
  return invoke<void>("delete_workspace_entry_cmd", {
    workspaceRoot,
    targetPath,
  });
}

export async function revealWorkspaceEntry(
  workspaceRoot: string,
  targetPath: string,
): Promise<void> {
  return invoke<void>("reveal_workspace_entry_cmd", {
    workspaceRoot,
    targetPath,
  });
}

export async function saveWorkspaceSession(
  session: WorkspaceSessionRecord,
): Promise<void> {
  return invoke<void>("save_workspace_session", { session });
}

export async function setAppPreference(
  key: string,
  value: string,
): Promise<void> {
  return invoke<void>("set_app_preference", { key, value });
}

export async function getAppPreference(key: string): Promise<string | null> {
  return invoke<string | null>("get_app_preference", { key });
}

export async function searchWorkspaceFiles(
  workspaceRoot: string,
  query: string,
  limit?: number,
): Promise<WorkspaceFileMatch[]> {
  return invoke<WorkspaceFileMatch[]>("workspace_search_files", {
    workspaceRoot,
    query,
    limit: limit ?? 150,
  });
}

export async function searchWorkspaceText(params: {
  workspaceRoot: string;
  query: string;
  caseSensitive: boolean;
  wholeWord: boolean;
  includeFilter?: string | null;
  limit?: number;
}): Promise<WorkspaceTextSearchResponse> {
  return invoke<WorkspaceTextSearchResponse>("workspace_search_text", {
    workspaceRoot: params.workspaceRoot,
    query: params.query,
    caseSensitive: params.caseSensitive,
    wholeWord: params.wholeWord,
    includeFilter: params.includeFilter ?? null,
    limit: params.limit ?? 300,
  });
}

export async function replaceWorkspaceInFiles(params: {
  workspaceRoot: string;
  query: string;
  replacement: string;
  caseSensitive: boolean;
  wholeWord: boolean;
  filePaths: string[];
}): Promise<WorkspaceReplaceResult> {
  return invoke<WorkspaceReplaceResult>("workspace_replace_in_files", {
    workspaceRoot: params.workspaceRoot,
    query: params.query,
    replacement: params.replacement,
    caseSensitive: params.caseSensitive,
    wholeWord: params.wholeWord,
    filePaths: params.filePaths,
  });
}

export function onWorkspaceFsChanged(
  handler: (event: WorkspaceFsEvent) => void,
): Promise<UnlistenFn> {
  return listen<WorkspaceFsEvent>("workspace://fs-changed", (event) => {
    handler(event.payload);
  });
}

export function onWorkspaceWatcherError(
  handler: (message: string) => void,
): Promise<UnlistenFn> {
  return listen<string>("workspace://watcher-error", (event) => {
    handler(event.payload);
  });
}
